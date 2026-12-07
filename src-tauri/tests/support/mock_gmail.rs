//! Mock de l'API Gmail (`users.getProfile`, `users.messages.list/get`,
//! `history.list`) et double du flux OAuth (endpoint token loopback +
//! `userinfo`), tous deux en loopback (REQ-027, REQ-008).

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::fixtures::load_email_fixtures;
use super::http_mock::{HttpMock, MockAction, MockRequest};

/// Profil de compte simulé — domaine du claim `hd` (`None` pour un compte
/// grand public @gmail.com, `Some(domaine)` pour un compte Workspace).
#[derive(Clone, Debug)]
pub struct ProfileScenario {
    pub email: String,
    pub domain_claim: Option<String>,
}

impl ProfileScenario {
    pub fn workspace(email: &str, domain: &str) -> Self {
        Self {
            email: email.to_string(),
            domain_claim: Some(domain.to_string()),
        }
    }

    pub fn gmail_personal(email: &str) -> Self {
        Self {
            email: email.to_string(),
            domain_claim: None,
        }
    }
}

struct GmailState {
    profile: ProfileScenario,
    emails: Vec<Value>,
    history_expired: bool,
    /// `Some((ids, history_id))` : réponse `history.list` positive
    /// configurée par [`MockGmailApi::set_history_page`] (AC-024, QA
    /// LOT-23.13) — `messagesAdded` porte réellement ces ids plutôt que la
    /// page vide par défaut ci-dessous. `history_id` est le nouveau
    /// `historyId` renvoyé par cette page.
    history_page: Option<(Vec<String>, String)>,
}

/// Journal des requêtes reçues (méthode + chemin), pour prouver après coup
/// qu'aucun appel d'écriture n'a été fait (LOT-17, REQ-013 crit. 2) — sans
/// dépendre de la seule absence de route côté client (garantie structurelle,
/// voir `gmail_client.rs`), une garantie exécutable en plus.
pub struct MockGmailApi {
    mock: HttpMock,
    state: Arc<Mutex<GmailState>>,
    requests: Arc<Mutex<Vec<(String, String)>>>,
}

impl MockGmailApi {
    pub fn start(profile: ProfileScenario) -> Self {
        let state = Arc::new(Mutex::new(GmailState {
            profile,
            emails: load_email_fixtures(),
            history_expired: false,
            history_page: None,
        }));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let state_for_handler = Arc::clone(&state);
        let requests_for_handler = Arc::clone(&requests);
        let mock = HttpMock::start(Arc::new(move |req: &MockRequest| {
            requests_for_handler
                .lock()
                .unwrap()
                .push((req.method.clone(), req.path.clone()));
            handle_gmail(req, &state_for_handler)
        }));
        Self {
            mock,
            state,
            requests,
        }
    }

    pub fn base_url(&self) -> String {
        self.mock.base_url()
    }

    pub fn set_history_expired(&self, expired: bool) {
        self.state.lock().unwrap().history_expired = expired;
    }

    /// Configure `history.list` pour renvoyer réellement `ids` dans
    /// `messagesAdded` (au lieu de la page vide par défaut) avec
    /// `new_history_id` comme nouveau `historyId` — seul moyen, au niveau du
    /// harnais partagé, de prouver positivement AC-024 (« seuls les
    /// changements postérieurs à `historyId` sont récupérés ») de bout en
    /// bout contre `sync::run_sync_with`, sans dépendre du mock
    /// auto-contenu interne à `src/sync.rs`. Chaque id doit correspondre à
    /// une fixture chargée (sinon `messages.get` renverra 404).
    pub fn set_history_page(&self, ids: &[&str], new_history_id: &str) {
        self.state.lock().unwrap().history_page = Some((
            ids.iter().map(|s| s.to_string()).collect(),
            new_history_id.to_string(),
        ));
    }

    pub fn email_count(&self) -> usize {
        self.state.lock().unwrap().emails.len()
    }

    /// Toutes les requêtes reçues (méthode, chemin), dans l'ordre.
    pub fn requests(&self) -> Vec<(String, String)> {
        self.requests.lock().unwrap().clone()
    }

    /// `true` si toutes les requêtes reçues jusqu'ici sont des lectures
    /// (`GET`) — preuve exécutable qu'aucune écriture Gmail n'a été tentée.
    pub fn only_reads_received(&self) -> bool {
        self.requests().iter().all(|(method, _)| method == "GET")
    }
}

fn handle_gmail(req: &MockRequest, state: &Arc<Mutex<GmailState>>) -> MockAction {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/gmail/v1/users/me/profile") => handle_profile(state),
        ("GET", "/gmail/v1/users/me/messages") => handle_list(req, state),
        ("GET", "/gmail/v1/users/me/history") => handle_history(req, state),
        ("GET", path) if path.starts_with("/gmail/v1/users/me/messages/") => {
            handle_get(path, state)
        }
        _ => MockAction::NotFound,
    }
}

