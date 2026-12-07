//! Journalisation expurgée, export de logs et télémétrie opt-in (LOT-06, REQ-029).
//!
//! # Garanties (par conception, pas par filtre a posteriori)
//!
//! 1. **Types wrappés** : tout contenu de mail (sujet, corps, expéditeur,
//!    résumé, extrait) ou secret passé à un log DOIT être enveloppé dans
//!    [`Redacted`] — son `Debug`/`Display` n'écrit que `[REDACTED]`, la valeur
//!    n'est donc jamais formatée. Les mails se désignent par [`opaque_id`]
//!    (hachage à clé aléatoire par processus), jamais par leur identifiant brut.
//! 2. **Couche `tracing` de rédaction** ([`RedactingLayer`]) : au moment où
//!    l'événement est enregistré (avant tout stockage) :
//!    - les champs au nom sensible (`subject`, `body`, `from`, `to`, `summary`,
//!      `snippet`, `token`, `email`… — étendu V2, LOT-V2-08, SPEC-V2 REQ-029 :
//!      `draft`, `preview`, `style`, `tone`, `signature`, `greeting`, `closing`,
//!      `formality`) sont remplacés par `[REDACTED]` quelle que soit leur valeur ;
//!    - toute valeur texte de champ contenant un espace (texte libre) est
//!      remplacée par `[REDACTED]` : seuls nombres, booléens et jetons courts
//!      (identifiants opaques, codes d'état) survivent — **y compris sous un
//!      nom de champ neutre** : un corps de brouillon/mail complet ou un
//!      exemple de formule de style loggé par erreur sous un nom quelconque
//!      reste expurgé dès qu'il contient un espace (voir
//!      `tests::corpus_v2_*` ci-dessous) ;
//!    - défense en profondeur : adresses e-mail et jetons (`ya29.`, `1//`,
//!      JWT, `GOCSPX-`, chaînes base64 ≥ 32 car.) sont masqués dans le message ;
//!    - les champs de *span* ne sont jamais enregistrés.
//! 3. **Export** ([`export_logs`]) : recopie le tampon déjà expurgé — aucun
//!    post-traitement n'est nécessaire (ni tenté).
//! 4. **Réglage télémétrie** ([`Telemetry`]) : désactivé par défaut. Depuis
//!    LOT-V2-24 (décision utilisateur 2026-10-24), il ne porte plus que le
//!    consentement au comptage d'installation (`install_ping`, REQ-040) :
//!    les compteurs d'usage locaux (`Metric`/`DurationMetric`, jamais émis
//!    hors du poste) et leur bloc « Statistiques d'usage anonymes » du
//!    tableau de bord ont été retirés.
//!
//! # Règle transverse pour les autres lots
//! ```ignore
//! use crate::logging::{opaque_id, Redacted};
//! tracing::warn!(mail = %opaque_id(&msg.id), subject = ?Redacted(&msg.subject),
//!                "classification échouée");
//! ```
//! Ne jamais interpoler du contenu dans le message (`warn!("… {}", subject)`).

use std::collections::VecDeque;
use std::fmt;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

use crate::error::{AppError, AppResult};

/// Identifiant du bundle (aligné sur `tauri.conf.json`), sert au dossier app.
const APP_DIR_NAME: &str = crate::store::APP_IDENTIFIER;
/// Nombre maximal de lignes conservées dans le tampon en mémoire.
pub const LOG_BUFFER_CAPACITY: usize = 10_000;
/// Marqueur écrit à la place de toute valeur expurgée.
pub const REDACTED: &str = "[REDACTED]";

// ---------------------------------------------------------------------------
// Types wrappés
// ---------------------------------------------------------------------------

/// Enveloppe une valeur sensible : `Debug` et `Display` n'écrivent jamais la
/// valeur, seulement `[REDACTED]`.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Redacted<T>(pub T);

