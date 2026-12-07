//! Ping d'installation anonyme, opt-in (LOT-V2-14 — REQ-040, REQ-042).
//!
//! # Contrat
//! Au plus **un** appel réseau par installation, et seulement quand les deux
//! conditions suivantes sont vraies :
//! 1. l'opt-in est actif — **réutilise le réglage de télémétrie V1**
//!    ([`crate::logging::get_telemetry_setting`]/[`crate::logging::TelemetrySettingStore`],
//!    LOT-06) : aucun nouveau mécanisme de préférence (brief LOT-V2-14), ce
//!    module ne modifie ni `logging.rs` (propriété LOT-V2-08) ni
//!    `store::telemetry_setting` ;
//! 2. l'« installation » est terminée — lue au sens étroit du mot : l'étape
//!    locale d'installation de l'IA ([`crate::install_pipeline::get_install_state`],
//!    étape [`crate::ipc::types::InstallStep::Gpu`] à
//!    [`crate::ipc::types::InstallStepStatus::Done`]), **pas** les 3 clics
//!    complets de REQ-033 (installer → connecter Gmail → récupérer). Ce
//!    ping compte des *installations* (c'est son nom), indépendamment du
//!    point où l'utilisateur s'arrête ensuite — une installation qui
//!    n'ira jamais jusqu'à connecter Gmail reste une installation. Choix
//!    documenté ici plutôt que supposé : voir `outputs/lots-v2/LOT-V2-14/HANDOFF.md`.
//!
//! # Payload — REQ-040 crit. 2, AC-V2-068
//! [`InstallPingPayload`] est le seul corps jamais envoyé :
//! `{ "v": 1 }` — version du **schéma** du ping (pas la version de l'app, pas
//! un identifiant). Aucun champ supplémentaire, aucun identifiant d'appareil
//! ou d'utilisateur, aucun contenu ni métadonnée de mail. Vérifié sur le fil
//! par `tests/v2_v2_14_install_ping.rs` (feature `testkit`).
//!
//! # Marqueur « déjà envoyé » — pas de SQLCipher/Trousseau ici
//! Un simple fichier marqueur (`install-ping-sent.json`) dans le dossier de
//! données (même famille que `install_pipeline::STATE_FILE_NAME`), jamais la
//! base chiffrée : la donnée n'est pas sensible (aucun secret, aucun
//! contenu), et une dépendance au Trousseau aurait rendu ce module
//! impossible à exercer en intégration sans toucher le vrai Trousseau de la
//! CI (règle du projet — voir `tests/mock_gmail.rs`/`tests/simulation.rs`,
//! « aucun accès au vrai Trousseau »). Conséquence acceptée et documentée :
//! un « Effacer toutes mes données »/« Désinstaller » (REQ-031, REQ-006)
//! supprime le dossier de données et donc ce marqueur comme le reste —
//! exactement le même sort que `telemetry_enabled` aujourd'hui, pas une
//! régression propre à ce lot.
//!
//! # Pourquoi marquer AVANT la tentative réseau
//! La garantie recherchée est un **plafond** (au plus une tentative réseau
//! par installation), pas une livraison garantie : marquer après succès
//! transformerait un hôte injoignable (site pas encore déployé, coupure
//! réseau) en nouvelle tentative à chaque appel (montage de l'écran,
//! bascule du réglage) — incompatible avec « échec réseau silencieux, ne
//! bloque jamais l'app ». Les appels concurrents (par ex. double montage de
//! l'écran sous `React.StrictMode` en développement — revue LOT-V2-14, M-02)
//! sont sérialisés par [`REPORT_LOCK`] : le second voit le marqueur posé par
//! le premier et n'envoie rien.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::error::AppResult;
use crate::ipc::types::{InstallStep, InstallStepStatus};
use crate::{install_pipeline, logging, store};

/// URL unique et documentée de l'endpoint de comptage (REQ-040, REQ-042
/// crit. 2 — AC-V2-072 : seules destinations réseau app→réseau = API Gmail +
/// téléchargement du modèle + CE comptage anonyme opt-in). `locamail.fr` est
/// le domaine cible de toute la SPEC-V2 (REQ-038) ; le site n'est pas encore
/// déployé (checkpoint humain, `site/README.md`), mais pointer dès
/// maintenant vers la destination réelle évite une seconde étape de
/// configuration au déploiement — un hôte pas encore résolu échoue
/// silencieusement (voir [`InstallPinger::send`]), exactement comme prévu
/// avant le déploiement.
const INSTALL_PING_URL: &str = "https://locamail.fr/install-ping";

/// Nom du marqueur « déjà envoyé », dans le dossier de données de l'app
/// ([`crate::store::data_dir`]). Présence du fichier == déjà envoyé ; son
/// contenu n'est jamais relu (pas de JSON à faire évoluer).
const SENT_MARKER_FILE_NAME: &str = "install-ping-sent.json";

/// Sérialise [`report_install_ping`] dans le processus (même motif que
/// `sync::SYNC_LOCK`) : la garde « déjà envoyé » et la pose du marqueur
/// forment une section critique.
static REPORT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Variable d'environnement de test (jamais lue hors `cfg(any(test, feature
/// = "testkit"))`, voir [`InstallPinger::from_env`]) : redirige l'appel
/// réseau vers un mock loopback plutôt que [`INSTALL_PING_URL`]. Déclarée
/// dans `testkit` (LOT-02) au même titre que les variables analogues de
/// `gmail_client`/`engine`/`oauth` — voir `src/testkit/mod.rs`.
#[cfg(any(test, feature = "testkit"))]
use crate::testkit::INSTALL_PING_BASE_URL_ENV_VAR;

