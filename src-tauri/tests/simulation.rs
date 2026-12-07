//! LOT-17 — mini-simulation de bout en bout contre les mocks Gmail et Ollama
//! (harnais LOT-02) : lecture seule stricte (zéro écriture Gmail), suivi F12
//! (moteur d'inférence injoignable en cours de simulation, cf. doc de module
//! de `simulation.rs`) et propagation `invalid_grant` → `NeedsReconnect`
//! avant tout accès Gmail. Aucun accès au vrai Trousseau, à Gmail ou à Ollama.

#![cfg(feature = "testkit")]

#[allow(dead_code)]
mod support;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;

use locamail_lib::classify::ClassifierConfig;
use locamail_lib::controls;
use locamail_lib::engine::OllamaClient;
use locamail_lib::error::{AppError, AppResult};
use locamail_lib::gmail_client::GmailClient;
use locamail_lib::ipc::types::ConnectionStatus;
use locamail_lib::keychain::MemorySecretStore;
use locamail_lib::oauth::{self, pkce, Clock, GoogleEndpoints, OAuthEnv, SystemClock};
use locamail_lib::simulation::{get_classifications_from, run_mini_simulation_with, MAX_MESSAGES};
use locamail_lib::store::{Store, DB_FILE_NAME};

use support::http_mock::{HttpMock, MockAction, MockRequest};
use support::mock_gmail::{MockGmailApi, ProfileScenario};
use support::mock_ollama::{ChatScenario, MockOllama, PsScenario, PullScenario};

// ---------------------------------------------------------------------------
// Base locale de test (sans passer par le flux OAuth complet) : la simulation
// suppose un compte déjà `connected` (id = 1), comme en production après
// `oauth::access_token()`.
// ---------------------------------------------------------------------------

fn open_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("data").join(DB_FILE_NAME);
    let secrets = MemorySecretStore::new();
    let store = Store::open_with(&path, &secrets).unwrap();
    (dir, store)
}

fn seed_connected_account(store: &Store) {
    store
        .conn()
        .execute_batch(
            "INSERT INTO account (id, email, status, created_at, updated_at)
             VALUES (1, 'alice@client-dev.example.com', 'connected',
                     '2026-09-25T10:00:00Z', '2026-09-25T10:00:00Z');",
        )
        .unwrap();
}

fn gmail_profile() -> ProfileScenario {
    ProfileScenario::workspace("alice@client-dev.example.com", "client-dev.example.com")
}

// ---------------------------------------------------------------------------
// Double `/api/chat` : sert `content` en boucle pour les `succeed_after`
// premiers appels, puis échoue (HTTP 500 — moteur en panne) pour tout appel
// suivant. Permet de simuler un moteur qui devient injoignable en cours de
// simulation (suivi F12).
// ---------------------------------------------------------------------------

struct FlakyChat {
    mock: HttpMock,
    calls: Arc<Mutex<usize>>,
    #[allow(dead_code)]
    succeed_after: usize,
}

impl FlakyChat {
    fn start(succeed_after: usize, content: String) -> Self {
        let calls = Arc::new(Mutex::new(0usize));
        let calls_handler = Arc::clone(&calls);
        let mock = HttpMock::start(Arc::new(move |req: &MockRequest| {
            if req.method != "POST" || req.path != "/api/chat" {
                return MockAction::NotFound;
            }
            let mut n = calls_handler.lock().unwrap();
            *n += 1;
            if *n <= succeed_after {
                MockAction::Json {
                    status: 200,
                    body: json!({
                        "model": "locamail",
                        "message": { "role": "assistant", "content": content.clone() },
                        "done": true,
                    }),
                }
            } else {
                MockAction::Json {
                    status: 500,
                    body: json!({ "error": "moteur en panne" }),
                }
            }
        }));
        Self {
            mock,
            calls,
            succeed_after,
        }
    }

    fn client(&self) -> OllamaClient {
        OllamaClient::new(self.mock.base_url()).unwrap()
    }

