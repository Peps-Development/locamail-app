//! Client REST typé du moteur Ollama embarqué (LOT-07).
//!
//! Pointe exclusivement sur l'instance loopback lancée par
//! [`super::process`] (`http://127.0.0.1:<port>`), ou sur une URL injectée en
//! test (mock LOT-02). Réutilisé par LOT-08 (pull/blobs), LOT-09 (create/ps)
//! et LOT-16 (chat).
//!
//! **REQ-029** : les messages d'erreur sont génériques (route + statut HTTP).
//! Ils ne reprennent jamais le corps d'une requête/réponse, qui peut contenir
//! du contenu de mail (chat) — les corps d'erreur Ollama ne sont pas recopiés.

use std::path::Path;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Délai de connexion TCP (loopback : une connexion lente = moteur absent).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// Délai de la sonde `GET /api/version`.
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
/// Plafond d'une ligne NDJSON de `/api/pull` (une ligne réelle fait < 1 Kio).
const PULL_LINE_MAX: usize = 64 * 1024;

/// Délais par route (revue vague 4, finding 2). Avant : seul `/api/version`
/// était borné — un moteur qui accepte la connexion puis se fige bloquait
/// `chat()` indéfiniment.
///
/// - `control` : routes de contrôle courtes (`show`, `ps`, `HEAD/POST` blob en
///   mémoire) — délai **total**.
/// - `create` : `/api/create` — délai total (assemblage à partir de blobs
///   déjà poussés, sans quantification lourde côté app).
/// - `inference` : `/api/chat` et `/api/generate` (non streamés) — délai total
///   couvrant le chargement du modèle + la génération.
/// - `pull_idle` : `/api/pull` en streaming — délai d'**inactivité** (aucun
///   octet reçu), pas total : un pull de plusieurs Go peut durer longtemps.
///
/// `push_blob_file` (GGUF de plusieurs Go en upload) n'a volontairement pas
/// de délai total ; il reste borné par `connect_timeout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineTimeouts {
    pub control: Duration,
    pub create: Duration,
    pub inference: Duration,
    pub pull_idle: Duration,
}

impl Default for EngineTimeouts {
    fn default() -> Self {
        Self {
            control: Duration::from_secs(10),
            create: Duration::from_secs(60),
            inference: Duration::from_secs(120),
            pull_idle: Duration::from_secs(60),
        }
    }
}

/// `GET /api/version`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VersionResponse {
    pub version: String,
}

/// Une ligne NDJSON de `POST /api/pull`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct PullProgress {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub total: Option<u64>,
    #[serde(default)]
    pub completed: Option<u64>,
    /// Présent quand Ollama signale une erreur dans le flux.
    #[serde(default)]
    pub error: Option<String>,
}

impl PullProgress {
    /// Pourcentage (0–100) si `total`/`completed` sont connus.
    pub fn percent(&self) -> Option<u8> {
        match (self.completed, self.total) {
            (Some(c), Some(t)) if t > 0 => Some(((c.min(t) * 100) / t) as u8),
            _ => None,
        }
    }
}

/// `POST /api/create` — création d'un modèle à partir de blobs déjà poussés
/// (`files` : nom de fichier → `sha256:<hex>`) ou d'un modèle de base.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateRequest {
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<std::collections::BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantize: Option<String>,
}

/// `POST /api/show`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ShowResponse {
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub parameters: Option<String>,
    #[serde(default)]
    pub modelfile: Option<String>,
    #[serde(default)]
    pub model_info: Option<serde_json::Value>,
    #[serde(default)]
    pub capabilities: Option<Vec<String>>,
}

/// Message de conversation (`/api/chat`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: content.into(),
        }
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
        }
    }
}