fn handle_profile(state: &Arc<Mutex<GmailState>>) -> MockAction {
    let guard = state.lock().unwrap();
    MockAction::Json {
        status: 200,
        body: json!({
            "emailAddress": guard.profile.email,
            "messagesTotal": guard.emails.len(),
            "historyId": "10000",
        }),
    }
}

fn handle_list(req: &MockRequest, state: &Arc<Mutex<GmailState>>) -> MockAction {
    let guard = state.lock().unwrap();
    let max_results: usize = req
        .query
        .get("maxResults")
        .and_then(|v| v.parse().ok())
        .unwrap_or(guard.emails.len());
    let messages: Vec<Value> = guard
        .emails
        .iter()
        .take(max_results)
        .map(|m| json!({ "id": m["id"], "threadId": m["threadId"] }))
        .collect();
    MockAction::Json {
        status: 200,
        body: json!({ "messages": messages, "resultSizeEstimate": guard.emails.len() }),
    }
}

fn handle_get(path: &str, state: &Arc<Mutex<GmailState>>) -> MockAction {
    let id = path.trim_start_matches("/gmail/v1/users/me/messages/");
    let guard = state.lock().unwrap();
    match guard.emails.iter().find(|m| m["id"].as_str() == Some(id)) {
        Some(msg) => MockAction::Json {
            status: 200,
            body: msg.clone(),
        },
        None => MockAction::Json {
            status: 404,
            body: json!({ "error": { "code": 404, "message": "Requested entity was not found." } }),
        },
    }
}

fn handle_history(req: &MockRequest, state: &Arc<Mutex<GmailState>>) -> MockAction {
    let guard = state.lock().unwrap();
    let start_history_id = req.query.get("startHistoryId").cloned().unwrap_or_default();
    if guard.history_expired || start_history_id == "expired" {
        return MockAction::Json {
            status: 404,
            body: json!({ "error": { "code": 404, "message": "Requested entity was not found." } }),
        };
    }
    if let Some((ids, new_history_id)) = &guard.history_page {
        let messages_added: Vec<Value> = ids
            .iter()
            .map(|id| json!({ "message": { "id": id } }))
            .collect();
        return MockAction::Json {
            status: 200,
            body: json!({
                "history": [{ "id": new_history_id, "messagesAdded": messages_added }],
                "historyId": new_history_id,
            }),
        };
    }

    MockAction::Json {
        status: 200,
        body: json!({
            "history": [{ "id": "10001", "messagesAdded": [] }],
            "historyId": "10001",
        }),
    }
}

// ---------------------------------------------------------------------------
// OAuth : endpoint de token loopback + userinfo (REQ-008/009)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenScenario {
    Valid,
    InvalidGrant,
}

struct OAuthState {
    token_scenario: TokenScenario,
    userinfo: ProfileScenario,
}

pub struct MockOAuthServer {
    mock: HttpMock,
    #[allow(dead_code)]
    state: Arc<Mutex<OAuthState>>,
}

impl MockOAuthServer {
    pub fn start(token_scenario: TokenScenario, userinfo: ProfileScenario) -> Self {
        let state = Arc::new(Mutex::new(OAuthState {
            token_scenario,
            userinfo,
        }));
        let state_for_handler = Arc::clone(&state);
        let mock = HttpMock::start(Arc::new(move |req: &MockRequest| {
            handle_oauth(req, &state_for_handler)
        }));
        Self { mock, state }
    }

    pub fn base_url(&self) -> String {
        self.mock.base_url()
    }
}

fn handle_oauth(req: &MockRequest, state: &Arc<Mutex<OAuthState>>) -> MockAction {
    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/token") => handle_token(state),
        ("GET", "/userinfo") => handle_userinfo(state),
        _ => MockAction::NotFound,
    }
}

fn handle_token(state: &Arc<Mutex<OAuthState>>) -> MockAction {
    let guard = state.lock().unwrap();
    match guard.token_scenario {
        TokenScenario::Valid => MockAction::Json {
            status: 200,
            body: json!({
                "access_token": "mock-access-token",
                "refresh_token": "mock-refresh-token",
                "expires_in": 3599,
                "token_type": "Bearer",
                "scope": "https://www.googleapis.com/auth/gmail.readonly",
            }),
        },
        TokenScenario::InvalidGrant => MockAction::Json {
            status: 400,
            body: json!({ "error": "invalid_grant", "error_description": "Token has been expired or revoked." }),
        },
    }
}

fn handle_userinfo(state: &Arc<Mutex<OAuthState>>) -> MockAction {
    let guard = state.lock().unwrap();
    let mut body = json!({
        "email": guard.userinfo.email,
        "verified_email": true,
    });
    if let Some(domain) = &guard.userinfo.domain_claim {
        body["hd"] = json!(domain);
    }
    MockAction::Json { status: 200, body }
}