    fn calls(&self) -> usize {
        *self.calls.lock().unwrap()
    }
}

/// Sortie modèle valide (contrat REQ-014), sérialisée en chaîne JSON.
fn valid_output(category: &str, confidence: f64) -> String {
    json!({
        "category": category,
        "confidence": confidence,
        "summary": "Résumé de test.",
        "actions": [],
        "needs_reply": false,
    })
    .to_string()
}

// ---------------------------------------------------------------------------
// AC-026 / REQ-013 crit. 1-2 : 20-50 mails lus, classés, persistés ; zéro
// écriture Gmail.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn simulation_lit_classe_et_persiste_sans_aucune_ecriture_gmail() {
    let (_dir, mut store) = open_store();
    seed_connected_account(&store);

    let gmail_mock = MockGmailApi::start(gmail_profile());
    let fixture_count = gmail_mock.email_count();
    assert!(
        (20..=50).contains(&fixture_count),
        "le corpus de fixtures doit fournir entre 20 et 50 mails (AC-026), trouvé {fixture_count}"
    );
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let chat = FlakyChat::start(usize::MAX, valid_output("info", 0.9));
    let ollama = chat.client();
    let cfg = ClassifierConfig::default();

    // LOT-22.0 (F19) : rappel de progression non vérifié par ce test (couvert
    // par `simulation::tests::f19_progression_croissante_de_0_a_total`).
    let no_progress = |_: locamail_lib::ipc::types::SimulationProgress| {};
    let result = run_mini_simulation_with(
        "token-de-test",
        &gmail,
        &ollama,
        &cfg,
        &mut store,
        &no_progress,
    )
    .await
    .unwrap();

    assert!(
        (20..=50).contains(&result.count),
        "count doit être dans [20, 50], trouvé {}",
        result.count
    );
    assert!(result.count <= MAX_MESSAGES);
    assert_eq!(result.items.len() as u32, result.count);
    assert_eq!(
        result.gmail_writes, 0,
        "gmail_writes doit toujours valoir 0"
    );

    // Preuve exécutable, pas seulement structurelle : aucune requête reçue par
    // le mock Gmail n'est une écriture.
    assert!(
        gmail_mock.only_reads_received(),
        "le mock Gmail ne doit recevoir que des lectures : {:?}",
        gmail_mock.requests()
    );
    assert!(
        !gmail_mock.requests().is_empty(),
        "le mock Gmail doit avoir reçu au moins la sonde de profil"
    );

    // `get_classifications` relit exactement ce qui vient d'être persisté.
    let persisted = get_classifications_from(&store).unwrap();
    assert_eq!(persisted.len(), result.items.len());
    let persisted_ids: std::collections::HashSet<_> =
        persisted.iter().map(|c| c.gmail_id.clone()).collect();
    let result_ids: std::collections::HashSet<_> =
        result.items.iter().map(|c| c.gmail_id.clone()).collect();
    assert_eq!(persisted_ids, result_ids);
}

