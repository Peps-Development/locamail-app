//! Préflight système (arm64, macOS, RAM, disque, FileVault). Propriétaire : LOT-03.
//!
//! REQ-001 : avant **tout** téléchargement, on vérifie l'architecture, la
//! version de macOS, la RAM (≥ 16 Go), l'espace disque libre (≥ 15 Go) et
//! l'activation de FileVault. Chaque échec ajoute un [`PreflightIssue`] chiffré
//! dans `blocking` ; tant que `blocking` n'est pas vide, [`gate`] refuse
//! d'engager l'étape suivante.
//!
//! Les détections passent par le trait [`SystemProbe`] pour être simulées en
//! test (8 Go, disque plein, FileVault off, x86_64) sans matériel. La sonde
//! réelle [`MacSystemProbe`] n'utilise que des commandes système en lecture
//! (`sw_vers`, `sysctl`, `df`, `fdesetup status`), sans `sudo` ni réseau :
//! aucun octet ne sort du poste dans ce module.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{AppError, AppResult};
use crate::ipc::types::{PreflightIssue, PreflightIssueCode, PreflightReport};

/// Architecture exigée (Apple Silicon).
pub const REQUIRED_ARCH: &str = "aarch64";
/// Version minimale de macOS (major, minor) : Sonoma, minimum du moteur Ollama embarqué.
pub const MIN_MACOS: (u32, u32) = (14, 0);
/// RAM minimale en Go (Gio : un Mac « 16 Go » expose 16 × 1024³ octets).
pub const MIN_RAM_GB: u32 = 16;
/// Espace disque libre minimal en Go (décimal, comme le Finder).
pub const MIN_FREE_DISK_GB: f64 = 15.0;

const GIB: u64 = 1024 * 1024 * 1024;
const GB: f64 = 1_000_000_000.0;

/// Sondes système injectables. `None` = détection impossible → traité comme
/// bloquant (on ne lance jamais une installation sur une hypothèse).
pub trait SystemProbe {
    /// Architecture CPU, ex. `aarch64`, `x86_64`.
    fn arch(&self) -> String;
    /// Version de macOS, ex. `14.5` ou `15.0.1`.
    fn macos_version(&self) -> Option<String>;
    /// RAM physique en octets.
    fn memory_bytes(&self) -> Option<u64>;
    /// Octets libres sur le volume qui contient `path`.
    fn free_disk_bytes(&self, path: &Path) -> Option<u64>;
    /// `Some(true)` si FileVault est activé.
    fn filevault_enabled(&self) -> Option<bool>;
}

/// Sonde réelle macOS (commandes en lecture seule, sans privilège).
#[derive(Debug, Default, Clone, Copy)]
pub struct MacSystemProbe;