impl<T> Redacted<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }

    /// Accès explicite à la valeur (jamais à passer à un log).
    pub fn expose(&self) -> &T {
        &self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

impl<T> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

/// Identifiant opaque d'un mail/thread pour les logs : hachage à clé aléatoire
/// tirée au démarrage du processus. Stable pendant l'exécution (corrélation des
/// lignes), non réversible et non corrélable entre deux exécutions.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpaqueId(u64);

impl fmt::Display for OpaqueId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "m-{:016x}", self.0)
    }
}

impl fmt::Debug for OpaqueId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Calcule l'[`OpaqueId`] d'un identifiant brut (id Gmail, thread…).
pub fn opaque_id(raw: &str) -> OpaqueId {
    static KEY: OnceLock<std::collections::hash_map::RandomState> = OnceLock::new();
    let mut hasher = KEY
        .get_or_init(std::collections::hash_map::RandomState::new)
        .build_hasher();
    hasher.write(raw.as_bytes());
    OpaqueId(hasher.finish())
}

// ---------------------------------------------------------------------------
// Rédaction
// ---------------------------------------------------------------------------

/// Noms de champs toujours expurgés (correspondance exacte, insensible à la casse).
const SENSITIVE_EXACT: &[&str] = &["from", "to", "cc", "bcc", "reply_to", "raw", "text", "key"];
/// Fragments de noms de champs toujours expurgés.
const SENSITIVE_PARTS: &[&str] = &[
    "subject",
    "body",
    "sender",
    "recipient",
    "summary",
    "snippet",
    "content",
    "excerpt",
    "attachment",
    "header",
    "email",
    "address",
    "token",
    "secret",
    "password",
    "credential",
    "cookie",
    "authorization",
    // Étendu V2 (LOT-V2-08, SPEC-V2 REQ-029/039) : corps de brouillon
    // (`draft_record.draft_text`), aperçu éditable (`DraftPreview.text`,
    // couvert par `SENSITIVE_EXACT` ci-dessous), et contenu du profil de
    // style (`style_profile.tone`/`signature`/`greeting_examples`/
    // `closing_examples`/`formality`) — jamais en log, même sous forme de
    // valeur courte (un mot) sans espace, où le filet « texte libre »
    // ci-dessous ne s'appliquerait pas.
    "draft",
    "preview",
    "style",
    "tone",
    "signature",
    "greeting",
    "closing",
    "formality",
];

/// `true` si un champ de ce nom ne doit jamais apparaître en clair.
pub fn is_sensitive_field(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_EXACT.contains(&lower.as_str()) || SENSITIVE_PARTS.iter().any(|p| lower.contains(p))
}

fn looks_like_email(word: &str) -> bool {
    match word.find('@') {
        Some(at) => word[at + 1..].contains('.') || at > 0,
        None => false,
    }
}

fn looks_like_token(word: &str) -> bool {
    let trimmed = word.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | ')' | '('));
    let value = trimmed.rsplit_once('=').map_or(trimmed, |(_, v)| v);
    const PREFIXES: &[&str] = &["ya29.", "1//", "eyJ", "GOCSPX-", "sk-", "ghp_"];
    if PREFIXES.iter().any(|p| value.starts_with(p)) {
        return true;
    }
    value.len() >= 32
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+' | '/' | '='))
}

/// Défense en profondeur : masque adresses e-mail et jetons dans un texte.
/// Ce n'est PAS le mécanisme principal (voir [`Redacted`]).
pub fn scrub(text: &str) -> String {
    scrub_with(text, true)
}

/// Variante de [`scrub`] qui ne masque que les adresses e-mail. Utilisée pour
/// les logs bruts d'Ollama (processus lancé avec `env_clear`, qui ne voit
/// jamais de jeton) : l'heuristique « jeton » masquerait chemins et empreintes
/// utiles au diagnostic.
pub fn scrub_emails(text: &str) -> String {
    scrub_with(text, false)
}