/// `POST /api/chat` (toujours `stream: false`).
#[derive(Debug, Clone, Default, Serialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    /// `"json"` ou un schéma JSON (sorties structurées, REQ-014).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_alive: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub think: Option<bool>,
    /// Probabilités des tokens générés (confiance calculée, F20).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logprobs: Option<bool>,
    /// Nombre d'alternatives par token (avec `logprobs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_logprobs: Option<u8>,
}

/// Probabilité d'un token généré (`logprobs` de `/api/chat`). Distribution
/// **avant** la contrainte de grammaire : les alternatives peuvent contenir
/// des tokens que le schéma interdit.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TokenLogprob {
    pub token: String,
    pub logprob: f64,
    #[serde(default)]
    pub top_logprobs: Vec<TopLogprob>,
}

/// Alternative pour un token (`top_logprobs`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TopLogprob {
    pub token: String,
    pub logprob: f64,
}

/// Réponse `/api/chat`.
#[derive(Debug, Clone, Deserialize)]
pub struct ChatResponse {
    #[serde(default)]
    pub model: String,
    pub message: ChatMessage,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub total_duration: Option<u64>,
    #[serde(default)]
    pub prompt_eval_count: Option<u64>,
    #[serde(default)]
    pub eval_count: Option<u64>,
    /// Présent si la requête demandait `logprobs`.
    #[serde(default)]
    pub logprobs: Option<Vec<TokenLogprob>>,
}

/// `POST /api/generate` (toujours `stream: false`).
#[derive(Debug, Clone, Default, Serialize)]
pub struct GenerateRequest {
    pub model: String,
    pub prompt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_alive: Option<String>,
}

/// Réponse `/api/generate`.
#[derive(Debug, Clone, Deserialize)]
pub struct GenerateResponse {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub response: String,
    #[serde(default)]
    pub done: bool,
}

/// Modèle chargé (`GET /api/ps`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RunningModel {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub size_vram: u64,
}

impl RunningModel {
    /// Part du modèle chargée en mémoire GPU (0.0–1.0) — contrôle VRAM ≥ 95 %.
    pub fn vram_ratio(&self) -> f64 {
        if self.size == 0 {
            0.0
        } else {
            self.size_vram as f64 / self.size as f64
        }
    }
}

/// `GET /api/ps`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PsResponse {
    #[serde(default)]
    pub models: Vec<RunningModel>,
}

#[derive(Serialize)]
struct PullBody<'a> {
    model: &'a str,
    stream: bool,
}

#[derive(Serialize)]
struct ShowBody<'a> {
    model: &'a str,
}

#[derive(Serialize)]
struct Streamless<'a, T: Serialize> {
    #[serde(flatten)]
    inner: &'a T,
    stream: bool,
}

/// Client REST typé d'une instance Ollama loopback. Clonable à bas coût.
#[derive(Debug, Clone)]
pub struct OllamaClient {
    http: reqwest::Client,
    base_url: String,
    timeouts: EngineTimeouts,
}

impl OllamaClient {
    /// `base_url` : `http://127.0.0.1:<port>` (production) ou URL du mock.
    pub fn new(base_url: impl Into<String>) -> AppResult<Self> {
        Self::with_timeouts(base_url, EngineTimeouts::default())
    }

