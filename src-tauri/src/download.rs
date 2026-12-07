//! Téléchargement et vérification du modèle (LOT-08 — REQ-003, REQ-004).
//!
//! Deux voies, dans cet ordre (SPEC Module 1, étapes 3 et 3b) :
//!
//! 1. **`POST /api/pull`** en streaming via le client moteur LOT-07
//!    ([`OllamaClient::pull`]) : la progression (`completed` / `total`) est
//!    relayée par callback. La reprise est gérée par Ollama lui-même
//!    (adressage par contenu de ses blobs).
//! 2. **Fallback HTTPS direct Hugging Face** si le pull échoue : téléchargement
//!    reprenable (`Range: bytes=<offset>-`) dont le curseur est **persisté**
//!    dans un fichier d'état à côté du fichier partiel (survit à un
//!    redémarrage de l'app), contrôle **SHA256 obligatoire** contre le hash
//!    publié, import par `POST /api/blobs/sha256:<hex>` (201), puis
//!    **suppression du GGUF source** (~6 Go libérés).
//!
//! Aucune dépendance à `AppHandle` : la progression remonte par callback, et
//! c'est LOT-09 (pipeline d'installation) qui la traduit en événement
//! `install://progress` et qui applique le préflight bloquant
//! (`preflight::gate`) **avant** d'appeler ce module.
//!
//! Réseau (§6.2) : le fallback est l'une des deux seules sorties autorisées.
//! [`FallbackDownloader`] n'accepte que des URL `https://` vers
//! `huggingface.co` / `hf.co` (et leurs sous-domaines CDN), y compris sur les
//! redirections. Les messages d'erreur sont en français neutre, sans détail
//! technique ni URL (REQ-029) ; les détails vont dans les logs (`tracing`).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

use crate::engine::client::PullProgress;
use crate::engine::OllamaClient;
use crate::error::{AppError, AppResult};

/// Message utilisateur de la SPEC (étape 3b) pour une coupure réseau.
pub const MSG_INTERRUPTED: &str = "Téléchargement interrompu, reprise automatique.";

/// Délai de connexion au serveur Hugging Face.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Délai maximal sans recevoir d'octet avant de considérer le flux coupé.
const STALL_TIMEOUT: Duration = Duration::from_secs(60);
/// Fréquence de persistance du curseur de reprise.
const STATE_SAVE_EVERY: u64 = 8 * 1024 * 1024;
/// Fréquence minimale d'émission de progression pendant le fallback.
const PROGRESS_EVERY: u64 = 1024 * 1024;
/// Nombre maximal de redirections suivies (HF → CDN).
const MAX_REDIRECTS: usize = 10;

/// Modèle à installer : tag Ollama pour le pull, et source HF directe (GGUF +
/// SHA256 publié) pour le fallback. Fourni par LOT-09 selon le profil ADR-04.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSource {
    /// Nom passé à `POST /api/pull` (ex. `hf.co/<org>/<repo>:Q4_K_M`).
    pub ollama_model: String,
    /// URL HTTPS directe du GGUF (`https://huggingface.co/.../resolve/...`).
    pub hf_url: String,
    /// SHA256 publié du GGUF (64 caractères hexadécimaux).
    pub sha256: String,
    /// Nom local du GGUF (sans séparateur de chemin), ex. `model-q4_k_m.gguf`.
    pub file_name: String,
}

impl ModelSource {
    /// Vérifie la forme de la source (hash, nom de fichier). L'URL est
    /// contrôlée par [`FallbackDownloader`].
    pub fn validate(&self) -> AppResult<()> {
        if !is_sha256_hex(&self.sha256) {
            return Err(AppError::Download(
                "Empreinte SHA256 de référence du modèle invalide.".into(),
            ));
        }
        let name = &self.file_name;
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name.contains("..")
            || name.starts_with('.')
        {
            return Err(AppError::Download(
                "Nom de fichier du modèle invalide.".into(),
            ));
        }
        Ok(())
    }

    /// Empreinte au format Ollama (`sha256:<hex minuscule>`).
    pub fn digest(&self) -> String {
        format!("sha256:{}", self.sha256.to_ascii_lowercase())
    }
}

/// Étape en cours, pour l'affichage de la progression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadPhase {
    /// `POST /api/pull` (voie principale).
    OllamaPull,
    /// Téléchargement HTTPS direct Hugging Face (fallback).
    Fallback,
    /// Calcul du SHA256 du fichier téléchargé.
    Verifying,
    /// `POST /api/blobs/sha256:…` vers le moteur local.
    Importing,
}

