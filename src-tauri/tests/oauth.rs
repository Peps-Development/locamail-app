//! LOT-12 — OAuth Desktop PKCE loopback, de bout en bout contre un double
//! Google loopback (harnais LOT-02 `HttpMock` + `MockOAuthServer`) :
//! flux PKCE S256 complet, `state` vérifié, tokens au Trousseau (mémoire) et
//! jamais sur disque, session durable ≥ 8 jours, `invalid_grant` →
//! `needs_reconnect`, déconnexion = révocation puis purge. Depuis LOT-V2-00
//! (REQ-034/REQ-009 retiré) : client OAuth unique (plus de config tenant),
//! tout compte Google valide est accepté (personnel ou Workspace, avec ou
//! sans claim `hd`) — plus de garde de domaine.
//! Aucun accès au vrai Trousseau ni à Google.

#![cfg(feature = "testkit")]

#[allow(dead_code)]
mod support;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;

use locamail_lib::error::{AppError, AppResult};
use locamail_lib::ipc::types::ConnectionStatus;
use locamail_lib::keychain::{MemorySecretStore, SecretStore};
use locamail_lib::oauth::{
    self, pkce, Clock, GoogleEndpoints, OAuthEnv, SystemClock, FORBIDDEN_SCOPES, TOKENS_ITEM,
};
use locamail_lib::store::{Store, DB_FILE_NAME};

use support::http_mock::{HttpMock, MockAction, MockRequest};
use support::mock_gmail::{MockOAuthServer, ProfileScenario, TokenScenario};

const CODE: &str = "code-ok-4f1e";
const REFRESH: &str = "refresh-secret-7c2d9a";
const EMAIL: &str = "alice@client-dev.example.com";
const EIGHT_DAYS: u64 = 8 * 24 * 3600;

// ---------------------------------------------------------------------------
// Double Google : vérifie réellement PKCE, code, client_id, redirect_uri
// ---------------------------------------------------------------------------

#[derive(Default)]
struct GoogleState {
    challenge: Option<String>,
    client_id: String,
    /// Profil `userinfo` renvoyé (email + claim `hd`) — `None` = profil par
    /// défaut historique de ce double (`EMAIL` / domaine `client-dev.example.com`).
    profile: Option<ProfileScenario>,
    refresh_revoked: bool,
    /// Réponse `authorization_code` sans champ `scope` (SEC-003).
    omit_scope: bool,
    access_seq: u32,
    grants: Vec<String>,
    revoked: Vec<String>,
}

struct GoogleMock {
    mock: HttpMock,
    st: Arc<Mutex<GoogleState>>,
}

fn form(body: &[u8]) -> HashMap<String, String> {
    let url = reqwest::Url::parse(&format!("http://x/?{}", String::from_utf8_lossy(body))).unwrap();
    url.query_pairs().into_owned().collect()
}

fn invalid_grant() -> MockAction {
    MockAction::Json {
        status: 400,
        body: json!({ "error": "invalid_grant" }),
    }
}

impl GoogleMock {
    fn start(client_id: &str) -> Self {
        Self::start_with_profile(client_id, None)
    }

    /// Comme [`Self::start`], mais avec un profil `userinfo` explicite
    /// (REQ-034 : simuler un compte `@gmail.com` sans `hd`, ou un autre
    /// domaine Workspace — les deux doivent être acceptés). `None` conserve
    /// le profil historique de ce double (`EMAIL` / `hd = client-dev.example.com`).
    fn start_with_profile(client_id: &str, profile: Option<ProfileScenario>) -> Self {
        let st = Arc::new(Mutex::new(GoogleState {
            client_id: client_id.to_owned(),
            profile,
            ..Default::default()
        }));
        let st_h = Arc::clone(&st);
        let mock = HttpMock::start(Arc::new(move |req: &MockRequest| handle(req, &st_h)));
        Self { mock, st }
    }

    fn endpoints(&self) -> GoogleEndpoints {
        GoogleEndpoints::with_base(&self.mock.base_url())
    }
}