    /// Comme [`Self::new`] avec des délais par route explicites (tests).
    pub fn with_timeouts(base_url: impl Into<String>, timeouts: EngineTimeouts) -> AppResult<Self> {
        let http = reqwest::Client::builder()
            // Jamais de proxy : le trafic moteur ne doit pas quitter la machine.
            .no_proxy()
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .map_err(|_| AppError::Engine("Client du moteur local indisponible.".into()))?;
        Ok(Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            timeouts,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    /// `GET /api/version` — sonde de santé (délai court).
    pub async fn version(&self) -> AppResult<VersionResponse> {
        let resp = self
            .http
            .get(self.url("/api/version"))
            .timeout(PROBE_TIMEOUT)
            .send()
            .await
            .map_err(|e| send_error(e, "/api/version"))?;
        decode(resp, "/api/version").await
    }

    /// `POST /api/pull` en streaming NDJSON ; `on_progress` reçoit chaque
    /// ligne. Erreur si le flux contient `error` ou ne se termine pas par
    /// `success`.
    pub async fn pull(
        &self,
        model: &str,
        mut on_progress: impl FnMut(&PullProgress),
    ) -> AppResult<()> {
        let idle = self.timeouts.pull_idle;
        let send = self
            .http
            .post(self.url("/api/pull"))
            .json(&PullBody {
                model,
                stream: true,
            })
            .send();
        let mut resp = tokio::time::timeout(idle, send)
            .await
            .map_err(|_| timed_out("/api/pull"))?
            .map_err(|e| send_error(e, "/api/pull"))?;
        if !resp.status().is_success() {
            return Err(http_error("/api/pull", resp.status()));
        }
        let mut buf: Vec<u8> = Vec::new();
        let mut success = false;
        let mut handle_line = |line: &[u8]| -> AppResult<()> {
            let line = trim_ascii(line);
            if line.is_empty() {
                return Ok(());
            }
            let progress: PullProgress = serde_json::from_slice(line).map_err(|_| {
                AppError::Engine("Réponse illisible du moteur local (/api/pull).".into())
            })?;
            if progress.error.is_some() {
                return Err(AppError::Engine(
                    "Le téléchargement du modèle par le moteur local a échoué.".into(),
                ));
            }
            if progress.status == "success" {
                success = true;
            }
            on_progress(&progress);
            Ok(())
        };
        loop {
            let chunk = tokio::time::timeout(idle, resp.chunk())
                .await
                .map_err(|_| timed_out("/api/pull"))?
                .map_err(|_| {
                    AppError::Engine("Flux interrompu avec le moteur local (/api/pull).".into())
                })?;
            let Some(chunk) = chunk else { break };
            buf.extend_from_slice(&chunk);
            while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                handle_line(&line)?;
            }
            // Borne défensive (revue vague 4, finding 4) : pas de ligne infinie.
            if buf.len() > PULL_LINE_MAX {
                return Err(AppError::Engine(
                    "Réponse illisible du moteur local (/api/pull).".into(),
                ));
            }
        }
        handle_line(&buf)?;
        if success {
            Ok(())
        } else {
            Err(AppError::Engine(
                "Le téléchargement du modèle s'est terminé de façon incomplète.".into(),
            ))
        }
    }

    /// `HEAD /api/blobs/<digest>` — `true` si le blob est déjà connu.
    pub async fn blob_exists(&self, digest: &str) -> AppResult<bool> {
        let resp = self
            .http
            .head(self.url(&blob_path(digest)?))
            .timeout(self.timeouts.control)
            .send()
            .await
            .map_err(|e| send_error(e, "/api/blobs"))?;
        Ok(resp.status().is_success())
    }

    /// `POST /api/blobs/<digest>` depuis la mémoire (petits fichiers, tests).
    pub async fn push_blob(&self, digest: &str, bytes: Vec<u8>) -> AppResult<()> {
        let resp = self
            .http
            .post(self.url(&blob_path(digest)?))
            .body(bytes)
            .timeout(self.timeouts.control)
            .send()
            .await
            .map_err(|e| send_error(e, "/api/blobs"))?;
        expect_success(resp, "/api/blobs").await
    }

    /// `POST /api/blobs/<digest>` en streaming depuis un fichier (GGUF de
    /// plusieurs Go, sans le charger en RAM). `Content-Length` explicite.
    pub async fn push_blob_file(&self, digest: &str, path: &Path) -> AppResult<()> {
        let file = tokio::fs::File::open(path)
            .await
            .map_err(|_| AppError::Engine("Fichier de modèle introuvable.".into()))?;
        let len = file
            .metadata()
            .await
            .map_err(|_| AppError::Engine("Fichier de modèle illisible.".into()))?
            .len();
        let resp = self
            .http
            .post(self.url(&blob_path(digest)?))
            .header(reqwest::header::CONTENT_LENGTH, len)
            .body(reqwest::Body::from(file))
            .send()
            .await
            .map_err(|e| send_error(e, "/api/blobs"))?;
        expect_success(resp, "/api/blobs").await
    }

    /// `POST /api/create` (non streamé).
    pub async fn create(&self, req: &CreateRequest) -> AppResult<()> {
        let resp = self
            .http
            .post(self.url("/api/create"))
            .json(&Streamless {
                inner: req,
                stream: false,
            })
            .timeout(self.timeouts.create)
            .send()
            .await
            .map_err(|e| send_error(e, "/api/create"))?;
        expect_success(resp, "/api/create").await
    }

    /// `POST /api/show`.
    pub async fn show(&self, model: &str) -> AppResult<ShowResponse> {
        let resp = self
            .http
            .post(self.url("/api/show"))
            .json(&ShowBody { model })
            .timeout(self.timeouts.control)
            .send()
            .await
            .map_err(|e| send_error(e, "/api/show"))?;
        decode(resp, "/api/show").await
    }

    /// `POST /api/chat` (non streamé).
    pub async fn chat(&self, req: &ChatRequest) -> AppResult<ChatResponse> {
        let resp = self
            .http
            .post(self.url("/api/chat"))
            .json(&Streamless {
                inner: req,
                stream: false,
            })
            .timeout(self.timeouts.inference)
            .send()
            .await
            .map_err(|e| send_error(e, "/api/chat"))?;
        decode(resp, "/api/chat").await
    }

    /// `POST /api/generate` (non streamé).
    pub async fn generate(&self, req: &GenerateRequest) -> AppResult<GenerateResponse> {
        let resp = self
            .http
            .post(self.url("/api/generate"))
            .json(&Streamless {
                inner: req,
                stream: false,
            })
            .timeout(self.timeouts.inference)
            .send()
            .await
            .map_err(|e| send_error(e, "/api/generate"))?;
        decode(resp, "/api/generate").await
    }

    /// `GET /api/ps`.
    pub async fn ps(&self) -> AppResult<PsResponse> {
        let resp = self
            .http
            .get(self.url("/api/ps"))
            .timeout(self.timeouts.control)
            .send()
            .await
            .map_err(|e| send_error(e, "/api/ps"))?;
        decode(resp, "/api/ps").await
    }
}

/// Valide `sha256:<64 hex>` (évite toute injection de chemin dans l'URL).
fn blob_path(digest: &str) -> AppResult<String> {
    let hex = digest.strip_prefix("sha256:").unwrap_or("");
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(format!("/api/blobs/{digest}"))
    } else {
        Err(AppError::Engine("Empreinte de blob invalide.".into()))
    }
}