/// Progression remontée à LOT-09 (qui émet `install://progress`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadProgress {
    pub phase: DownloadPhase,
    /// Octets reçus (cumul, reprise incluse).
    pub completed: u64,
    /// Taille totale si connue.
    pub total: Option<u64>,
    /// Offset de reprise de la tentative courante (0 = départ à zéro).
    pub resumed_from: u64,
}

impl DownloadProgress {
    /// Pourcentage 0–100 si la taille totale est connue.
    pub fn percent(&self) -> Option<u8> {
        match self.total {
            Some(t) if t > 0 => Some(((self.completed.min(t) * 100) / t) as u8),
            _ => None,
        }
    }

    fn from_pull(p: &PullProgress) -> Option<Self> {
        match (p.completed, p.total) {
            (Some(completed), Some(total)) => Some(Self {
                phase: DownloadPhase::OllamaPull,
                completed,
                total: Some(total),
                resumed_from: 0,
            }),
            _ => None,
        }
    }
}

/// Voie par laquelle le modèle a été installé dans le magasin Ollama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelInstall {
    /// `POST /api/pull` réussi : le modèle est disponible sous ce nom.
    Pulled { model: String },
    /// Fallback : blob importé ; LOT-09 crée l'alias via
    /// `CreateRequest { files: {file_name → digest} }`.
    Imported { digest: String, file_name: String },
}

/// Curseur de reprise persisté (`<file_name>.state.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeState {
    pub url: String,
    pub sha256: String,
    pub total: Option<u64>,
    pub downloaded: u64,
}

/// Chemin du fichier partiel (GGUF en cours / téléchargé, avant import).
pub fn partial_path(work_dir: &Path, source: &ModelSource) -> PathBuf {
    work_dir.join(format!("{}.part", source.file_name))
}

/// Chemin du fichier d'état de reprise.
pub fn state_path(work_dir: &Path, source: &ModelSource) -> PathBuf {
    work_dir.join(format!("{}.state.json", source.file_name))
}

/// Lit l'état de reprise s'il correspond à cette source (même URL, même hash).
pub fn load_state(work_dir: &Path, source: &ModelSource) -> Option<ResumeState> {
    let raw = std::fs::read(state_path(work_dir, source)).ok()?;
    let state: ResumeState = serde_json::from_slice(&raw).ok()?;
    (state.url == source.hf_url && state.sha256.eq_ignore_ascii_case(&source.sha256))
        .then_some(state)
}

/// Offset à partir duquel le prochain téléchargement reprendra (0 si aucun
/// état valide). Le fichier partiel fait foi (écritures séquentielles) ; il
/// n'est pris en compte que si l'état persisté correspond à la source.
pub fn resume_offset(work_dir: &Path, source: &ModelSource) -> u64 {
    if load_state(work_dir, source).is_none() {
        return 0;
    }
    std::fs::metadata(partial_path(work_dir, source))
        .map(|m| m.len())
        .unwrap_or(0)
}

fn save_state(path: &Path, state: &ResumeState) -> AppResult<()> {
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec(state).map_err(|_| disk_error())?;
    std::fs::write(&tmp, bytes).map_err(|_| disk_error())?;
    std::fs::rename(&tmp, path).map_err(|_| disk_error())
}

/// Supprime le GGUF source et son état de reprise (après import réussi, ou
/// après un SHA256 non conforme). Idempotent.
pub fn remove_source(work_dir: &Path, source: &ModelSource) -> AppResult<()> {
    for path in [partial_path(work_dir, source), state_path(work_dir, source)] {
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                return Err(AppError::Download(
                    "Impossible de supprimer le fichier temporaire du modèle.".into(),
                ))
            }
        }
    }
    Ok(())
}

/// `true` si `s` est un SHA256 hexadécimal (64 caractères).
pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// SHA256 (hex minuscule) d'un fichier, lu en flux (fichiers de plusieurs Go).
pub async fn sha256_file(path: &Path) -> AppResult<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> AppResult<String> {
        let mut file = std::fs::File::open(&path).map_err(|_| {
            AppError::Download("Fichier du modèle introuvable pour la vérification.".into())
        })?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            let n = file.read(&mut buf).map_err(|_| {
                AppError::Download("Fichier du modèle illisible pour la vérification.".into())
            })?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect())
    })
    .await
    .map_err(|_| AppError::Download("Vérification du modèle interrompue.".into()))?
}