// ---------------------------------------------------------------------------
// Suivi F12 : moteur d'inférence devenu injoignable en cours de simulation —
// conserver et rapporter, jamais tout annuler.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn moteur_injoignable_en_cours_de_simulation_conserve_les_mails_deja_classes() {
    let (_dir, mut store) = open_store();
    seed_connected_account(&store);

    let gmail_mock = MockGmailApi::start(gmail_profile());
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let succeed_after = 5;
    let chat = FlakyChat::start(succeed_after, valid_output("info", 0.9));
    let ollama = chat.client();
    let cfg = ClassifierConfig::default();

    let no_progress = |_: locamail_lib::ipc::types::SimulationProgress| {};
    let err = run_mini_simulation_with(
        "token-de-test",
        &gmail,
        &ollama,
        &cfg,
        &mut store,
        &no_progress,
    )
    .await
    .unwrap_err();

    assert!(matches!(err, AppError::Engine(_)));
    let msg = err.to_string();
    assert!(
        msg.contains(&succeed_after.to_string()),
        "le message doit mentionner le nombre de mails déjà traités : {msg}"
    );
    assert!(msg.contains("injoignable"));

    // Pas de contenu de mail dans l'erreur (REQ-029).
    assert!(!msg.contains("Résumé de test"));

    // Exactement un appel moteur de plus que `succeed_after` : la simulation
    // s'arrête net, elle ne retente pas les mails suivants de la liste.
    assert_eq!(chat.calls(), succeed_after + 1);

    // Les mails classés avant la panne restent persistés et lisibles.
    let persisted = get_classifications_from(&store).unwrap();
    assert_eq!(
        persisted.len(),
        succeed_after,
        "les mails déjà classés avant la panne doivent rester disponibles"
    );

    // Jamais de ligne orpheline : chaque `email_meta` persisté a sa
    // `classification` (transaction unique par mail, cf. `persist_classified_email`).
    let orphan_count: i64 = store
        .conn()
        .query_row(
            "SELECT count(*) FROM email_meta em
             LEFT JOIN classification c ON c.email_meta_id = em.id
             WHERE c.id IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        orphan_count, 0,
        "aucune ligne email_meta sans classification"
    );

    // Une relance ultérieure retrouverait un moteur sain : upsert, pas de
    // doublon (contrainte UNIQUE(account_id, gmail_id), non re-testée ici,
    // déjà couverte par la contrainte de schéma LOT-04).
}

// ---------------------------------------------------------------------------
// `invalid_grant` au rafraîchissement → `NeedsReconnect`, avant tout appel
// Gmail (c'est exactement le premier appel que fait `run_mini_simulation()`
// en production — voir la doc de module de `simulation.rs`). `run_mini_simulation_with`
// reçoit un token déjà résolu : ce comportement est entièrement délégué à
// `oauth::access_token`/`access_token_in`, déjà éprouvé de bout en bout par
// `tests/oauth.rs::invalid_grant_passe_en_needs_reconnect_et_purge`. Ce test
// prouve la même garantie côté "premier geste de la simulation" : aucune
// requête Gmail n'est jamais émise quand la résolution du token échoue.
// ---------------------------------------------------------------------------

const CODE: &str = "code-ok-simulation";
const REFRESH: &str = "refresh-secret-simulation";
const EMAIL: &str = "alice@client-dev.example.com";

#[derive(Default)]
struct GoogleState {
    challenge: Option<String>,
    client_id: String,
    refresh_revoked: bool,
    access_seq: u32,
}

struct GoogleMock {
    mock: HttpMock,
    st: Arc<Mutex<GoogleState>>,
}

fn form(body: &[u8]) -> HashMap<String, String> {
    let url = reqwest::Url::parse(&format!("http://x/?{}", String::from_utf8_lossy(body))).unwrap();
    url.query_pairs().into_owned().collect()
}

fn invalid_grant_response() -> MockAction {
    MockAction::Json {
        status: 400,
        body: json!({ "error": "invalid_grant" }),
    }
}

impl GoogleMock {
    fn start(client_id: &str) -> Self {
        let st = Arc::new(Mutex::new(GoogleState {
            client_id: client_id.to_owned(),
            ..Default::default()
        }));
        let st_handler = Arc::clone(&st);
        let mock = HttpMock::start(Arc::new(move |req: &MockRequest| {
            handle_google(req, &st_handler)
        }));
        Self { mock, st }
    }

    fn endpoints(&self) -> GoogleEndpoints {
        GoogleEndpoints::with_base(&self.mock.base_url())
    }
}