fn trim_ascii(mut s: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = s {
        if first.is_ascii_whitespace() {
            s = rest;
        } else {
            break;
        }
    }
    while let [rest @ .., last] = s {
        if last.is_ascii_whitespace() {
            s = rest;
        } else {
            break;
        }
    }
    s
}

fn unreachable(route: &str) -> AppError {
    AppError::Engine(format!("Le moteur local ne répond pas ({route})."))
}

/// Délai dépassé : message distinct pour que l'appelant puisse relancer le
/// moteur / réessayer (REQ-029 : jamais de corps recopié).
fn timed_out(route: &str) -> AppError {
    AppError::Engine(format!(
        "Le moteur local n'a pas répondu dans le délai imparti ({route})."
    ))
}

fn send_error(e: reqwest::Error, route: &str) -> AppError {
    if e.is_timeout() {
        timed_out(route)
    } else {
        unreachable(route)
    }
}

fn body_error(e: reqwest::Error, route: &str) -> AppError {
    if e.is_timeout() {
        timed_out(route)
    } else {
        AppError::Engine(format!("Réponse illisible du moteur local ({route})."))
    }
}

fn http_error(route: &str, status: reqwest::StatusCode) -> AppError {
    AppError::Engine(format!(
        "Le moteur local a renvoyé une erreur ({route}, HTTP {}).",
        status.as_u16()
    ))
}