fn handle(req: &MockRequest, st: &Arc<Mutex<GoogleState>>) -> MockAction {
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
            let grant = f.get("grant_type").cloned().unwrap_or_default();
            s.grants.push(grant.clone());
            match grant.as_str() {
                "authorization_code" => {
                    let verifier = f.get("code_verifier").cloned().unwrap_or_default();
                    let pkce_ok = s.challenge.as_deref() == Some(&pkce::challenge_for(&verifier));
                    let redirect_ok = f
                        .get("redirect_uri")
                        .is_some_and(|r| r.starts_with("http://127.0.0.1:"));
                    if !pkce_ok || !redirect_ok || f.get("code").map(String::as_str) != Some(CODE) {
                        return invalid_grant();
                    }
                    s.access_seq += 1;
                    let mut body = json!({
                        "access_token": format!("access-{}", s.access_seq),
                        "refresh_token": REFRESH,
                        "expires_in": 3599,
                        "token_type": "Bearer",
                        "scope": "openid https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.compose",
                    });
                    if s.omit_scope {
                        body.as_object_mut().unwrap().remove("scope");
                    }
                    MockAction::Json { status: 200, body }
                }
                "refresh_token" => {
                    if s.refresh_revoked
                        || f.get("refresh_token").map(String::as_str) != Some(REFRESH)
                    {
                        return invalid_grant();
                    }
                    s.access_seq += 1;
                    MockAction::Json {
                        status: 200,
                        body: json!({ "access_token": format!("access-{}", s.access_seq), "expires_in": 3599 }),
                    }
                }
                _ => invalid_grant(),
            }
        }
        ("GET", "/userinfo") => match req.header("authorization") {
            Some(a) if a.starts_with("Bearer access-") => {
                let profile = s
                    .profile
                    .clone()
                    .unwrap_or_else(|| ProfileScenario::workspace(EMAIL, "client-dev.example.com"));
                let mut body = json!({ "email": profile.email, "email_verified": true });
                if let Some(domain) = &profile.domain_claim {
                    body["hd"] = json!(domain);
                }
                MockAction::Json { status: 200, body }
            }
            _ => MockAction::Json {
                status: 401,
                body: json!({ "error": "invalid_token" }),
            },
        },
        ("POST", "/revoke") => {
            let token = form(&req.body).get("token").cloned().unwrap_or_default();
            s.revoked.push(token);
            MockAction::Json {
                status: 200,
                body: json!({}),
            }
        }
        _ => MockAction::NotFound,
    }
}

// ---------------------------------------------------------------------------
// Utilisateur simulé dans le navigateur, horloge, espace de test
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Browser {
    /// Consent : redirige vers le loopback avec le bon `state`.
    Consent,
    /// Attaque CSRF : `state` falsifié.
    ForgedState,
    /// L'utilisateur ne revient jamais.
    Silent,
}

struct SimBrowser {
    mode: Browser,
    calls: AtomicUsize,
    last_url: Mutex<Option<String>>,
    google: Option<Arc<Mutex<GoogleState>>>,
}

impl SimBrowser {
    fn new(mode: Browser, google: Option<Arc<Mutex<GoogleState>>>) -> Self {
        Self {
            mode,
            calls: AtomicUsize::new(0),
            last_url: Mutex::new(None),
            google,
        }
    }

    fn open(&self, url: &str) -> AppResult<()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.last_url.lock().unwrap() = Some(url.to_owned());
        let u = reqwest::Url::parse(url).unwrap();
        let p: HashMap<String, String> = u.query_pairs().into_owned().collect();
        if let Some(g) = &self.google {
            g.lock().unwrap().challenge = p.get("code_challenge").cloned();
        }
        let redirect = p["redirect_uri"].clone();
        let state = match self.mode {
            Browser::Consent => p["state"].clone(),
            Browser::ForgedState => "etat-forge-par-un-attaquant".to_owned(),
            Browser::Silent => return Ok(()),
        };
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
/// placeholder que `oauth::client_config::current()`. Plus de config tenant
/// à importer en V2 : un seul client sert tous les comptes.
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
        // Ouverture une fois pour appliquer les migrations (schéma prêt).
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

    fn stored_tokens(&self) -> Option<serde_json::Value> {
        self.secrets
            .get(TOKENS_ITEM)
            .unwrap()
            .map(|raw| serde_json::from_slice(&raw).unwrap())
    }

    fn account_status(&self) -> Option<String> {
        let store = Store::open_with(&self.db_path(), &self.secrets).unwrap();
        store
            .conn()
            .query_row("SELECT status FROM account WHERE id = 1", [], |r| r.get(0))
            .ok()
    }