fn scrub_with(text: &str, tokens: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut after_bearer = false;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end_matches(char::is_whitespace);
        let ws = &piece[word.len()..];
        if word.is_empty() {
            out.push_str(ws);
            continue;
        }
        if looks_like_email(word) {
            out.push_str("[EMAIL]");
        } else if tokens && (after_bearer || looks_like_token(word)) {
            out.push_str("[TOKEN]");
        } else {
            out.push_str(word);
        }
        after_bearer = word.eq_ignore_ascii_case("bearer");
        out.push_str(ws);
    }
    out
}

/// Normalise la valeur texte d'un champ (non-message) : champ sensible ou
/// texte libre ⇒ `[REDACTED]`, sinon jeton court nettoyé.
fn sanitize_field_value(name: &str, value: &str) -> String {
    if is_sensitive_field(name) || value.chars().any(char::is_whitespace) || value.len() > 128 {
        REDACTED.to_string()
    } else {
        scrub(value)
    }
}

#[derive(Default)]
struct RedactingVisitor {
    message: String,
    fields: Vec<(&'static str, String)>,
}

impl RedactingVisitor {
    fn push_text(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = scrub(value);
        } else {
            self.fields
                .push((field.name(), sanitize_field_value(field.name(), value)));
        }
    }

    fn push_plain(&mut self, field: &Field, value: String) {
        let value = if is_sensitive_field(field.name()) {
            REDACTED.to_string()
        } else {
            value
        };
        self.fields.push((field.name(), value));
    }
}

impl Visit for RedactingVisitor {
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.push_plain(field, value.to_string());
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.push_plain(field, value.to_string());
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.push_plain(field, value.to_string());
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.push_plain(field, value.to_string());
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        self.push_text(field, value);
    }
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.push_text(field, &format!("{value:?}"));
    }
}

/// Tampon circulaire des lignes de log **déjà expurgées**.
#[derive(Debug)]
pub struct LogBuffer {
    lines: Mutex<VecDeque<String>>,
    capacity: usize,
}

impl LogBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            lines: Mutex::new(VecDeque::with_capacity(capacity.min(1024))),
            capacity: capacity.max(1),
        }
    }

    fn push(&self, line: String) {
        let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        if lines.len() >= self.capacity {
            lines.pop_front();
        }
        lines.push_back(line);
    }

    /// Copie des lignes (déjà expurgées).
    pub fn snapshot(&self) -> Vec<String> {
        let lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        lines.iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.lines.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Couche `tracing` qui expurge chaque événement avant de le stocker.
pub struct RedactingLayer {
    buffer: Arc<LogBuffer>,
}

impl RedactingLayer {
    pub fn new(buffer: Arc<LogBuffer>) -> Self {
        Self { buffer }
    }
}

impl<S: Subscriber> Layer<S> for RedactingLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let mut visitor = RedactingVisitor::default();
        event.record(&mut visitor);
        let meta = event.metadata();
        let mut line = format!(
            "{} {:<5} {}: {}",
            unix_millis(),
            meta.level(),
            meta.target(),
            visitor.message
        );
        for (name, value) in visitor.fields {
            line.push(' ');
            line.push_str(name);
            line.push('=');
            line.push_str(&value);
        }
        self.buffer.push(line);
    }
}

fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Initialisation globale + export
// ---------------------------------------------------------------------------

fn global_buffer() -> &'static Arc<LogBuffer> {
    static BUFFER: OnceLock<Arc<LogBuffer>> = OnceLock::new();
    BUFFER.get_or_init(|| Arc::new(LogBuffer::new(LOG_BUFFER_CAPACITY)))
}

/// Installe le subscriber global expurgé (idempotent). Si un autre subscriber
/// global est déjà installé (ex. tests), il est conservé.
///
/// Appelé paresseusement par les commandes de ce module ; `lib.rs` (figé)
/// devrait l'appeler dès le démarrage — voir HANDOFF LOT-06.
pub fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let max_level = if cfg!(debug_assertions) {
            Level::DEBUG
        } else {
            Level::INFO
        };
        let subscriber = tracing_subscriber::registry()
            .with(RedactingLayer::new(Arc::clone(global_buffer())))
            .with(tracing_subscriber::filter::LevelFilter::from_level(
                max_level,
            ));
        let _ = tracing::subscriber::set_global_default(subscriber);
    });
}