/// Contrôle SHA256 obligatoire avant import (REQ-004 crit. 2).
pub async fn verify_sha256(path: &Path, expected_hex: &str) -> AppResult<()> {
    let actual = sha256_file(path).await?;
    if actual.eq_ignore_ascii_case(expected_hex) {
        Ok(())
    } else {
        tracing::warn!(target: "download", "SHA256 non conforme : import refusé");
        Err(AppError::Download(
            "Le fichier du modèle téléchargé est corrompu (empreinte SHA256 non conforme) : \
             import refusé. Le téléchargement reprendra depuis le début."
                .into(),
        ))
    }
}

/// Importe un GGUF **déjà vérifié** dans le magasin Ollama
/// (`POST /api/blobs/sha256:<hex>`). Idempotent : ne repousse pas un blob
/// déjà connu du moteur. Renvoie l'empreinte `sha256:<hex>`.
pub async fn import_blob(
    client: &OllamaClient,
    path: &Path,
    sha256_hex: &str,
) -> AppResult<String> {
    let digest = format!("sha256:{}", sha256_hex.to_ascii_lowercase());
    if !client.blob_exists(&digest).await.unwrap_or(false) {
        client.push_blob_file(&digest, path).await?;
    }
    Ok(digest)
}

/// Contrôle d'une URL de fallback : `https://` vers `huggingface.co` / `hf.co`
/// (ou un de leurs sous-domaines). Sous la feature `testkit` uniquement,
/// `http://127.0.0.1` est aussi accepté (mock LOT-02).
pub fn is_allowed_url(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    if url.scheme() == "https" {
        return ["huggingface.co", "hf.co"]
            .iter()
            .any(|d| host == *d || host.ends_with(&format!(".{d}")));
    }
    cfg!(feature = "testkit") && url.scheme() == "http" && host == "127.0.0.1"
}

/// Analyse `Content-Range: bytes <start>-<end>/<total|*>` → `(start, total)`.
pub fn parse_content_range(value: &str) -> Option<(u64, Option<u64>)> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let (start, _end) = range.split_once('-')?;
    let start = start.trim().parse().ok()?;
    let total = match total.trim() {
        "*" => None,
        t => Some(t.parse().ok()?),
    };
    Some((start, total))
}

/// Client HTTPS du fallback Hugging Face (reprise `Range`, hôtes restreints).
#[derive(Debug, Clone)]
pub struct FallbackDownloader {
    http: reqwest::Client,
}

impl FallbackDownloader {
    pub fn new() -> AppResult<Self> {
        let policy = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS || !is_allowed_url(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        });
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(policy)
            .user_agent(concat!("LocaMail/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| AppError::Download("Client de téléchargement indisponible.".into()))?;
        Ok(Self { http })
    }

    /// Télécharge `source.hf_url` dans le fichier partiel, en reprenant au
    /// curseur persisté. Renvoie la taille finale. Une coupure laisse le
    /// fichier partiel et l'état sur disque, et renvoie [`MSG_INTERRUPTED`].
    pub async fn fetch(
        &self,
        source: &ModelSource,
        work_dir: &Path,
        on_progress: &mut dyn FnMut(&DownloadProgress),
    ) -> AppResult<u64> {
        source.validate()?;
        let url = reqwest::Url::parse(&source.hf_url).map_err(|_| forbidden_source())?;
        if !is_allowed_url(&url) {
            return Err(forbidden_source());
        }
        std::fs::create_dir_all(work_dir).map_err(|_| disk_error())?;
        let part = partial_path(work_dir, source);
        let state_file = state_path(work_dir, source);

        let mut state = load_state(work_dir, source).unwrap_or(ResumeState {
            url: source.hf_url.clone(),
            sha256: source.sha256.to_ascii_lowercase(),
            total: None,
            downloaded: 0,
        });
        let mut offset = resume_offset(work_dir, source);
        if offset == 0 {
            state.downloaded = 0;
            state.total = None;
        }

        // Déjà complet (ex. import précédent échoué) : rien à retélécharger.
        if let Some(total) = state.total {
            if offset == total && total > 0 {
                on_progress(&DownloadProgress {
                    phase: DownloadPhase::Fallback,
                    completed: total,
                    total: Some(total),
                    resumed_from: offset,
                });
                return Ok(total);
            }
        }

        let mut req = self.http.get(url);
        if offset > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={offset}-"));
        }
        let mut resp = req.send().await.map_err(|_| interrupted())?;
        let status = resp.status();
        let total = match status.as_u16() {
            206 => {
                let range = resp
                    .headers()
                    .get(reqwest::header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_content_range);
                match range {
                    Some((start, total)) if start == offset => total,
                    _ => {
                        // Le serveur ne reprend pas où on l'attend : repartir de zéro.
                        remove_source(work_dir, source)?;
                        return Err(interrupted());
                    }
                }
            }
            200 => {
                // Pas de reprise possible (ou départ à zéro) : on réécrit tout.
                offset = 0;
                resp.content_length()
            }
            416 if offset > 0 => {
                // Plage au-delà de la fin : le fichier est déjà complet.
                state.total = Some(offset);
                state.downloaded = offset;
                save_state(&state_file, &state)?;
                return Ok(offset);
            }
            code => {
                tracing::warn!(target: "download", status = code, "fallback HF : réponse inattendue");
                return Err(AppError::Download(format!(
                    "Le serveur de téléchargement du modèle a refusé la requête (HTTP {code})."
                )));
            }
        };

        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&part)
            .await
            .map_err(|_| disk_error())?;
        file.set_len(offset).await.map_err(|_| disk_error())?;
        file.seek(std::io::SeekFrom::Start(offset))
            .await
            .map_err(|_| disk_error())?;

