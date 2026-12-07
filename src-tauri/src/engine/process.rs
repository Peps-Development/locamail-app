//! Processus enfant Ollama : port loopback aléatoire, environnement dédié,
//! supervision (sonde `GET /api/version`, redémarrage ≤ 3 fois) et arrêt
//! propre (LOT-07, REQ-002 étape 2, REQ-027).
//!
//! ## Mécanisme de lancement (décision orchestrateur, voir HANDOFF LOT-07)
//! Le binaire est une **ressource** du bundle, lancée depuis Rust par
//! `tokio::process::Command` — l'équivalent natif de la création de commande du
//! plugin shell, **jamais** un sidecar (l'API sidecar de Tauri est tuée ~550 ms
//! après lancement sur build signé, R-02 / REQ-032). Aucun plugin shell,
//! aucune permission `shell:*` : la webview n'a aucune surface d'exécution.
//!
//! ## Isolation (REQ-027)
//! - `OLLAMA_HOST=127.0.0.1:<port>` : écoute loopback uniquement, port choisi
//!   par l'OS ; jamais `0.0.0.0`.
//! - `env_clear()` : aucune variable `OLLAMA_*` de l'utilisateur (ex.
//!   `OLLAMA_HOST=0.0.0.0`, `OLLAMA_DEBUG`, `OLLAMA_ORIGINS`) ne fuit dans le
//!   moteur. `HOME` pointe vers un dossier propre à l'app : le moteur ne lit ni
//!   n'écrit `~/.ollama` de l'utilisateur.
//! - `OLLAMA_MODELS` : magasin de modèles de l'app — n'y sont stockés que des
//!   manifestes/blobs de modèle, jamais de contenu de mail (le serveur Ollama
//!   ne persiste pas les prompts ; `OLLAMA_DEBUG` n'est jamais positionné).

use std::collections::VecDeque;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};

use super::client::OllamaClient;
use crate::error::{AppError, AppResult};

/// Nombre maximal de redémarrages après le premier lancement (REQ-002 crit. 2).
pub const MAX_RESTARTS: u32 = 3;
/// Taille du tampon circulaire de logs moteur (lignes).
const LOG_CAPACITY: usize = 2000;
/// Longueur maximale d'une ligne de log conservée.
const LOG_LINE_MAX: usize = 1000;
/// Délai de grâce entre SIGTERM et SIGKILL à l'arrêt.
const STOP_GRACE: Duration = Duration::from_secs(5);
/// Identifiant de bundle (aligné sur `tauri.conf.json`).
const BUNDLE_ID: &str = "fr.locamail.app";

/// Configuration de lancement du moteur. Tout est injectable pour les tests.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Exécutable à lancer (binaire Ollama embarqué en production).
    pub program: PathBuf,
    /// Arguments (`["serve"]` en production).
    pub args: Vec<String>,
    /// `OLLAMA_MODELS` : magasin de modèles propre à l'app.
    pub models_dir: PathBuf,
    /// `HOME` du processus moteur (clés/état Ollama isolés de `~/.ollama`).
    pub home_dir: PathBuf,
    /// URL à sonder/utiliser à la place de `http://127.0.0.1:<port>` (mock
    /// LOT-02 en test). `None` en production.
    pub base_url_override: Option<String>,
    /// Délai laissé à chaque lancement pour répondre à `GET /api/version`.
    pub startup_timeout: Duration,
    /// Intervalle entre deux sondes pendant le démarrage.
    pub probe_interval: Duration,
    /// Redémarrages autorisés après le premier lancement.
    pub max_restarts: u32,
}

impl EngineConfig {
    /// Configuration par défaut pour `program` (arguments `serve`, 30 s de
    /// démarrage, 3 redémarrages).
    pub fn new(program: impl Into<PathBuf>, models_dir: impl Into<PathBuf>) -> Self {
        let models_dir = models_dir.into();
        let home_dir = models_dir
            .parent()
            .map(|p| p.join("home"))
            .unwrap_or_else(|| models_dir.join("home"));
        Self {
            program: program.into(),
            args: vec!["serve".into()],
            models_dir,
            home_dir,
            base_url_override: None,
            startup_timeout: Duration::from_secs(30),
            probe_interval: Duration::from_millis(200),
            max_restarts: MAX_RESTARTS,
        }
    }