/// Dossier de données applicatif — délègue à [`crate::store::data_dir`] pour
/// que base chiffrée, préférences, télémétrie et export partagent **le même**
/// dossier (`~/Library/Application Support/fr.locamail.app`). La surcharge
/// de test (`LOCAMAIL_TEST_DATA_DIR`) n'existe que sous `cfg(test)` / feature
/// `testkit` : aucune variable d'environnement n'est honorée en production
/// (revue vague 4, finding 1).
pub fn data_dir() -> io::Result<PathBuf> {
    crate::store::data_dir()
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "dossier de données introuvable"))
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Écrit le contenu (déjà expurgé) de `buffer` dans `dir` et renvoie le chemin
/// absolu du fichier créé.
pub fn export_buffer_to(dir: &Path, buffer: &LogBuffer) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("locamail-support-{}.log", unix_millis()));
    let mut file = fs::File::create(&path)?;
    writeln!(
        file,
        "# LocaMail {} — journal support (expurgé : aucun contenu de mail ni secret)",
        env!("CARGO_PKG_VERSION")
    )?;
    for line in buffer.snapshot() {
        writeln!(file, "{line}")?;
    }
    file.sync_all()?;
    drop(file);
    restrict_permissions(&path)?;
    let absolute = fs::canonicalize(&path)?;
    Ok(absolute)
}

/// Exporte les logs expurgés ; renvoie le chemin absolu du fichier produit.
pub async fn export_logs() -> AppResult<String> {
    init();
    tracing::info!("export des journaux support demandé");
    let dir = data_dir()
        .map_err(|_| export_error())?
        .join("logs")
        .join("exports");
    let path = tokio::task::spawn_blocking(move || export_buffer_to(&dir, global_buffer()))
        .await
        .map_err(|_| export_error())?
        .map_err(|e| {
            tracing::error!(kind = ?e.kind(), "échec de l'export des journaux");
            export_error()
        })?;
    Ok(path.to_string_lossy().into_owned())
}

fn export_error() -> AppError {
    AppError::Store("Impossible d'exporter les journaux. Vérifiez l'espace disque.".into())
}

// ---------------------------------------------------------------------------
// Télémétrie opt-in
// ---------------------------------------------------------------------------

/// Persistance du réglage télémétrie. Implémentation d'origine M0 :
/// [`PrefsFileStore`] (fichier non sensible). Branchée depuis LOT-06 F4 sur
/// le store chiffré ([`crate::store::telemetry_setting::SqlCipherTelemetrySettingStore`],
/// avec migration automatique de l'ancienne valeur `preferences.json`) ;
/// [`PrefsFileStore`] reste la cible et le filet de secours si la base
/// chiffrée est indisponible (voir [`telemetry`]).
pub trait TelemetrySettingStore: Send + Sync {
    /// `Ok(None)` = jamais réglé (installation neuve).
    fn load(&self) -> io::Result<Option<bool>>;
    fn save(&self, enabled: bool) -> io::Result<()>;
}

const TELEMETRY_KEY: &str = "telemetry_enabled";

/// Réglage stocké dans `preferences.json` (clé `telemetry_enabled`), les autres
/// clés éventuelles du fichier sont préservées.
#[derive(Debug, Clone)]
pub struct PrefsFileStore {
    path: PathBuf,
}

impl PrefsFileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    fn read_object(&self) -> io::Result<serde_json::Map<String, serde_json::Value>> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Default::default()),
            Err(e) => Err(e),
        }
    }
}

impl TelemetrySettingStore for PrefsFileStore {
    fn load(&self) -> io::Result<Option<bool>> {
        Ok(self
            .read_object()?
            .get(TELEMETRY_KEY)
            .and_then(serde_json::Value::as_bool))
    }