fn command_stdout(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

impl SystemProbe for MacSystemProbe {
    fn arch(&self) -> String {
        std::env::consts::ARCH.to_string()
    }

    fn macos_version(&self) -> Option<String> {
        command_stdout("/usr/bin/sw_vers", &["-productVersion"]).map(|s| s.trim().to_string())
    }

    fn memory_bytes(&self) -> Option<u64> {
        command_stdout("/usr/sbin/sysctl", &["-n", "hw.memsize"])?
            .trim()
            .parse()
            .ok()
    }

    fn free_disk_bytes(&self, path: &Path) -> Option<u64> {
        let path = path.to_str()?;
        parse_df_available_bytes(&command_stdout("/bin/df", &["-Pk", path])?)
    }

    fn filevault_enabled(&self) -> Option<bool> {
        parse_fdesetup_status(&command_stdout("/usr/bin/fdesetup", &["status"])?)
    }
}

/// `df -Pk` : 2ᵉ ligne, 4ᵉ colonne = blocs de 1 Kio disponibles.
pub fn parse_df_available_bytes(output: &str) -> Option<u64> {
    let line = output.lines().nth(1)?;
    let kib: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    kib.checked_mul(1024)
}

/// `fdesetup status` : « FileVault is On. » / « FileVault is Off. ».
/// Un chiffrement/déchiffrement en cours n'est pas considéré comme activé.
pub fn parse_fdesetup_status(output: &str) -> Option<bool> {
    let first = output.lines().next()?.trim();
    if first.starts_with("FileVault is On") {
        Some(true)
    } else if first.starts_with("FileVault is Off")
        || first.starts_with("Encryption in progress")
        || first.starts_with("Decryption in progress")
    {
        Some(false)
    } else {
        None
    }
}

/// `14.5` → `(14, 5)` ; `15` → `(15, 0)`.
pub fn parse_macos_version(v: &str) -> Option<(u32, u32)> {
    let mut parts = v.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = match parts.next() {
        Some(m) => m.parse().ok()?,
        None => 0,
    };
    Some((major, minor))
}

/// Volume cible de l'installation : celui du dossier personnel (qui porte
/// `~/Library/Application Support/fr.locamail.app` et `~/.ollama`).
pub fn install_target_path() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn format_gb(value: f64) -> String {
    format!("{value:.1} Go").replace('.', ",")
}

const UNKNOWN: &str = "indéterminé";

/// Construit le rapport à partir des sondes (pur, sans effet de bord).
pub fn evaluate(probe: &dyn SystemProbe, target: &Path) -> PreflightReport {
    let mut blocking = Vec::new();

    let arch = probe.arch();
    let arch_ok = arch == REQUIRED_ARCH;
    if !arch_ok {
        blocking.push(PreflightIssue {
            code: PreflightIssueCode::Arch,
            required: "arm64 (Apple Silicon)".into(),
            actual: arch,
        });
    }

    let version = probe.macos_version();
    let macos_ok = version
        .as_deref()
        .and_then(parse_macos_version)
        .is_some_and(|v| v >= MIN_MACOS);
    if !macos_ok {
        blocking.push(PreflightIssue {
            code: PreflightIssueCode::MacosVersion,
            required: format!("macOS {}.{}", MIN_MACOS.0, MIN_MACOS.1),
            actual: version.map_or_else(|| UNKNOWN.into(), |v| format!("macOS {v}")),
        });
    }

    let mem = probe.memory_bytes();
    let ram_gb = mem.map_or(0, |b| u32::try_from(b / GIB).unwrap_or(u32::MAX));
    let ram_ok = mem.is_some_and(|b| b >= u64::from(MIN_RAM_GB) * GIB);
    if !ram_ok {
        blocking.push(PreflightIssue {
            code: PreflightIssueCode::Ram,
            required: format!("{MIN_RAM_GB} Go"),
            actual: mem.map_or_else(|| UNKNOWN.into(), |_| format!("{ram_gb} Go")),
        });
    }

    let free = probe.free_disk_bytes(target);
    // Arrondi au dixième, pour que la valeur affichée soit celle comparée.
    let free_disk_gb = free.map_or(0.0, |b| (b as f64 / GB * 10.0).floor() / 10.0);
    let disk_ok = free.is_some() && free_disk_gb >= MIN_FREE_DISK_GB;
    if !disk_ok {
        blocking.push(PreflightIssue {
            code: PreflightIssueCode::Disk,
            required: format!("{MIN_FREE_DISK_GB:.0} Go libres"),
            actual: free.map_or_else(
                || UNKNOWN.into(),
                |_| format!("{} libres", format_gb(free_disk_gb)),
            ),
        });
    }

    let filevault = probe.filevault_enabled();
    let filevault_ok = filevault == Some(true);
    if !filevault_ok {
        blocking.push(PreflightIssue {
            code: PreflightIssueCode::FileVault,
            required: "FileVault activé".into(),
            actual: match filevault {
                Some(_) => "FileVault désactivé".into(),
                None => UNKNOWN.into(),
            },
        });
    }

    PreflightReport {
        arch_ok,
        macos_ok,
        ram_gb,
        ram_ok,
        free_disk_gb,
        disk_ok,
        filevault_ok,
        blocking,
    }
}

/// Garde-fou REQ-001 : n'exécute `next` (téléchargement, étape suivante) que si
/// `blocking` est vide. Sinon renvoie `AppError::Preflight` sans appeler `next`.
pub fn gate<T>(report: &PreflightReport, next: impl FnOnce() -> T) -> AppResult<T> {
    if report.blocking.is_empty() {
        Ok(next())
    } else {
        let codes: Vec<String> = report
            .blocking
            .iter()
            .map(|i| {
                format!(
                    "{} (requis {}, constaté {})",
                    label(i.code),
                    i.required,
                    i.actual
                )
            })
            .collect();
        Err(AppError::Preflight(format!(
            "Mac incompatible : {}",
            codes.join(" ; ")
        )))
    }
}

fn label(code: PreflightIssueCode) -> &'static str {
    match code {
        PreflightIssueCode::Arch => "architecture",
        PreflightIssueCode::MacosVersion => "version de macOS",
        PreflightIssueCode::Ram => "mémoire vive",
        PreflightIssueCode::Disk => "espace disque",
        PreflightIssueCode::FileVault => "FileVault",
    }
}

