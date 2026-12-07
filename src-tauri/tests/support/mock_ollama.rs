//! Mock des routes Ollama utilisées par LocaMail (SPEC §Module 1) :
//! `GET /api/version`, `POST /api/pull` (NDJSON), `POST /api/blobs/sha256:…`,
//! `POST /api/create`, `POST /api/show`, `POST /api/chat`, `GET /api/ps`.
//! Plus une route synthétique `GET /fallback/model.gguf` qui tient lieu de
//! ressource HF distante pour tester le repli HTTP avec reprise (`Range`,
//! REQ-003/004) — le vrai `/api/pull` d'Ollama ne s'interrompt/reprend pas
//! via `Range`, c'est le téléchargement HF direct (SPEC, ligne « 3b. Fallback »)
//! qui en a besoin.

use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use super::http_mock::{HttpMock, MockAction, MockRequest};

pub const FALLBACK_PATH: &str = "/fallback/model.gguf";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullScenario {
    Success,
    Fail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatScenario {
    ValidJson,
    /// Premier appel : JSON hors schéma. Deuxième appel (retry, REQ-014) : valide.
    InvalidThenValid,
}

#[derive(Clone, Copy, Debug)]
pub struct PsScenario {
    pub size: u64,
    pub size_vram: u64,
}

impl PsScenario {
    pub fn vram_ratio(&self) -> f64 {
        if self.size == 0 {
            0.0
        } else {
            self.size_vram as f64 / self.size as f64
        }
    }
}

struct OllamaState {
    pull_scenario: PullScenario,
    chat_scenario: ChatScenario,
    chat_calls: u32,
    ps_scenario: PsScenario,
    fallback_payload: Vec<u8>,
    /// `Some(pct)` : une requête SANS en-tête `Range` est coupée après `pct`%
    /// des octets. `None` : réponse complète normale. Une requête AVEC
    /// `Range` est toujours honorée intégralement depuis l'offset demandé
    /// (simule la reprise après l'interruption).
    fallback_interrupt_pct: Option<u8>,
}

pub struct MockOllama {
    mock: HttpMock,
    state: Arc<Mutex<OllamaState>>,
    /// Corps bruts (`messages` JSON) de chaque requête `/api/chat` reçue,
    /// dans l'ordre — preuve exécutable que le prompt réellement envoyé sur
    /// le fil porte bien les règles NL / exemples few-shot configurés
    /// (AC-037/045, QA LOT-23.13), plutôt qu'une simple relecture de
    /// `ClassifierConfig` côté test.
    chat_request_bodies: Arc<Mutex<Vec<String>>>,
}

impl MockOllama {
    pub fn start(
        pull_scenario: PullScenario,
        chat_scenario: ChatScenario,
        ps_scenario: PsScenario,
    ) -> Self {
        let state = Arc::new(Mutex::new(OllamaState {
            pull_scenario,
            chat_scenario,
            chat_calls: 0,
            ps_scenario,
            fallback_payload: synthetic_model_bytes(),
            fallback_interrupt_pct: None,
        }));
        let chat_request_bodies = Arc::new(Mutex::new(Vec::new()));
        let state_for_handler = Arc::clone(&state);
        let bodies_for_handler = Arc::clone(&chat_request_bodies);
        let mock = HttpMock::start(Arc::new(move |req: &MockRequest| {
            if req.method == "POST" && req.path == "/api/chat" {
                bodies_for_handler
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&req.body).into_owned());
            }
            handle(req, &state_for_handler)
        }));
        Self {
            mock,
            state,
            chat_request_bodies,
        }
    }

    /// Corps bruts de chaque requête `/api/chat` reçue jusqu'ici, dans
    /// l'ordre d'arrivée.
    pub fn chat_request_bodies(&self) -> Vec<String> {
        self.chat_request_bodies.lock().unwrap().clone()
    }

    pub fn base_url(&self) -> String {
        self.mock.base_url()
    }

    pub fn addr(&self) -> std::net::SocketAddr {
        self.mock.addr()
    }

    /// Configure l'interruption du fallback HTTP à `pct`% (REQ-003). `None`
    /// désactive l'interruption (réponse complète).
    pub fn set_fallback_interrupt_pct(&self, pct: Option<u8>) {
        self.state.lock().unwrap().fallback_interrupt_pct = pct;
    }

    pub fn fallback_payload(&self) -> Vec<u8> {
        self.state.lock().unwrap().fallback_payload.clone()
    }

    pub fn fallback_sha256_hex(&self) -> String {
        hex_encode(&Sha256::digest(self.fallback_payload()))
    }
}

fn synthetic_model_bytes() -> Vec<u8> {
    // Contenu fictif déterministe (PAS un vrai GGUF) ; assez volumineux pour
    // tester des coupures/reprises à des pourcentages non triviaux.
    (0..20_000u32).map(|i| (i % 251) as u8).collect()
}

fn handle(req: &MockRequest, state: &Arc<Mutex<OllamaState>>) -> MockAction {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/version") => MockAction::Json {
            status: 200,
            body: serde_json::json!({ "version": "0.11.11-mock" }),
        },
        ("POST", "/api/pull") => handle_pull(state),
        ("GET", FALLBACK_PATH) => handle_fallback(req, state),
        ("POST", "/api/create") => MockAction::Json {
            status: 200,
            body: serde_json::json!({ "status": "success" }),
        },
        ("POST", "/api/show") => MockAction::Json {
            status: 200,
            body: serde_json::json!({
                "template": "{{ .Prompt }}",
                "parameters": "num_ctx 16384\ntemperature 0.1",
                "model_info": { "general.parameter_count": 27_000_000_000u64 },
            }),
        },
        ("POST", "/api/chat") => handle_chat(state),
        ("GET", "/api/ps") => handle_ps(state),
        ("POST", path) if path.starts_with("/api/blobs/sha256:") => handle_blob(path, req),
        _ => MockAction::NotFound,
    }
}