    /// Aucun des secrets donnés n'apparaît dans un fichier du répertoire de données.
    fn assert_absent_from_disk(&self, secrets: &[&str]) {
        let mut stack = vec![self.dir.path().to_path_buf()];
        let mut files = 0;
        while let Some(p) = stack.pop() {
            for entry in std::fs::read_dir(&p).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                files += 1;
                let bytes = std::fs::read(&path).unwrap();
                for s in secrets {
                    assert!(
                        !bytes.windows(s.len()).any(|w| w == s.as_bytes()),
                        "secret en clair dans {}",
                        path.display()
                    );
                }
            }
        }
        assert!(files > 0, "la base doit exister");
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn flux_pkce_complet_tokens_au_trousseau_jamais_sur_disque() {
    let ws = Ws::new();
    let google = GoogleMock::start(&oauth_client_id());
    let browser = SimBrowser::new(Browser::Consent, Some(Arc::clone(&google.st)));
    let env = ws.env(google.endpoints(), &browser);

    let account = oauth::connect_in(&env).await.unwrap();
    assert_eq!(account.status, ConnectionStatus::Connected);
    assert_eq!(account.email.as_deref(), Some(EMAIL));

    // URL d'autorisation : loopback, PKCE S256, offline, scopes V2 (REQ-034).
    let url = browser.last_url.lock().unwrap().clone().unwrap();
    let u = reqwest::Url::parse(&url).unwrap();
    let p: HashMap<String, String> = u.query_pairs().into_owned().collect();
    assert_eq!(p["code_challenge_method"], "S256");
    assert_eq!(p["access_type"], "offline");
    assert_eq!(p["client_id"], oauth_client_id());
    assert!(p["redirect_uri"].starts_with("http://127.0.0.1:"));
    assert_eq!(
        p["scope"],
        "openid email https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.compose"
    );
    for forbidden in FORBIDDEN_SCOPES {
        assert!(!p["scope"].contains(forbidden));
    }
    assert!(!url.contains("gmail.send") && !url.contains("mail.google.com"));
    assert!(!url.contains("code_verifier"));
    // REQ-009 retiré : aucune garde de domaine, jamais de paramètre `hd`.
    assert!(!p.contains_key("hd"));

    // Listener fermé après l'unique callback.
    let port: u16 = p["redirect_uri"]
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());

    // Tokens au Trousseau, jamais sur disque (REQ-008 crit. 2).
    let tokens = ws.stored_tokens().expect("tokens au Trousseau");
    assert_eq!(tokens["refresh_token"], REFRESH);
    assert_eq!(tokens["access_token"], "access-1");
    assert_eq!(ws.account_status().as_deref(), Some("connected"));
    ws.assert_absent_from_disk(&[REFRESH, "access-1", CODE]);
    assert_eq!(browser.calls.load(Ordering::SeqCst), 1);
}

// ---------------------------------------------------------------------------
// LOT-V2-00 — Retrait de la garde de domaine (REQ-009 retiré, REQ-034) :
// tout compte Google valide est accepté, personnel ou Workspace, avec ou
// sans claim `hd`. Remplace les anciens tests LOT-13 (contrôle de domaine).
// ---------------------------------------------------------------------------

#[tokio::test]
async fn compte_gmail_personnel_accepte_connecte() {
    let ws = Ws::new();
    let google = GoogleMock::start_with_profile(
        &oauth_client_id(),
        Some(ProfileScenario::gmail_personal("alice@gmail.com")),
    );
    let browser = SimBrowser::new(Browser::Consent, Some(Arc::clone(&google.st)));
    let env = ws.env(google.endpoints(), &browser);

    let account = oauth::connect_in(&env).await.unwrap();
    assert_eq!(account.status, ConnectionStatus::Connected);
    assert_eq!(account.email.as_deref(), Some("alice@gmail.com"));
    assert!(
        ws.stored_tokens().is_some(),
        "tokens conservés au Trousseau"
    );
    assert_eq!(ws.account_status().as_deref(), Some("connected"));
    assert!(
        google.st.lock().unwrap().revoked.is_empty(),
        "aucune révocation : compte accepté"
    );
}