    /// Configuration de production : binaire résolu dans les ressources du
    /// bundle, magasin sous `~/Library/Application Support/fr.locamail.app`.
    /// Avec la feature `testkit`, `LOCAMAIL_TEST_OLLAMA_BASE_URL` (convention
    /// LOT-02) redirige la sonde et le client vers le mock.
    pub fn production() -> AppResult<Self> {
        let program = resolve_bundled_binary().ok_or_else(|| {
            AppError::Engine("Le moteur d'inférence local est absent de l'application.".into())
        })?;
        let root = app_data_dir()?.join("ollama");
        #[allow(unused_mut)]
        let mut config = Self::new(program, root.join("models"));
        #[cfg(feature = "testkit")]
        if let Ok(url) = std::env::var(crate::testkit::OLLAMA_BASE_URL_ENV_VAR) {
            config.base_url_override = Some(url);
        }
        Ok(config)
    }
}

/// `~/Library/Application Support/fr.locamail.app` (sans `AppHandle`,
/// cf. HANDOFF LOT-01 risque 2).
fn app_data_dir() -> AppResult<PathBuf> {
    std::env::var_os("HOME")
        .map(|home| {
            PathBuf::from(home)
                .join("Library/Application Support")
                .join(BUNDLE_ID)
        })
        .ok_or_else(|| AppError::Engine("Dossier de données de l'application introuvable.".into()))
}

/// Chemin du binaire relatif au dossier de ressources Tauri
/// (`app.path().resource_dir()`), selon `bundle.resources` :
/// `resources/ollama/` → `<resource_dir>/ollama/`.
pub fn bundled_binary_in(resource_dir: &Path) -> PathBuf {
    resource_dir.join("ollama").join("bin").join("ollama")
}