fn handle_pull(state: &Arc<Mutex<OllamaState>>) -> MockAction {
    let scenario = state.lock().unwrap().pull_scenario;
    match scenario {
        PullScenario::Fail => MockAction::Json {
            status: 500,
            body: serde_json::json!({ "error": "pull model manifest: file does not exist" }),
        },
        PullScenario::Success => {
            let total: u64 = 1_000_000;
            let mut body = String::new();
            for pct in [0u64, 25, 50, 75, 100] {
                let completed = total * pct / 100;
                if pct < 100 {
                    body.push_str(
                        &serde_json::json!({ "status": "pulling manifest", "completed": completed, "total": total })
                            .to_string(),
                    );
                } else {
                    body.push_str(&serde_json::json!({ "status": "success" }).to_string());
                }
                body.push('\n');
            }
            MockAction::Raw {
                status: 200,
                headers: vec![(
                    "Content-Type".to_string(),
                    "application/x-ndjson".to_string(),
                )],
                body: body.into_bytes(),
            }
        }
    }
}

fn handle_fallback(req: &MockRequest, state: &Arc<Mutex<OllamaState>>) -> MockAction {
    let guard = state.lock().unwrap();
    let payload = guard.fallback_payload.clone();
    let total = payload.len();

    if let Some(range) = req.header("range") {
        if let Some(start) = parse_range_start(range) {
            if start < total {
                let slice = payload[start..].to_vec();
                let end = total - 1;
                return MockAction::Raw {
                    status: 206,
                    headers: vec![
                        (
                            "Content-Type".to_string(),
                            "application/octet-stream".to_string(),
                        ),
                        (
                            "Content-Range".to_string(),
                            format!("bytes {start}-{end}/{total}"),
                        ),
                        ("Accept-Ranges".to_string(), "bytes".to_string()),
                    ],
                    body: slice,
                };
            }
        }
    }

    match guard.fallback_interrupt_pct {
        Some(pct) => {
            let bytes_to_send = total * pct as usize / 100;
            MockAction::Truncated {
                status: 200,
                headers: vec![
                    (
                        "Content-Type".to_string(),
                        "application/octet-stream".to_string(),
                    ),
                    ("Accept-Ranges".to_string(), "bytes".to_string()),
                ],
                full_body: payload,
                bytes_to_send,
            }
        }
        None => MockAction::Raw {
            status: 200,
            headers: vec![
                (
                    "Content-Type".to_string(),
                    "application/octet-stream".to_string(),
                ),
                ("Accept-Ranges".to_string(), "bytes".to_string()),
            ],
            body: payload,
        },
    }
}

/// Parse `"bytes=<start>-"` (seule forme utilisée par nos tests).
fn parse_range_start(range: &str) -> Option<usize> {
    let rest = range.strip_prefix("bytes=")?;
    let (start, _end) = rest.split_once('-')?;
    start.parse().ok()
}

fn handle_blob(path: &str, req: &MockRequest) -> MockAction {
    let expected_hex = path.trim_start_matches("/api/blobs/sha256:");
    let actual_hex = hex_encode(&Sha256::digest(&req.body[..]));
    if actual_hex.eq_ignore_ascii_case(expected_hex) {
        MockAction::Json {
            status: 201,
            body: serde_json::json!({ "status": "success" }),
        }
    } else {
        MockAction::Json {
            status: 400,
            body: serde_json::json!({
                "error": format!("digest mismatch: attendu {expected_hex}, calculé {actual_hex}")
            }),
        }
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn handle_chat(state: &Arc<Mutex<OllamaState>>) -> MockAction {
    let mut guard = state.lock().unwrap();
    guard.chat_calls += 1;
    let call_no = guard.chat_calls;
    let scenario = guard.chat_scenario;
    drop(guard);

    match scenario {
        ChatScenario::ValidJson => MockAction::Json {
            status: 200,
            body: valid_chat_response(),
        },
        ChatScenario::InvalidThenValid if call_no == 1 => MockAction::Json {
            status: 200,
            body: invalid_chat_response(),
        },
        ChatScenario::InvalidThenValid => MockAction::Json {
            status: 200,
            body: valid_chat_response(),
        },
    }
}

fn valid_chat_response() -> serde_json::Value {
    let content = serde_json::json!({
        "category": "urgent",
        "confidence": 0.87,
        "summary": "Le client demande une réponse avant vendredi.",
        // Contrat SPEC : `[{"type": "tache|date|montant", "value": "…"}]`.
        "actions": [{"type": "tache", "value": "Répondre au client avant vendredi"}],
        "needs_reply": true,
    })
    .to_string();
    serde_json::json!({
        "model": "locamail",
        "message": { "role": "assistant", "content": content },
        "done": true,
    })
}

/// Sortie hors schéma (catégorie hors énumération fermée, `confidence` en
/// chaîne au lieu d'un flottant) — simule REQ-014 « sortie non conforme ».
fn invalid_chat_response() -> serde_json::Value {
    let content = r#"{"category": "promo", "confidence": "haute"}"#.to_string();
    serde_json::json!({
        "model": "locamail",
        "message": { "role": "assistant", "content": content },
        "done": true,
    })
}

fn handle_ps(state: &Arc<Mutex<OllamaState>>) -> MockAction {
    let ps = state.lock().unwrap().ps_scenario;
    MockAction::Json {
        status: 200,
        body: serde_json::json!({
            "models": [{
                "name": "locamail",
                "size": ps.size,
                "size_vram": ps.size_vram,
            }],
        }),
    }
}