#[tokio::test]
async fn compte_workspace_d_un_domaine_quelconque_accepte_connecte() {
    let ws = Ws::new();
    let google = GoogleMock::start_with_profile(
        &oauth_client_id(),
        Some(ProfileScenario::workspace(
            "bob@autre-entreprise.example.com",
            "autre-entreprise.example.com",
        )),
    );
    let browser = SimBrowser::new(Browser::Consent, Some(Arc::clone(&google.st)));
    let env = ws.env(google.endpoints(), &browser);

    let account = oauth::connect_in(&env).await.unwrap();
    assert_eq!(account.status, ConnectionStatus::Connected);
    assert_eq!(
        account.email.as_deref(),
        Some("bob@autre-entreprise.example.com")
    );
    assert!(ws.stored_tokens().is_some());
    assert_eq!(ws.account_status().as_deref(), Some("connected"));
    assert!(google.st.lock().unwrap().revoked.is_empty());
}

#[tokio::test]
async fn session_durable_huit_jours_sans_reauthentification() {
    let ws = Ws::new();
    let google = GoogleMock::start(&oauth_client_id());
    let browser = SimBrowser::new(Browser::Consent, Some(Arc::clone(&google.st)));
    let env = ws.env(google.endpoints(), &browser);
    oauth::connect_in(&env).await.unwrap();

    ws.clock.advance(EIGHT_DAYS);
    let account = oauth::get_account_in(&env).await.unwrap();
    assert_eq!(account.status, ConnectionStatus::Connected);
    assert_eq!(account.email.as_deref(), Some(EMAIL));
    assert_eq!(
        browser.calls.load(Ordering::SeqCst),
        1,
        "aucune ré-authentification"
    );
    assert_eq!(
        google.st.lock().unwrap().grants,
        ["authorization_code", "refresh_token"]
    );

    // Access token rafraîchi et réutilisé tant qu'il est valide.
    let t = oauth::access_token_in(&env).await.unwrap();
    assert_eq!(t.as_str(), "access-2");
    let tokens = ws.stored_tokens().unwrap();
    assert_eq!(tokens["refresh_token"], REFRESH, "refresh token conservé");
    assert_eq!(google.st.lock().unwrap().grants.len(), 2);
    ws.assert_absent_from_disk(&[REFRESH, "access-1", "access-2"]);
}

#[tokio::test]
async fn invalid_grant_passe_en_needs_reconnect_et_purge() {
    let ws = Ws::new();
    let google = GoogleMock::start(&oauth_client_id());
    let browser = SimBrowser::new(Browser::Consent, Some(Arc::clone(&google.st)));
    let env = ws.env(google.endpoints(), &browser);
    oauth::connect_in(&env).await.unwrap();

    google.st.lock().unwrap().refresh_revoked = true;
    ws.clock.advance(2 * 3600);
    let account = oauth::get_account_in(&env).await.unwrap();
    assert_eq!(account.status, ConnectionStatus::NeedsReconnect);
    assert!(ws.stored_tokens().is_none(), "tokens morts purgés");
    assert_eq!(ws.account_status().as_deref(), Some("needs_reconnect"));

    let err = oauth::access_token_in(&env).await.unwrap_err();
    assert!(matches!(err, AppError::OAuth(_)));
    assert!(err.to_string().contains("invalid_grant"));
    assert!(!err.to_string().contains(REFRESH));
    // Statut stable sans nouvel appel réseau.
    let again = oauth::get_account_in(&env).await.unwrap();
    assert_eq!(again.status, ConnectionStatus::NeedsReconnect);

    // Reconnexion en un clic : retour à `connected`.
    google.st.lock().unwrap().refresh_revoked = false;
    let back = oauth::connect_in(&env).await.unwrap();
    assert_eq!(back.status, ConnectionStatus::Connected);
}

#[tokio::test]
async fn state_falsifie_refuse_sans_rien_persister() {
    let ws = Ws::new();
    let google = GoogleMock::start(&oauth_client_id());
    let browser = SimBrowser::new(Browser::ForgedState, Some(Arc::clone(&google.st)));
    let env = ws.env(google.endpoints(), &browser);

    let err = oauth::connect_in(&env).await.unwrap_err();
    assert!(matches!(err, AppError::OAuth(_)));
    assert!(!err.to_string().contains(CODE));
    assert!(
        google.st.lock().unwrap().grants.is_empty(),
        "code jamais échangé"
    );
    assert!(ws.stored_tokens().is_none());
    assert_eq!(ws.account_status(), None);
    let acc = oauth::get_account_in(&env).await.unwrap();
    assert_eq!(acc.status, ConnectionStatus::Disconnected);
    assert_eq!(acc.email, None);
}