/// Résout le binaire embarqué sans `AppHandle` : bundle `.app`
/// (`Contents/MacOS/../Resources`), puis copie de dev faite par `tauri-build`
/// à côté de l'exécutable, puis (build debug) les sources.
pub fn resolve_bundled_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        candidates.push(bundled_binary_in(&exe_dir.join("../Resources")));
        candidates.push(bundled_binary_in(&exe_dir));
    }
    if cfg!(debug_assertions) {
        candidates.push(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("resources")
                .join("ollama")
                .join("bin")
                .join("ollama"),
        );
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Variables d'environnement du moteur (SPEC Module 1 étape 2).
pub fn engine_env(port: u16, config: &EngineConfig) -> Vec<(String, String)> {
    vec![
        ("OLLAMA_HOST".into(), format!("127.0.0.1:{port}")),
        (
            "OLLAMA_MODELS".into(),
            config.models_dir.to_string_lossy().into_owned(),
        ),
        ("OLLAMA_KV_CACHE_TYPE".into(), "q8_0".into()),
        ("OLLAMA_FLASH_ATTENTION".into(), "1".into()),
        ("OLLAMA_NUM_PARALLEL".into(), "1".into()),
        (
            "HOME".into(),
            config.home_dir.to_string_lossy().into_owned(),
        ),
        ("PATH".into(), "/usr/bin:/bin:/usr/sbin:/sbin".into()),
        (
            "TMPDIR".into(),
            std::env::temp_dir().to_string_lossy().into_owned(),
        ),
    ]
}

/// Port TCP libre sur `127.0.0.1` choisi par l'OS.
pub fn free_loopback_port() -> AppResult<u16> {
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .map_err(|_| AppError::Engine("Aucun port local disponible pour le moteur.".into()))
}

/// Tampon circulaire des logs moteur (stdout/stderr Ollama + événements de
/// supervision), exportable pour le support (LOT-06 l'agrège).
#[derive(Debug, Clone, Default)]
pub struct EngineLogs(Arc<Mutex<VecDeque<String>>>);

impl EngineLogs {
    pub fn push(&self, line: impl AsRef<str>) {
        let line = line.as_ref();
        let line = match line.char_indices().nth(LOG_LINE_MAX) {
            Some((idx, _)) => format!("{}…", &line[..idx]),
            None => line.to_string(),
        };
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() >= LOG_CAPACITY {
            guard.pop_front();
        }
        guard.push_back(line);
    }

    pub fn snapshot(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    /// Écrit les logs dans `path` (une ligne par entrée).
    pub fn write_to(&self, path: &Path) -> AppResult<()> {
        let mut text = self.snapshot().join("\n");
        text.push('\n');
        std::fs::write(path, text)
            .map_err(|_| AppError::Engine("Impossible d'écrire les journaux du moteur.".into()))
    }
}

/// Échec définitif du démarrage : erreur typée + logs exportables.
#[derive(Debug, Clone)]
pub struct EngineStartError {
    /// Lancements effectués (1 + redémarrages).
    pub attempts: u32,
    pub logs: EngineLogs,
}

impl From<EngineStartError> for AppError {
    fn from(e: EngineStartError) -> Self {
        AppError::Engine(format!(
            "Le moteur d'inférence local ne répond pas après {} tentative(s) de démarrage. \
             Exportez les journaux pour le support.",
            e.attempts
        ))
    }
}

/// Groupes de processus vivants, tués par le hook `atexit` si l'app se ferme
/// sans appeler [`Engine::stop`] (lib.rs est figé : pas de `RunEvent::Exit`).
static LIVE_GROUPS: Mutex<Vec<i32>> = Mutex::new(Vec::new());
static ATEXIT: Once = Once::new();

extern "C" fn kill_live_groups_at_exit() {
    let groups = match LIVE_GROUPS.try_lock() {
        Ok(g) => g.clone(),
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner().clone(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    for pgid in groups {
        signal_group(pgid, libc::SIGTERM);
    }
}

fn register_group(pgid: i32) {
    ATEXIT.call_once(|| {
        // SAFETY: enregistre une fonction `extern "C"` sans capture ; appelée
        // par `exit()` (Tauri termine via `std::process::exit`).
        unsafe {
            libc::atexit(kill_live_groups_at_exit);
        }
    });
    LIVE_GROUPS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(pgid);
}

fn unregister_group(pgid: i32) {
    LIVE_GROUPS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|g| *g != pgid);
}

fn signal_group(pgid: i32, sig: libc::c_int) {
    if pgid > 1 {
        // SAFETY: `kill(2)` sur un groupe que nous avons créé (`process_group(0)`).
        unsafe {
            libc::kill(-pgid, sig);
        }
    }
}

/// Instance vivante (processus + groupe).
struct Running {
    child: Child,
    pgid: i32,
    port: u16,
}

impl Running {
    async fn terminate(mut self) {
        signal_group(self.pgid, libc::SIGTERM);
        if tokio::time::timeout(STOP_GRACE, self.child.wait())
            .await
            .is_err()
        {
            signal_group(self.pgid, libc::SIGKILL);
            let _ = self.child.kill().await;
        }
        unregister_group(self.pgid);
        self.pgid = 0;
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Filet si `terminate` n'a pas été appelé (panique, drop implicite) ;
        // `kill_on_drop` complète par un SIGKILL du leader.
        if self.pgid > 0 {
            signal_group(self.pgid, libc::SIGTERM);
            unregister_group(self.pgid);
        }
    }
}

/// Moteur Ollama supervisé.
pub struct Engine {
    config: EngineConfig,
    logs: EngineLogs,
    running: Option<Running>,
    client: OllamaClient,
    version: String,
    launches: u32,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("base_url", &self.client.base_url())
            .field("version", &self.version)
            .field("launches", &self.launches)
            .finish()
    }
}

impl Engine {
    /// Lance le moteur et attend `GET /api/version` ; en cas d'échec,
    /// relance jusqu'à `max_restarts` fois (nouveau port à chaque fois), puis
    /// renvoie [`EngineStartError`] avec les logs.
    pub async fn start(config: EngineConfig) -> Result<Self, EngineStartError> {
        Self::start_with_logs(config, EngineLogs::default()).await
    }

    /// Idem avec un tampon de logs fourni (partagé avec la façade).
    pub async fn start_with_logs(
        config: EngineConfig,
        logs: EngineLogs,
    ) -> Result<Self, EngineStartError> {
        let mut launches = 0;
        let max_launches = 1 + config.max_restarts;
        while launches < max_launches {
            launches += 1;
            match launch(&config, &logs, launches).await {
                Ok((running, client, version)) => {
                    return Ok(Self {
                        config,
                        logs,
                        running: Some(running),
                        client,
                        version,
                        launches,
                    });
                }
                Err(()) if launches < max_launches => {
                    logs.push(format!(
                        "[supervision] redémarrage {}/{}",
                        launches, config.max_restarts
                    ));
                }
                Err(()) => {}
            }
        }
        logs.push(format!(
            "[supervision] échec définitif après {launches} lancement(s)"
        ));
        Err(EngineStartError {
            attempts: launches,
            logs,
        })
    }

    /// Client REST de l'instance courante.
    pub fn client(&self) -> &OllamaClient {
        &self.client
    }

    /// Version annoncée par `GET /api/version`.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Port loopback de l'instance courante.
    pub fn port(&self) -> Option<u16> {
        self.running.as_ref().map(|r| r.port)
    }

    /// PID du processus moteur courant.
    pub fn pid(&self) -> Option<u32> {
        self.running.as_ref().and_then(|r| r.child.id())
    }

    /// Lancements effectués depuis la création (1 + redémarrages).
    pub fn launches(&self) -> u32 {
        self.launches
    }

    pub fn logs(&self) -> &EngineLogs {
        &self.logs
    }

    /// Vérifie que le moteur vit et répond ; sinon le relance dans la limite
    /// du budget de redémarrages restant (partagé avec le démarrage).
    pub async fn ensure_healthy(&mut self) -> AppResult<()> {
        let alive = match self.running.as_mut() {
            Some(r) => matches!(r.child.try_wait(), Ok(None)),
            None => false,
        };
        if alive && self.client.version().await.is_ok() {
            return Ok(());
        }
        self.logs
            .push("[supervision] moteur injoignable, tentative de relance");
        if let Some(r) = self.running.take() {
            r.terminate().await;
        }
        let max_launches = 1 + self.config.max_restarts;
        while self.launches < max_launches {
            self.launches += 1;
            if let Ok((running, client, version)) =
                launch(&self.config, &self.logs, self.launches).await
            {
                self.running = Some(running);
                self.client = client;
                self.version = version;
                return Ok(());
            }
        }
        Err(EngineStartError {
            attempts: self.launches,
            logs: self.logs.clone(),
        }
        .into())
    }

    /// Arrêt propre : SIGTERM au groupe, SIGKILL après délai de grâce.
    pub async fn stop(&mut self) {
        if let Some(r) = self.running.take() {
            self.logs.push("[supervision] arrêt du moteur");
            r.terminate().await;
        }
    }
}

/// Un lancement + attente de la sonde. `Err(())` : détail déjà dans les logs.
async fn launch(
    config: &EngineConfig,
    logs: &EngineLogs,
    attempt: u32,
) -> Result<(Running, OllamaClient, String), ()> {
    let port = free_loopback_port().map_err(|_| {
        logs.push("[supervision] aucun port loopback libre");
    })?;
    for dir in [&config.models_dir, &config.home_dir] {
        if std::fs::create_dir_all(dir).is_err() {
            logs.push("[supervision] impossible de créer les dossiers du moteur");
            return Err(());
        }
    }
    let mut cmd = Command::new(&config.program);
    cmd.args(&config.args)
        .env_clear()
        .envs(engine_env(port, config))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .process_group(0);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            logs.push(format!(
                "[supervision] lancement {attempt} impossible : {}",
                e.kind()
            ));
            return Err(());
        }
    };
    let pgid = child.id().map(|p| p as i32).unwrap_or(0);
    register_group(pgid);
    logs.push(format!(
        "[supervision] lancement {attempt} (pid {pgid}, 127.0.0.1:{port})"
    ));
    if let Some(out) = child.stdout.take() {
        pump(out, logs.clone(), attempt);
    }
    if let Some(err) = child.stderr.take() {
        pump(err, logs.clone(), attempt);
    }
    let running = Running { child, pgid, port };

    let base_url = config
        .base_url_override
        .clone()
        .unwrap_or_else(|| format!("http://127.0.0.1:{port}"));
    let Ok(client) = OllamaClient::new(base_url) else {
        running.terminate().await;
        return Err(());
    };

    let deadline = tokio::time::Instant::now() + config.startup_timeout;
    let mut running = running;
    loop {
        if let Ok(Some(status)) = running.child.try_wait() {
            logs.push(format!(
                "[supervision] le moteur s'est arrêté au démarrage ({status})"
            ));
            running.terminate().await;
            return Err(());
        }
        if let Ok(v) = client.version().await {
            logs.push(format!("[supervision] moteur prêt (version {})", v.version));
            return Ok((running, client, v.version));
        }
        if tokio::time::Instant::now() >= deadline {
            logs.push(format!(
                "[supervision] pas de réponse à /api/version en {} ms",
                config.startup_timeout.as_millis()
            ));
            running.terminate().await;
            return Err(());
        }
        tokio::time::sleep(config.probe_interval).await;
    }
}