async fn decode<T: DeserializeOwned>(resp: reqwest::Response, route: &str) -> AppResult<T> {
    if !resp.status().is_success() {
        return Err(http_error(route, resp.status()));
    }
    resp.json::<T>().await.map_err(|e| body_error(e, route))
}

async fn expect_success(resp: reqwest::Response, route: &str) -> AppResult<()> {
    if resp.status().is_success() {
        Ok(())
    } else {
        Err(http_error(route, resp.status()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_path_refuse_les_empreintes_invalides() {
        let ok = format!("sha256:{}", "a".repeat(64));
        assert_eq!(blob_path(&ok).unwrap(), format!("/api/blobs/{ok}"));
        assert!(blob_path("sha256:../../etc").is_err());
        assert!(blob_path(&"a".repeat(64)).is_err());
        assert!(blob_path(&format!("sha256:{}", "g".repeat(64))).is_err());
    }

    #[test]
    fn pull_progress_calcule_le_pourcentage() {
        let p = PullProgress {
            total: Some(200),
            completed: Some(50),
            ..Default::default()
        };
        assert_eq!(p.percent(), Some(25));
        assert_eq!(PullProgress::default().percent(), None);
    }

    #[test]
    fn chat_request_force_stream_false() {
        let req = ChatRequest {
            model: "m".into(),
            messages: vec![ChatMessage::user("x")],
            ..Default::default()
        };
        let v = serde_json::to_value(Streamless {
            inner: &req,
            stream: false,
        })
        .unwrap();
        assert_eq!(v["stream"], serde_json::json!(false));
        assert!(v.get("format").is_none());
    }

    /// Serveur loopback qui accepte la connexion puis ne répond jamais.
    fn silent_server() -> (std::net::TcpListener, String) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        (l, url)
    }

    fn short() -> EngineTimeouts {
        EngineTimeouts {
            control: Duration::from_millis(200),
            create: Duration::from_millis(200),
            inference: Duration::from_millis(200),
            pull_idle: Duration::from_millis(200),
        }
    }

    #[tokio::test]
    async fn chat_borne_par_un_delai_si_le_moteur_se_fige() {
        let (_l, url) = silent_server();
        let c = OllamaClient::with_timeouts(url, short()).unwrap();
        let req = ChatRequest {
            model: "m".into(),
            messages: vec![ChatMessage::user("x")],
            ..Default::default()
        };
        let err = tokio::time::timeout(Duration::from_secs(5), c.chat(&req))
            .await
            .expect("chat doit rendre la main")
            .unwrap_err();
        assert!(err.to_string().contains("délai imparti"), "{err}");
    }

    #[tokio::test]
    async fn pull_borne_par_un_delai_d_inactivite() {
        let (_l, url) = silent_server();
        let c = OllamaClient::with_timeouts(url, short()).unwrap();
        let err = tokio::time::timeout(Duration::from_secs(5), c.pull("m", |_| {}))
            .await
            .expect("pull doit rendre la main")
            .unwrap_err();
        assert!(err.to_string().contains("délai imparti"), "{err}");
    }

    #[test]
    fn delais_par_defaut_adaptes_aux_routes() {
        let t = EngineTimeouts::default();
        assert_eq!(t.inference, Duration::from_secs(120));
        assert!(t.control < t.inference && t.control < t.pull_idle);
    }

    #[test]
    fn base_url_sans_slash_final() {
        let c = OllamaClient::new("http://127.0.0.1:1234/").unwrap();
        assert_eq!(c.base_url(), "http://127.0.0.1:1234");
    }
}