#[tokio::test]
async fn delai_depasse_ferme_le_listener() {
    let ws = Ws::new();
    let google = GoogleMock::start(&oauth_client_id());
    let browser = SimBrowser::new(Browser::Silent, None);
    let mut env = ws.env(google.endpoints(), &browser);
    env.callback_timeout = Duration::from_millis(200);

    let err = oauth::connect_in(&env).await.unwrap_err();
    assert!(err.to_string().contains("Délai"));
    let url = browser.last_url.lock().unwrap().clone().unwrap();
    let u = reqwest::Url::parse(&url).unwrap();
    let redirect = u
        .query_pairs()
        .find(|(k, _)| k == "redirect_uri")
        .unwrap()
        .1
        .into_owned();
    let port: u16 = redirect.rsplit(':').next().unwrap().parse().unwrap();
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    assert!(ws.stored_tokens().is_none());
}

#[tokio::test]
async fn disconnect_revoque_puis_purge_le_trousseau() {
    let ws = Ws::new();
    let google = GoogleMock::start(&oauth_client_id());
    let browser = SimBrowser::new(Browser::Consent, Some(Arc::clone(&google.st)));
    let env = ws.env(google.endpoints(), &browser);
    oauth::connect_in(&env).await.unwrap();

    oauth::disconnect_in(&env).await.unwrap();
    assert_eq!(google.st.lock().unwrap().revoked, [REFRESH]);
    assert!(ws.stored_tokens().is_none());
    assert_eq!(ws.account_status().as_deref(), Some("disconnected"));
    let acc = oauth::get_account_in(&env).await.unwrap();
    assert_eq!(acc.status, ConnectionStatus::Disconnected);
    // Idempotent.
    oauth::disconnect_in(&env).await.unwrap();
}

#[tokio::test]
async fn compatible_mock_oauth_lot02() {
    // Scénario valide du double LOT-02 (`/token` + `/userinfo`).
    let ws = Ws::new();
    let mock = MockOAuthServer::start(
        TokenScenario::Valid,
        ProfileScenario::workspace("bob@client-dev.example.com", "client-dev.example.com"),
    );
    let browser = SimBrowser::new(Browser::Consent, None);
    let env = ws.env(GoogleEndpoints::with_base(&mock.base_url()), &browser);
    let acc = oauth::connect_in(&env).await.unwrap();
    assert_eq!(acc.status, ConnectionStatus::Connected);
    assert_eq!(acc.email.as_deref(), Some("bob@client-dev.example.com"));
    assert!(ws.stored_tokens().is_some());
    ws.assert_absent_from_disk(&["mock-refresh-token", "mock-access-token"]);

    // Scénario `invalid_grant` du double LOT-02 dès l'échange : refus, rien persisté.
    let ws2 = Ws::new();
    let mock2 = MockOAuthServer::start(
        TokenScenario::InvalidGrant,
        ProfileScenario::workspace("bob@client-dev.example.com", "client-dev.example.com"),
    );
    let env2 = ws2.env(GoogleEndpoints::with_base(&mock2.base_url()), &browser);
    let err = oauth::connect_in(&env2).await.unwrap_err();
    assert!(matches!(err, AppError::OAuth(_)));
    assert!(ws2.stored_tokens().is_none());
    assert_eq!(ws2.account_status(), None);
}

#[tokio::test]
async fn reponse_sans_scope_refusee_revoquee_sans_trace() {
    let ws = Ws::new();
    let google = GoogleMock::start(&oauth_client_id());
    google.st.lock().unwrap().omit_scope = true;
    let browser = SimBrowser::new(Browser::Consent, Some(Arc::clone(&google.st)));
    let env = ws.env(google.endpoints(), &browser);

    let err = oauth::connect_in(&env).await.unwrap_err();
    assert!(matches!(err, AppError::OAuth(_)));
    assert!(
        !google.st.lock().unwrap().revoked.is_empty(),
        "token révoqué"
    );
    assert!(ws.stored_tokens().is_none());
    assert_eq!(ws.account_status(), None);
}