/// Recopie stdout/stderr du moteur dans le tampon de logs.
fn pump(stream: impl AsyncRead + Unpin + Send + 'static, logs: EngineLogs, attempt: u32) {
    tokio::spawn(async move {
        let mut lines = BufReader::new(stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            // Repli de rédaction (adresses e-mail) : la garantie ne dépend
            // plus uniquement du niveau de log d'Ollama (revue vague 4,
            // finding 8). Pas de masquage « jeton » : Ollama tourne avec
            // `env_clear` et ne voit aucun jeton ; chemins/empreintes restent
            // lisibles pour le support.
            logs.push(format!(
                "[ollama#{attempt}] {}",
                crate::logging::scrub_emails(&line)
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> EngineConfig {
        EngineConfig::new("/bin/false", "/tmp/locamail-test/ollama/models")
    }

    #[test]
    fn env_impose_loopback_et_reglages_spec() {
        let env = engine_env(4242, &cfg());
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("OLLAMA_HOST"), Some("127.0.0.1:4242"));
        assert_eq!(get("OLLAMA_KV_CACHE_TYPE"), Some("q8_0"));
        assert_eq!(get("OLLAMA_FLASH_ATTENTION"), Some("1"));
        assert_eq!(get("OLLAMA_NUM_PARALLEL"), Some("1"));
        assert_eq!(
            get("OLLAMA_MODELS"),
            Some("/tmp/locamail-test/ollama/models")
        );
        assert_eq!(get("HOME"), Some("/tmp/locamail-test/ollama/home"));
        assert!(get("OLLAMA_DEBUG").is_none());
        assert!(!env.iter().any(|(_, v)| v.contains("0.0.0.0")));
    }

    #[test]
    fn port_libre_en_loopback() {
        let port = free_loopback_port().unwrap();
        assert!(TcpListener::bind(("127.0.0.1", port)).is_ok());
    }

    #[test]
    fn logs_bornes_et_lignes_tronquees() {
        let logs = EngineLogs::default();
        for i in 0..(LOG_CAPACITY + 10) {
            logs.push(format!("l{i}"));
        }
        let snap = logs.snapshot();
        assert_eq!(snap.len(), LOG_CAPACITY);
        assert_eq!(snap[0], "l10");
        logs.push("x".repeat(LOG_LINE_MAX + 50));
        assert_eq!(
            logs.snapshot().last().unwrap().chars().count(),
            LOG_LINE_MAX + 1
        );
    }

    #[test]
    fn chemin_ressource_du_bundle() {
        assert_eq!(
            bundled_binary_in(Path::new("/App.app/Contents/Resources")),
            PathBuf::from("/App.app/Contents/Resources/ollama/bin/ollama")
        );
    }

    #[test]
    fn erreur_de_demarrage_typee_et_generique() {
        let err: AppError = EngineStartError {
            attempts: 4,
            logs: EngineLogs::default(),
        }
        .into();
        assert_eq!(err.kind(), crate::error::AppErrorKind::Engine);
        assert!(err.to_string().contains("4 tentative"));
    }
}