/// Corps JSON du ping — voir la doc de tête du module (REQ-040 crit. 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
struct InstallPingPayload {
    /// Version du schéma du ping (fixe) — jamais la version de l'app, jamais
    /// un identifiant.
    v: u8,
}

const PAYLOAD: InstallPingPayload = InstallPingPayload { v: 1 };

fn sent_marker_path(dir: &Path) -> PathBuf {
    dir.join(SENT_MARKER_FILE_NAME)
}

fn already_sent_at(dir: &Path) -> bool {
    sent_marker_path(dir).is_file()
}

/// Écriture atomique (tmp + rename), même motif que
/// `install_pipeline::save_state`.
fn mark_sent_at(dir: &Path) -> std::io::Result<()> {
    let path = sent_marker_path(dir);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, br#"{"sent":true}"#)?;
    std::fs::rename(&tmp, &path)
}

/// Lecture seule du réglage de télémétrie V1 ; voir la doc de tête du
/// module. Toute erreur (commande indisponible, store illisible) vaut
/// « pas d'opt-in » — jamais de ping sur un état incertain.
async fn telemetry_opt_in() -> bool {
    logging::get_telemetry_setting().await.unwrap_or(false)
}

/// « Installation terminée » au sens étroit retenu par ce lot — voir la doc
/// de tête du module.
async fn installation_complete() -> bool {
    install_pipeline::get_install_state()
        .await
        .map(|s| matches!(s.step, InstallStep::Gpu) && matches!(s.status, InstallStepStatus::Done))
        .unwrap_or(false)
}

/// Client HTTPS du ping (hôte fixe, pas de redirection suivie).
struct InstallPinger {
    http: reqwest::Client,
    url: String,
}

impl InstallPinger {
    fn new(url: impl Into<String>) -> Option<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .ok()?;
        Some(Self {
            http,
            url: url.into(),
        })
    }

    fn production() -> Option<Self> {
        Self::new(INSTALL_PING_URL)
    }

    /// Production ; en test/`testkit`, [`INSTALL_PING_BASE_URL_ENV_VAR`]
    /// redirige vers le mock loopback (même convention que
    /// `GmailClient::from_env`).
    #[cfg(any(test, feature = "testkit"))]
    fn from_env() -> Option<Self> {
        if let Ok(base) = std::env::var(INSTALL_PING_BASE_URL_ENV_VAR) {
            return Self::new(base);
        }
        Self::production()
    }

    #[cfg(not(any(test, feature = "testkit")))]
    fn from_env() -> Option<Self> {
        Self::production()
    }

    /// Best-effort : toute erreur réseau/HTTP est silencieuse, jamais
    /// remontée (REQ-040 — un ping raté ne doit jamais se voir).
    async fn send(&self) {
        let _ = self.http.post(&self.url).json(&PAYLOAD).send().await;
    }
}

/// Commande IPC `report_install_ping` (LOT-V2-14). Idempotente, jamais en
/// échec visible pour l'appelant : toutes les gardes et tout échec interne
/// renvoient `Ok(())`, exactement comme un ping qui ne part jamais sur le
/// réseau. Voir la doc de tête du module pour le détail des deux conditions
/// et de l'ordre marqueur/réseau.
pub async fn report_install_ping() -> AppResult<()> {
    let _guard = REPORT_LOCK.lock().await;
    if !telemetry_opt_in().await {
        return Ok(());
    }
    let Ok(dir) = store::data_dir() else {
        return Ok(());
    };
    if already_sent_at(&dir) {
        return Ok(());
    }
    if !installation_complete().await {
        return Ok(());
    }
    if mark_sent_at(&dir).is_err() {
        // Échec d'écriture du marqueur : on ne tente pas le réseau cette
        // fois-ci plutôt que de risquer un double envoi si l'écriture a en
        // réalité réussi partiellement (tmp écrit, rename échoué) — une
        // prochaine invocation retentera depuis une garde propre.
        tracing::warn!(target: "install_ping", "marqueur de ping d'installation illisible/inscriptible");
        return Ok(());
    }
    if let Some(pinger) = InstallPinger::from_env() {
        pinger.send().await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn marqueur_absent_puis_pose_puis_present() {
        let dir = TempDir::new().unwrap();
        assert!(!already_sent_at(dir.path()));
        mark_sent_at(dir.path()).unwrap();
        assert!(already_sent_at(dir.path()));
    }

    #[test]
    fn payload_ne_porte_que_le_champ_v_egal_a_1() {
        // AC-V2-068 : aucun contenu de mail ni PII, aucun identifiant —
        // vérifié ici au niveau de la sérialisation elle-même, en plus de la
        // preuve bout-en-bout sur le fil (tests/v2_v2_14_install_ping.rs).
        let value = serde_json::to_value(PAYLOAD).unwrap();
        assert_eq!(value, serde_json::json!({ "v": 1 }));
        assert_eq!(value.as_object().unwrap().len(), 1);
    }

    #[test]
    fn pinger_construit_un_client_pour_une_url_quelconque() {
        assert!(InstallPinger::new("http://127.0.0.1:1").is_some());
    }
}