        state.total = total;
        state.downloaded = offset;
        save_state(&state_file, &state)?;

        let resumed_from = offset;
        let mut completed = offset;
        let emit = |completed: u64, on_progress: &mut dyn FnMut(&DownloadProgress)| {
            on_progress(&DownloadProgress {
                phase: DownloadPhase::Fallback,
                completed,
                total,
                resumed_from,
            })
        };
        emit(completed, on_progress);
        let mut last_emit = completed;
        let mut last_save = completed;

        let outcome: AppResult<()> = loop {
            let chunk = match tokio::time::timeout(STALL_TIMEOUT, resp.chunk()).await {
                Ok(Ok(Some(chunk))) => chunk,
                Ok(Ok(None)) => break Ok(()),
                Ok(Err(_)) | Err(_) => break Err(interrupted()),
            };
            if file.write_all(&chunk).await.is_err() {
                break Err(disk_error());
            }
            completed += chunk.len() as u64;
            if completed - last_emit >= PROGRESS_EVERY {
                emit(completed, on_progress);
                last_emit = completed;
            }
            if completed - last_save >= STATE_SAVE_EVERY {
                let _ = file.flush().await;
                state.downloaded = completed;
                save_state(&state_file, &state)?;
                last_save = completed;
            }
        };

        // Toujours persister le curseur, même en cas de coupure (REQ-003).
        let _ = file.flush().await;
        let _ = file.sync_all().await;
        drop(file);
        state.downloaded = completed;
        if outcome.is_ok() && state.total.is_none() {
            state.total = Some(completed);
        }
        save_state(&state_file, &state)?;
        if completed != last_emit {
            emit(completed, on_progress);
        }
        outcome?;

        if let Some(total) = state.total {
            if completed != total {
                tracing::warn!(target: "download", completed, total, "fallback HF : flux incomplet");
                return Err(interrupted());
            }
        }
        Ok(completed)
    }
}

/// Fallback complet : téléchargement reprenable → SHA256 → import blob →
/// suppression du GGUF source. Un SHA256 non conforme supprime le fichier
/// corrompu (la relance repart de zéro) et **n'importe rien**.
pub async fn download_from_hf(
    client: &OllamaClient,
    fallback: &FallbackDownloader,
    source: &ModelSource,
    work_dir: &Path,
    on_progress: &mut dyn FnMut(&DownloadProgress),
) -> AppResult<String> {
    let size = fallback.fetch(source, work_dir, on_progress).await?;
    let part = partial_path(work_dir, source);

    on_progress(&DownloadProgress {
        phase: DownloadPhase::Verifying,
        completed: size,
        total: Some(size),
        resumed_from: 0,
    });
    if let Err(e) = verify_sha256(&part, &source.sha256).await {
        remove_source(work_dir, source)?;
        return Err(e);
    }

    on_progress(&DownloadProgress {
        phase: DownloadPhase::Importing,
        completed: size,
        total: Some(size),
        resumed_from: 0,
    });
    let digest = import_blob(client, &part, &source.sha256).await?;
    // Import réussi : libérer ~6 Go (REQ-003 crit. 2).
    remove_source(work_dir, source)?;
    Ok(digest)
}