    fn save(&self, enabled: bool) -> io::Result<()> {
        let mut obj = self.read_object()?;
        obj.insert(TELEMETRY_KEY.into(), serde_json::Value::Bool(enabled));
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let json = serde_json::to_vec_pretty(&serde_json::Value::Object(obj))?;
        fs::write(&tmp, json)?;
        restrict_permissions(&tmp)?;
        fs::rename(&tmp, &self.path)
    }
}

/// Réglage télémétrie : désactivé par défaut. Seul effet depuis LOT-V2-24 :
/// consentement au comptage d'installation ([`crate::install_ping`]).
pub struct Telemetry {
    settings: Box<dyn TelemetrySettingStore>,
    enabled: AtomicBool,
}

impl Telemetry {
    /// Charge le réglage persistant ; absent ou illisible ⇒ désactivé.
    pub fn new(settings: Box<dyn TelemetrySettingStore>) -> Self {
        let enabled = matches!(settings.load(), Ok(Some(true)));
        Self {
            settings,
            enabled: AtomicBool::new(enabled),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// Persiste puis applique le réglage.
    pub fn set_enabled(&self, enabled: bool) -> io::Result<()> {
        self.settings.save(enabled)?;
        self.enabled.store(enabled, Ordering::SeqCst);
        Ok(())
    }
}

/// Instance globale : réglage dans la base chiffrée en production (migration
/// automatique depuis `preferences.json`, LOT-06 F4 — voir
/// [`crate::store::telemetry_setting::SqlCipherTelemetrySettingStore`] et
/// [`telemetry_setting_store`] ci-dessous).
pub fn telemetry() -> &'static Telemetry {
    static TELEMETRY: OnceLock<Telemetry> = OnceLock::new();
    TELEMETRY.get_or_init(|| {
        let dir = data_dir().unwrap_or_else(|_| std::env::temp_dir().join(APP_DIR_NAME));
        Telemetry::new(telemetry_setting_store(&dir))
    })
}

/// Implémentation réelle (production) de [`TelemetrySettingStore`) pour le
/// singleton [`telemetry`] : base chiffrée SQLCipher, avec `preferences.json`
/// comme filet de secours si elle ne peut pas être construite (ex. `HOME`
/// absent).
#[cfg(not(any(test, feature = "testkit")))]
fn telemetry_setting_store(dir: &Path) -> Box<dyn TelemetrySettingStore> {
    match crate::store::telemetry_setting::SqlCipherTelemetrySettingStore::open_default() {
        Ok(store) => Box::new(store),
        Err(_) => Box::new(PrefsFileStore::new(dir.join("preferences.json"))),
    }
}

/// En test/`testkit`, le singleton [`telemetry`] garde **toujours**
/// [`PrefsFileStore`] (jamais la base chiffrée ni le vrai Trousseau) : c'est
/// l'implémentation réelle de [`SqlCipherTelemetrySettingStore`] qui est
/// testée, directement et avec un Trousseau/une base injectés
/// (`store::telemetry_setting::tests`) — pas via ce singleton global, qui n'a
/// pas de point d'injection (aucune variante `_with`, à la différence de
/// `simulation::run_mini_simulation`/`run_mini_simulation_with`). Sans cette
/// bascule, un test qui exerce `logging::telemetry()` sans positionner
/// `LOCAMAIL_TEST_DATA_DIR` (ex. `tests/simulation.rs`, qui documente
/// explicitement « Aucun accès au vrai Trousseau… ») ouvrirait/créerait la
/// vraie base chiffrée de production et une vraie clé au Trousseau macOS.
#[cfg(any(test, feature = "testkit"))]
fn telemetry_setting_store(dir: &Path) -> Box<dyn TelemetrySettingStore> {
    Box::new(PrefsFileStore::new(dir.join("preferences.json")))
}

pub async fn get_telemetry_setting() -> AppResult<bool> {
    init();
    Ok(telemetry().is_enabled())
}

pub async fn set_telemetry_setting(enabled: bool) -> AppResult<()> {
    init();
    telemetry().set_enabled(enabled).map_err(|e| {
        tracing::error!(kind = ?e.kind(), "échec d'enregistrement du réglage télémétrie");
        AppError::Store("Impossible d'enregistrer le réglage de télémétrie.".into())
    })?;
    tracing::info!(enabled, "réglage télémétrie modifié");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing_subscriber::layer::SubscriberExt;

    fn capture(f: impl FnOnce()) -> Vec<String> {
        let buffer = Arc::new(LogBuffer::new(100));
        let subscriber =
            tracing_subscriber::registry().with(RedactingLayer::new(Arc::clone(&buffer)));
        tracing::subscriber::with_default(subscriber, f);
        buffer.snapshot()
    }

    #[test]
    fn redacted_ne_formate_jamais_la_valeur() {
        let r = Redacted("Objet confidentiel");
        assert_eq!(format!("{r:?}"), REDACTED);
        assert_eq!(format!("{r}"), REDACTED);
        assert_eq!(*r.expose(), "Objet confidentiel");
    }

    #[test]
    fn opaque_id_stable_et_sans_valeur_brute() {
        let a = opaque_id("18c2f0a1b2c3d4e5");
        assert_eq!(a, opaque_id("18c2f0a1b2c3d4e5"));
        assert_ne!(a, opaque_id("autre"));
        assert!(!a.to_string().contains("18c2f0a1b2c3d4e5"));
    }

    #[test]
    fn champs_sensibles_et_texte_libre_expurges() {
        let lines = capture(|| {
            tracing::warn!(
                subject = "Réunion budget secret",
                from = "a.b@example.com",
                note = "texte libre avec espaces",
                count = 3_u64,
                mail = %opaque_id("x"),
                "traitement token ya29.AAAABBBB pour direction@exemple.fr"
            );
        });
        let line = &lines[0];
        assert!(!line.contains("Réunion"));
        assert!(!line.contains("a.b@example.com"));
        assert!(!line.contains("texte libre"));
        assert!(!line.contains("ya29."));
        assert!(!line.contains("direction@exemple.fr"));
        assert!(line.contains("count=3"));
        assert!(line.contains("mail=m-"));
        assert!(line.contains("[EMAIL]") && line.contains("[TOKEN]"));
    }

    #[test]
    fn scrub_bearer_et_jwt() {
        let s = scrub("Authorization: Bearer abc eyJhbGciOi.x.y fin");
        assert!(!s.contains("abc") && !s.contains("eyJ"));
        assert!(s.ends_with("fin"));
    }

    #[test]
    fn scrub_emails_garde_chemins_et_masque_adresses() {
        let path = "/Users/x/Library/Application Support/fr.locamail.app/ollama/models";
        let s = scrub_emails(&format!("de alice@example.com OLLAMA_MODELS={path}"));
        assert!(!s.contains("alice@example.com"));
        assert!(s.contains(path));
    }

    #[test]
    fn noms_sensibles() {
        for n in [
            "subject",
            "Body",
            "sender_name",
            "to",
            "refresh_token",
            "summary",
        ] {
            assert!(is_sensitive_field(n), "{n}");
        }
        for n in ["count", "total", "mail", "duration_ms", "status"] {
            assert!(!is_sensitive_field(n), "{n}");
        }
    }

    /// LOT-V2-08 (REQ-029 étendu, AC-V2-039) : noms de champs des nouvelles
    /// entités V2 — profil de style, brouillons, aperçu éditable.
    #[test]
    fn noms_sensibles_v2_style_et_brouillons() {
        for n in [
            "tone",
            "draft_text",
            "preview_text",
            "signature",
            "greeting_examples",
            "closing_examples",
            "formality",
            "style_profile",
            "text", // DraftPreview.text (SENSITIVE_EXACT)
        ] {
            assert!(is_sensitive_field(n), "{n}");
        }
    }

    /// LOT-V2-08 (REQ-029 étendu, AC-V2-039) : corpus représentatif des
    /// nouvelles entités V2 — profil de style dérivé (ton, formules,
    /// signature), brouillon généré, aperçu éditable (`DraftPreview.text`),
    /// corps complet de mail lu à la demande (REQ-050, `mail_body`). Aucun
    /// de ces contenus ne doit jamais atteindre le tampon mémoire, **y
    /// compris sous un nom de champ neutre** (`note`/`value` ci-dessous,
    /// qui ne matchent aucun motif de nom sensible) : c'est le filet « texte
    /// libre » (espace ou longueur) qui protège alors, pas le nom du champ.
    #[test]
    fn corpus_v2_style_draft_apercu_et_corps_complet_jamais_en_clair_dans_le_tampon() {
        let style_tone = "formel";
        let style_greeting = "Bonjour Monsieur Dupont,";
        let style_signature = "Jean Martin\nResponsable commercial";
        let draft_text =
            "Bonjour,\n\nMerci pour votre message, je reviens vers vous rapidement.\n\nCordialement,\nJean";
        let preview_text = "Bonjour, je vous confirme la bonne réception de votre dossier.";
        let full_mail_body = "Paragraphe détaillé du mail complet lu à la demande. ".repeat(10);

        let lines = capture(|| {
            // Noms de champs réalistes des colonnes `style_profile` et
            // `draft_record`, et du champ `DraftPreview.text`.
            tracing::warn!(tone = style_tone, "profil de style agrégé");
            tracing::warn!(greeting_examples = style_greeting, "exemple de formule");
            tracing::warn!(signature = style_signature, "signature détectée");
            tracing::warn!(draft_text = draft_text, "brouillon généré");
            tracing::warn!(text = preview_text, "aperçu de brouillon édité");
            tracing::warn!(mail_body = %full_mail_body, "corps complet lu à la demande");
            // Même valeur, nom de champ volontairement neutre (aucun motif
            // sensible) : la rédaction par contenu (espace/longueur) doit
            // quand même s'appliquer — « même en champ neutre ».
            tracing::warn!(
                note = draft_text,
                "champ neutre portant du contenu de brouillon"
            );
            tracing::warn!(value = %full_mail_body, "champ neutre portant le corps complet");
        });

        let joined = lines.join("\n");
        for leaked in [
            style_tone,
            style_greeting,
            style_signature,
            draft_text,
            preview_text,
            full_mail_body.as_str(),
        ] {
            assert!(
                !joined.contains(leaked),
                "fuite détectée dans le tampon de logs : {leaked}"
            );
        }
        assert!(
            joined.contains(REDACTED),
            "au moins un champ doit être expurgé"
        );
    }

    /// LOT-V2-08 (REQ-029 étendu, AC-V2-039) : même corpus que ci-dessus,
    /// vérifié cette fois sur le fichier produit par [`export_logs`]/
    /// [`export_buffer_to`] — l'export recopie le tampon déjà expurgé, mais
    /// ce test le prouve explicitement plutôt que de le déduire.
    #[test]
    fn corpus_v2_absent_aussi_du_fichier_dexport_support() {
        let buffer = Arc::new(LogBuffer::new(100));
        let subscriber =
            tracing_subscriber::registry().with(RedactingLayer::new(Arc::clone(&buffer)));
        let draft_text =
            "Bonjour,\n\nVoici un brouillon de test très détaillé pour l'export.\n\nCordialement.";
        let style_signature = "Service client\nÉquipe support";
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(draft_text = draft_text, "brouillon généré");
            tracing::warn!(signature = style_signature, "signature de profil de style");
        });

        let dir = tempfile::TempDir::new().unwrap();
        let path = export_buffer_to(dir.path(), &buffer).unwrap();
        let exported = fs::read_to_string(&path).unwrap();

        assert!(!exported.contains(draft_text));
        assert!(!exported.contains(style_signature));
        assert!(exported.contains(REDACTED));
    }
}