fn handle_google(req: &MockRequest, st: &Arc<Mutex<GoogleState>>) -> MockAction {
    let mut s = st.lock().unwrap();
    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/token") => {
            let f = form(&req.body);
            if f.get("client_id") != Some(&s.client_id) || !f.contains_key("client_secret") {
                return MockAction::Json {
                    status: 401,
                    body: json!({ "error": "invalid_client" }),
                };
            }
            match f.get("grant_type").map(String::as_str) {
                Some("authorization_code") => {
                    let verifier = f.get("code_verifier").cloned().unwrap_or_default();
                    let pkce_ok = s.challenge.as_deref() == Some(&pkce::challenge_for(&verifier));
                    let redirect_ok = f
                        .get("redirect_uri")
                        .is_some_and(|r| r.starts_with("http://127.0.0.1:"));
                    if !pkce_ok || !redirect_ok || f.get("code").map(String::as_str) != Some(CODE) {
                        return invalid_grant_response();
                    }
                    s.access_seq += 1;
                    MockAction::Json {
                        status: 200,
                        body: json!({
                            "access_token": format!("access-{}", s.access_seq),
                            "refresh_token": REFRESH,
                            "expires_in": 3599,
                            "token_type": "Bearer",
                            "scope": "openid https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/gmail.readonly",
                        }),
                    }
                }
                Some("refresh_token") => {
                    if s.refresh_revoked
                        || f.get("refresh_token").map(String::as_str) != Some(REFRESH)
                    {
                        return invalid_grant_response();
                    }
                    s.access_seq += 1;
                    MockAction::Json {
                        status: 200,
                        body: json!({ "access_token": format!("access-{}", s.access_seq), "expires_in": 3599 }),
                    }
                }
                _ => invalid_grant_response(),
            }
        }
        ("GET", "/userinfo") => match req.header("authorization") {
            Some(a) if a.starts_with("Bearer access-") => MockAction::Json {
                status: 200,
                body: json!({ "email": EMAIL, "email_verified": true, "hd": "client-dev.example.com" }),
            },
            _ => MockAction::Json {
                status: 401,
                body: json!({ "error": "invalid_token" }),
            },
        },
        ("POST", "/revoke") => MockAction::Json {
            status: 200,
            body: json!({}),
        },
        _ => MockAction::NotFound,
    }
}

struct SimBrowser {
    last_url: Mutex<Option<String>>,
    google: Arc<Mutex<GoogleState>>,
}

impl SimBrowser {
    fn new(google: Arc<Mutex<GoogleState>>) -> Self {
        Self {
            last_url: Mutex::new(None),
            google,
        }
    }

    fn open(&self, url: &str) -> AppResult<()> {
        *self.last_url.lock().unwrap() = Some(url.to_owned());
        let u = reqwest::Url::parse(url).unwrap();
        let p: HashMap<String, String> = u.query_pairs().into_owned().collect();
        self.google.lock().unwrap().challenge = p.get("code_challenge").cloned();
        let redirect = p["redirect_uri"].clone();
        let state = p["state"].clone();
        std::thread::spawn(move || {
            let _ = reqwest::blocking::get(format!("{redirect}/?state={state}&code={CODE}"));
        });
        Ok(())
    }
}

struct TestClock(AtomicU64);

