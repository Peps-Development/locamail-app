//! Moteur Ollama embarqué — façade (LOT-07).
//!
//! - [`process`] : lancement du binaire ressource en processus enfant
//!   (`tokio::process::Command`, jamais un sidecar), port loopback aléatoire,
//!   environnement dédié, supervision (≤ 3 redémarrages), arrêt propre.
//! - [`client`] : client REST typé (`version`, `pull`, `blobs`, `create`,
//!   `show`, `chat`/`generate`, `ps`), URL injectable pour le mock LOT-02.
//!
//! La façade garde une instance unique pour l'app (les fonctions domaine ne
//! reçoivent pas d'`AppHandle`, cf. HANDOFF LOT-01). Consommateurs : LOT-08
//! (pull/blobs), LOT-09 (étape 2 du pipeline : [`start`]), LOT-16 (chat),
//! LOT-06 (export : [`logs_snapshot`]).

pub mod client;
pub mod process;

use std::sync::OnceLock;

use tokio::sync::Mutex;

pub use client::OllamaClient;
pub use process::{Engine, EngineConfig, EngineLogs, EngineStartError, MAX_RESTARTS};

use crate::error::{AppError, AppResult};

/// Version d'Ollama figée et embarquée (`resources/ollama/VERSION`, identique à
/// `scripts/fetch-ollama.sh`). Évite 0.34.2 (pulls hf.co cassés, R-08).
pub const PINNED_OLLAMA_VERSION: &str = include_str!("../../resources/ollama/VERSION");

/// Version figée sans espace final.
pub fn pinned_version() -> &'static str {
    PINNED_OLLAMA_VERSION.trim()
}

struct State {
    engine: Option<Engine>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(State { engine: None }))
}

/// Tampon de logs moteur, **hors** du verrou `State` : `EngineLogs` est déjà
/// thread-safe, et le diagnostic doit rester lisible pendant un redémarrage
/// qui tient le verrou jusqu'à ~120 s (revue vague 4, finding 3).
fn engine_logs() -> &'static EngineLogs {
    static LOGS: OnceLock<EngineLogs> = OnceLock::new();
    LOGS.get_or_init(EngineLogs::default)
}

/// Démarre le moteur de l'app (idempotent : renvoie le client existant s'il
/// répond, relance sinon dans la limite du budget de redémarrages).
pub async fn start(config: EngineConfig) -> AppResult<OllamaClient> {
    let mut guard = state().lock().await;
    if let Some(engine) = guard.engine.as_mut() {
        engine.ensure_healthy().await?;
        return Ok(engine.client().clone());
    }
    let engine = Engine::start_with_logs(config, engine_logs().clone()).await?;
    let client = engine.client().clone();
    guard.engine = Some(engine);
    Ok(client)
}

/// Démarre avec [`EngineConfig::production`].
pub async fn start_default() -> AppResult<OllamaClient> {
    start(EngineConfig::production()?).await
}

/// Client du moteur démarré, sinon erreur typée.
pub async fn client() -> AppResult<OllamaClient> {
    state()
        .lock()
        .await
        .engine
        .as_ref()
        .map(|e| e.client().clone())
        .ok_or_else(|| AppError::Engine("Le moteur d'inférence local n'est pas démarré.".into()))
}

/// Arrête le moteur (SIGTERM au groupe, SIGKILL après délai de grâce).
pub async fn stop() {
    let mut guard = state().lock().await;
    if let Some(mut engine) = guard.engine.take() {
        engine.stop().await;
    }
}

/// Logs moteur (stdout/stderr Ollama + supervision), y compris après un échec
/// de démarrage — à inclure dans l'export support (LOT-06). Ne prend pas le
/// verrou du moteur : disponible même pendant une relance en cours.
pub async fn logs_snapshot() -> Vec<String> {
    engine_logs().snapshot()
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_figee_valide_et_differente_de_0_34_2() {
        let v = super::pinned_version();
        assert_ne!(v, "0.34.2", "0.34.2 casse les pulls hf.co (R-08)");
        let parts: Vec<_> = v.split('.').collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
    }

    #[test]
    fn script_de_fetch_aligne_sur_la_version_figee() {
        let script = include_str!("../../../scripts/fetch-ollama.sh");
        let expected = format!("OLLAMA_VERSION=\"{}\"", super::pinned_version());
        assert!(script.contains(&expected));
    }
}