/// Préflight avec une sonde donnée (exécutée hors du thread async).
pub async fn run_preflight_with<P>(probe: P, target: PathBuf) -> AppResult<PreflightReport>
where
    P: SystemProbe + Send + 'static,
{
    tokio::task::spawn_blocking(move || evaluate(&probe, &target))
        .await
        .map_err(|_| AppError::Preflight("Vérification système interrompue.".into()))
}

pub async fn run_preflight() -> AppResult<PreflightReport> {
    run_preflight_with(MacSystemProbe, install_target_path()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Clone)]
    struct FakeProbe {
        arch: &'static str,
        macos: Option<&'static str>,
        mem: Option<u64>,
        disk: Option<u64>,
        filevault: Option<bool>,
    }

    impl FakeProbe {
        fn compliant() -> Self {
            Self {
                arch: "aarch64",
                macos: Some("15.1"),
                mem: Some(16 * GIB),
                disk: Some(120_000_000_000),
                filevault: Some(true),
            }
        }
    }

    impl SystemProbe for FakeProbe {
        fn arch(&self) -> String {
            self.arch.into()
        }
        fn macos_version(&self) -> Option<String> {
            self.macos.map(Into::into)
        }
        fn memory_bytes(&self) -> Option<u64> {
            self.mem
        }
        fn free_disk_bytes(&self, _: &Path) -> Option<u64> {
            self.disk
        }
        fn filevault_enabled(&self) -> Option<bool> {
            self.filevault
        }
    }

    fn run(p: &FakeProbe) -> PreflightReport {
        evaluate(p, Path::new("/"))
    }

    /// Évalue puis tente l'étape suivante ; renvoie (rapport, nb d'appels à « télécharger »).
    fn run_gated(p: &FakeProbe) -> (PreflightReport, u32) {
        let report = run(p);
        let downloads = Cell::new(0);
        let _ = gate(&report, || downloads.set(downloads.get() + 1));
        (report, downloads.get())
    }

    #[test]
    fn mac_conforme_aucun_blocage_et_etape_suivante_engagee() {
        let (r, downloads) = run_gated(&FakeProbe::compliant());
        assert!(r.blocking.is_empty(), "{:?}", r.blocking);
        assert!(r.arch_ok && r.macos_ok && r.ram_ok && r.disk_ok && r.filevault_ok);
        assert_eq!(r.ram_gb, 16);
        assert_eq!(r.free_disk_gb, 120.0);
        assert_eq!(downloads, 1);
    }

    #[test]
    fn ram_8_go_bloque_sans_telechargement() {
        let p = FakeProbe {
            mem: Some(8 * GIB),
            ..FakeProbe::compliant()
        };
        let (r, downloads) = run_gated(&p);
        assert_eq!(
            r.blocking,
            vec![PreflightIssue {
                code: PreflightIssueCode::Ram,
                required: "16 Go".into(),
                actual: "8 Go".into(),
            }]
        );
        assert!(!r.ram_ok);
        assert_eq!(r.ram_gb, 8);
        assert_eq!(downloads, 0);
    }

    #[test]
    fn disque_insuffisant_chiffre_et_aucune_etape_suivante() {
        let p = FakeProbe {
            disk: Some(12_450_000_000),
            ..FakeProbe::compliant()
        };
        let (r, downloads) = run_gated(&p);
        assert_eq!(
            r.blocking,
            vec![PreflightIssue {
                code: PreflightIssueCode::Disk,
                required: "15 Go libres".into(),
                actual: "12,4 Go libres".into(),
            }]
        );
        assert!(!r.disk_ok);
        assert_eq!(r.free_disk_gb, 12.4);
        assert_eq!(downloads, 0);
    }

    #[test]
    fn disque_juste_sous_le_seuil_bloque() {
        let p = FakeProbe {
            disk: Some(14_999_999_999),
            ..FakeProbe::compliant()
        };
        let r = run(&p);
        assert!(!r.disk_ok);
        assert_eq!(r.blocking[0].actual, "14,9 Go libres");
        let ok = run(&FakeProbe {
            disk: Some(15_000_000_000),
            ..FakeProbe::compliant()
        });
        assert!(ok.disk_ok);
    }

    #[test]
    fn filevault_desactive_bloque() {
        let p = FakeProbe {
            filevault: Some(false),
            ..FakeProbe::compliant()
        };
        let (r, downloads) = run_gated(&p);
        assert_eq!(r.blocking.len(), 1);
        assert_eq!(r.blocking[0].code, PreflightIssueCode::FileVault);
        assert_eq!(r.blocking[0].actual, "FileVault désactivé");
        assert!(!r.filevault_ok);
        assert_eq!(downloads, 0);
    }

    #[test]
    fn architecture_non_arm64_bloque() {
        let p = FakeProbe {
            arch: "x86_64",
            ..FakeProbe::compliant()
        };
        let r = run(&p);
        assert_eq!(r.blocking.len(), 1);
        assert_eq!(r.blocking[0].code, PreflightIssueCode::Arch);
        assert_eq!(r.blocking[0].actual, "x86_64");
    }

    #[test]
    fn macos_trop_ancien_bloque() {
        let p = FakeProbe {
            macos: Some("13.6.1"),
            ..FakeProbe::compliant()
        };
        let r = run(&p);
        assert_eq!(r.blocking.len(), 1);
        assert_eq!(r.blocking[0].code, PreflightIssueCode::MacosVersion);
        assert_eq!(r.blocking[0].required, "macOS 14.0");
        assert_eq!(r.blocking[0].actual, "macOS 13.6.1");
    }

    #[test]
    fn detections_impossibles_sont_bloquantes() {
        let p = FakeProbe {
            arch: "aarch64",
            macos: None,
            mem: None,
            disk: None,
            filevault: None,
        };
        let (r, downloads) = run_gated(&p);
        assert_eq!(r.blocking.len(), 4);
        assert!(r.blocking.iter().all(|i| i.actual == UNKNOWN));
        assert_eq!(downloads, 0);
    }

    #[test]
    fn cumul_des_blocages_dans_l_ordre() {
        let p = FakeProbe {
            arch: "x86_64",
            macos: Some("12.7"),
            mem: Some(8 * GIB),
            disk: Some(3_000_000_000),
            filevault: Some(false),
        };
        let r = run(&p);
        let codes: Vec<_> = r.blocking.iter().map(|i| i.code).collect();
        assert_eq!(
            codes,
            vec![
                PreflightIssueCode::Arch,
                PreflightIssueCode::MacosVersion,
                PreflightIssueCode::Ram,
                PreflightIssueCode::Disk,
                PreflightIssueCode::FileVault,
            ]
        );
        let err = gate(&r, || ()).unwrap_err();
        assert!(matches!(err, AppError::Preflight(ref m) if m.contains("requis 16 Go")));
    }

    #[test]
    fn parse_fdesetup() {
        assert_eq!(parse_fdesetup_status("FileVault is On.\n"), Some(true));
        assert_eq!(parse_fdesetup_status("FileVault is Off.\n"), Some(false));
        assert_eq!(
            parse_fdesetup_status("Encryption in progress: Percent completed = 12.3\n"),
            Some(false)
        );
        assert_eq!(parse_fdesetup_status(""), None);
        assert_eq!(parse_fdesetup_status("garbage"), None);
    }

    #[test]
    fn parse_df() {
        let out = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                   /dev/disk3s5 971350180 500000000 30000000 95% /System/Volumes/Data\n";
        assert_eq!(parse_df_available_bytes(out), Some(30_000_000 * 1024));
        assert_eq!(parse_df_available_bytes("header only\n"), None);
    }

    #[test]
    fn parse_versions() {
        assert_eq!(parse_macos_version("14.5"), Some((14, 5)));
        assert_eq!(parse_macos_version("15.0.1\n"), Some((15, 0)));
        assert_eq!(parse_macos_version("26"), Some((26, 0)));
        assert_eq!(parse_macos_version("x"), None);
    }

    /// Sonde réelle : ne vérifie que l'absence de panique et la cohérence du rapport
    /// (le poste de CI peut être non conforme).
    #[test]
    fn sonde_reelle_produit_un_rapport_coherent() {
        let r = evaluate(&MacSystemProbe, &install_target_path());
        assert_eq!(
            r.blocking.is_empty(),
            r.arch_ok && r.macos_ok && r.ram_ok && r.disk_ok && r.filevault_ok
        );
    }

    #[tokio::test]
    async fn run_preflight_with_passe_par_la_sonde_injectee() {
        let r = run_preflight_with(FakeProbe::compliant(), PathBuf::from("/"))
            .await
            .unwrap();
        assert!(r.blocking.is_empty());
    }
}