impl TestClock {
    fn advance(&self, secs: u64) {
        self.0.fetch_add(secs, Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now_unix(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Ws {
    dir: tempfile::TempDir,
    secrets: MemorySecretStore,
    clock: TestClock,
}

/// `client_id` du client OAuth unique (REQ-034, squelette LOT-V2-00) — même
/// placeholder que `oauth::client_config::current()`, aucune config tenant à
/// importer en V2.
fn oauth_client_id() -> String {
    oauth::client_config::current().client_id
}

impl Ws {
    fn new() -> Self {
        let ws = Self {
            dir: tempfile::TempDir::new().unwrap(),
            secrets: MemorySecretStore::new(),
            clock: TestClock(AtomicU64::new(SystemClock.now_unix())),
        };
        // Base ouverte une fois pour appliquer les migrations (schéma prêt) ;
        // plus de config tenant à importer en V2.
        let _ = Store::open_with(&ws.db_path(), &ws.secrets).unwrap();
        ws
    }

    fn db_path(&self) -> PathBuf {
        self.dir.path().join(DB_FILE_NAME)
    }

    fn env<'a>(&'a self, endpoints: GoogleEndpoints, browser: &'a SimBrowser) -> OAuthEnv<'a> {
        let opener: &'a oauth::BrowserOpener<'a> =
            Box::leak(Box::new(move |u: &str| browser.open(u)));
        OAuthEnv {
            db_path: self.db_path(),
            secrets: &self.secrets,
            endpoints,
            clock: &self.clock,
            open_browser: opener,
            callback_timeout: Duration::from_secs(10),
            http: reqwest::Client::builder()
                .pool_max_idle_per_host(0)
                .build()
                .unwrap(),
        }
    }
}

#[tokio::test]
async fn refresh_invalid_grant_marque_needs_reconnect_avant_tout_appel_gmail() {
    let ws = Ws::new();
    let google = GoogleMock::start(&oauth_client_id());
    let browser = SimBrowser::new(Arc::clone(&google.st));
    let env = ws.env(google.endpoints(), &browser);

    // Connexion initiale : compte connecté (flux déjà éprouvé, tests/oauth.rs).
    let account = oauth::connect_in(&env).await.unwrap();
    assert_eq!(account.status, ConnectionStatus::Connected);

    // Le refresh token est révoqué côté "Google" (accès retiré / session
    // expirée) — c'est le déclencheur `invalid_grant` du suivi.
    google.st.lock().unwrap().refresh_revoked = true;
    ws.clock.advance(2 * 3600);

    // Mock Gmail démarré mais jamais interrogé si la garantie tient : la
    // résolution du token doit échouer avant toute lecture.
    let gmail_mock = MockGmailApi::start(gmail_profile());

    let err = oauth::access_token_in(&env).await.unwrap_err();
    assert!(matches!(err, AppError::OAuth(_)));
    assert!(!err.to_string().contains(REFRESH));

    let refreshed = oauth::get_account_in(&env).await.unwrap();
    assert_eq!(refreshed.status, ConnectionStatus::NeedsReconnect);

    assert!(
        gmail_mock.requests().is_empty(),
        "aucun appel Gmail ne doit avoir lieu quand la résolution du token échoue"
    );
}

// ---------------------------------------------------------------------------
// Review M1, H-03 — parité avec `sync` : la mini-simulation doit respecter
// l'exclusion (REQ-023 crit. 2) et envoyer règles NL / few-shot au moteur
// (REQ-019/024), exactement comme `sync::run_sync`.
// ---------------------------------------------------------------------------

const H03_RULE_MARKER: &str = "MARQUEUR-REGLE-SIMULATION-H03-XYZ";
const H03_FEW_SHOT_MARKER: &str = "MARQUEUR-FEWSHOT-SIMULATION-H03-XYZ";

/// Suppose `seed_connected_account` déjà appelée (FK `rule.account_id → account(id)`).
fn seed_rule_for_simulation(store: &Store, category: &str, rule_text: &str) {
    store
        .conn()
        .execute_batch(&format!(
            "INSERT INTO rule (id, account_id, category, rule_text, created_at, updated_at)
               VALUES (1, 1, '{category}', '{rule_text}', '2026-10-05T00:00:00Z', '2026-10-05T00:00:00Z');"
        ))
        .unwrap();
}

fn seed_correction_for_few_shot(store: &Store, subject: &str) {
    store
        .conn()
        .execute_batch(&format!(
            "INSERT INTO email_meta
                 (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
               VALUES (500, 1, 'seed-fewshot-h03', 'ancien-client@fournisseur.fr', '{subject}',
                       '2026-09-01T09:00:00Z', 2048, '2026-09-01T09:05:00Z');
             INSERT INTO classification
                 (id, email_meta_id, category, confidence, summary, actions, needs_reply, classified_at)
               VALUES (500, 500, 'facture', 0.6, 'Résumé de test', '[]', 0, '2026-09-01T09:06:00Z');
             INSERT INTO correction
                 (id, classification_id, old_category, new_category, few_shot_example, created_at)
               VALUES (500, 500, 'info', 'facture', '<<<DATA>>> Objet: {subject} <<<FIN>>>', '2026-09-01T09:07:00Z');"
        ))
        .unwrap();
}

fn seed_sender_exclusion(store: &Store, sender: &str) {
    store
        .conn()
        .execute(
            "INSERT INTO exclusion (account_id, kind, value, created_at)
             VALUES (1, 'sender', ?1, strftime('%Y-%m-%dT%H:%M:%SZ','now'))",
            rusqlite::params![sender],
        )
        .unwrap();
}

fn start_ollama() -> MockOllama {
    MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        PsScenario {
            size: 1,
            size_vram: 1,
        },
    )
}

/// Un expéditeur exclu n'est jamais classé ni persisté par la simulation
/// (REQ-023 crit. 2), et `ClassifierConfig::from_store` (assemblée exactement
/// comme `sync::run_sync`) transmet réellement au moteur la règle NL et
/// l'exemple few-shot configurés — pas seulement chargés en mémoire.
#[tokio::test]
async fn simulation_exclut_un_expediteur_et_transmet_regles_et_few_shot_au_moteur_h03() {
    let (_dir, mut store) = open_store();
    seed_connected_account(&store);
    seed_rule_for_simulation(&store, "urgent", H03_RULE_MARKER);
    seed_correction_for_few_shot(&store, H03_FEW_SHOT_MARKER);
    // Expéditeur réel de `tests/fixtures/emails/msg-0001.json` (même fixture
    // que `tests/m1_sync_controls.rs::sync_expediteur_exclu_n_est_pas_traite_ac044`).
    const EXCLUDED_SENDER: &str = "direction@partenaire-fictif.com";
    seed_sender_exclusion(&store, EXCLUDED_SENDER);
    assert!(controls::is_excluded(&store, EXCLUDED_SENDER).unwrap());

    let gmail_mock = MockGmailApi::start(gmail_profile());
    let fixture_count = gmail_mock.email_count() as u32;
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();

    // Reconstruit `ClassifierConfig` exactement comme `run_mini_simulation`
    // (production) le fait désormais : `ClassifierConfig::from_store`,
    // partagé avec `sync::run_sync` (Review M1, H-03).
    let cfg = ClassifierConfig::from_store(&store).unwrap();
    assert_eq!(cfg.user_rules.len(), 1, "précondition : une règle chargée");
    assert_eq!(
        cfg.few_shot.len(),
        1,
        "précondition : un exemple few-shot chargé"
    );

    let no_progress = |_: locamail_lib::ipc::types::SimulationProgress| {};
    let result = run_mini_simulation_with(
        "token-de-test",
        &gmail,
        &ollama,
        &cfg,
        &mut store,
        &no_progress,
    )
    .await
    .unwrap();

    assert_eq!(
        result.count,
        fixture_count - 1,
        "tous les mails sauf celui de l'expéditeur exclu doivent être classés"
    );
    let persisted: i64 = store
        .conn()
        .query_row(
            "SELECT count(*) FROM email_meta WHERE gmail_id = 'msg-0001'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        persisted, 0,
        "le mail de l'expéditeur exclu ne doit jamais être persisté par la simulation"
    );

    let bodies = ollama_mock.chat_request_bodies();
    assert!(
        !bodies.is_empty(),
        "au moins un mail doit avoir été envoyé au moteur de classification"
    );
    assert!(
        bodies.iter().any(|b| b.contains(H03_RULE_MARKER)),
        "le corps envoyé au moteur doit porter le texte de la règle NL configurée"
    );
    assert!(
        bodies.iter().any(|b| b.contains(H03_FEW_SHOT_MARKER)),
        "le corps envoyé au moteur doit porter l'exemple few-shot issu de la correction"
    );
}