/// Étape 3 du pipeline : `POST /api/pull`, puis fallback HF si le pull
/// échoue. À n'appeler qu'après un préflight non bloquant (LOT-09).
pub async fn install_model(
    client: &OllamaClient,
    fallback: &FallbackDownloader,
    source: &ModelSource,
    work_dir: &Path,
    on_progress: &mut dyn FnMut(&DownloadProgress),
) -> AppResult<ModelInstall> {
    source.validate()?;
    let pulled = client
        .pull(&source.ollama_model, |p| {
            if let Some(progress) = DownloadProgress::from_pull(p) {
                on_progress(&progress);
            }
        })
        .await;
    match pulled {
        Ok(()) => {
            // Un éventuel partiel d'un fallback antérieur ne sert plus.
            remove_source(work_dir, source)?;
            Ok(ModelInstall::Pulled {
                model: source.ollama_model.clone(),
            })
        }
        Err(_) => {
            tracing::warn!(target: "download", "pull Ollama en échec : bascule sur le fallback HF");
            let digest = download_from_hf(client, fallback, source, work_dir, on_progress).await?;
            Ok(ModelInstall::Imported {
                digest,
                file_name: source.file_name.clone(),
            })
        }
    }
}

fn interrupted() -> AppError {
    AppError::Download(MSG_INTERRUPTED.into())
}

fn disk_error() -> AppError {
    AppError::Download("Impossible d'écrire le fichier du modèle sur le disque.".into())
}

fn forbidden_source() -> AppError {
    AppError::Download("Source de téléchargement du modèle non autorisée.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> ModelSource {
        ModelSource {
            ollama_model: "hf.co/org/repo:Q4_K_M".into(),
            hf_url: "https://huggingface.co/org/repo/resolve/main/m.gguf".into(),
            sha256: "a".repeat(64),
            file_name: "m.gguf".into(),
        }
    }

    #[test]
    fn content_range_est_analyse() {
        assert_eq!(
            parse_content_range("bytes 12000-19999/20000"),
            Some((12000, Some(20000)))
        );
        assert_eq!(parse_content_range("bytes 5-9/*"), Some((5, None)));
        assert_eq!(parse_content_range("octets 5-9/10"), None);
        assert_eq!(parse_content_range("bytes x-9/10"), None);
    }

    #[test]
    fn seuls_hf_en_https_sont_autorises() {
        let ok = |u: &str| is_allowed_url(&reqwest::Url::parse(u).unwrap());
        assert!(ok("https://huggingface.co/a/b/resolve/main/m.gguf"));
        assert!(ok("https://cdn-lfs.huggingface.co/x"));
        assert!(ok("https://cas-bridge.xethub.hf.co/x"));
        assert!(!ok("http://huggingface.co/x"));
        assert!(!ok("https://evilhuggingface.co/x"));
        assert!(!ok("https://huggingface.co.evil.com/x"));
        assert!(!ok("https://example.com/m.gguf"));
        assert!(!ok("http://10.0.0.1/m.gguf"));
    }

    #[test]
    fn source_invalide_refusee() {
        assert!(source().validate().is_ok());
        let mut s = source();
        s.sha256 = "zz".into();
        assert!(s.validate().is_err());
        let mut s = source();
        s.file_name = "../x.gguf".into();
        assert!(s.validate().is_err());
        let mut s = source();
        s.file_name = "a/b.gguf".into();
        assert!(s.validate().is_err());
        assert_eq!(
            ModelSource {
                sha256: "AB".repeat(32),
                ..source()
            }
            .digest(),
            format!("sha256:{}", "ab".repeat(32))
        );
    }

    #[test]
    fn pourcentage_de_progression() {
        let p = DownloadProgress {
            phase: DownloadPhase::Fallback,
            completed: 60,
            total: Some(100),
            resumed_from: 60,
        };
        assert_eq!(p.percent(), Some(60));
        assert_eq!(
            DownloadProgress {
                total: None,
                ..p.clone()
            }
            .percent(),
            None
        );
    }

    #[test]
    fn etat_de_reprise_lie_a_la_source() {
        let dir = std::env::temp_dir().join(format!("locamail-dl-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = source();
        std::fs::write(partial_path(&dir, &s), vec![0u8; 42]).unwrap();
        // Partiel sans état : origine inconnue → départ à zéro.
        assert_eq!(resume_offset(&dir, &s), 0);
        save_state(
            &state_path(&dir, &s),
            &ResumeState {
                url: s.hf_url.clone(),
                sha256: s.sha256.clone(),
                total: Some(100),
                downloaded: 40,
            },
        )
        .unwrap();
        assert_eq!(resume_offset(&dir, &s), 42);
        // Autre hash publié → l'état ne s'applique pas.
        let other = ModelSource {
            sha256: "b".repeat(64),
            ..s.clone()
        };
        assert_eq!(resume_offset(&dir, &other), 0);
        remove_source(&dir, &s).unwrap();
        remove_source(&dir, &s).unwrap(); // idempotent
        assert!(!partial_path(&dir, &s).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
