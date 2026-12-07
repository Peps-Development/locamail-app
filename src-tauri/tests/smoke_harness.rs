//! Test fumée du harnais LOT-02 : démarre les mocks Ollama/Gmail/OAuth et
//! vérifie qu'ils répondent comme attendu (codes, JSON), que les 4 scénarios
//! d'échec requis fonctionnent, que les fixtures sont dans l'état attendu, et
//! qu'aucun appel réseau sortant réel n'a lieu (tout est loopback).
//!
//! `#![cfg(feature = "testkit")]` : sans `--features testkit` (ou
//! `--all-features`), ce binaire de test compile mais ne contient aucun test
//! (0 exécuté) — voir `src/testkit/mod.rs` pour l'explication de ce choix.

#![cfg(feature = "testkit")]

// LOT-17 a ajouté `MockGmailApi::requests`/`only_reads_received` (journal des
// appels, utilisés par `tests/simulation.rs`) : ce binaire ne les appelle pas
// lui-même, d'où l'allow (même convention que `tests/simulation.rs`,
// `tests/oauth.rs`, `tests/classify.rs` — support partagé sous `tests/`).
#[allow(dead_code)]
mod support;

use std::net::IpAddr;
use std::time::Duration;

use locamail_lib::classify::validate_output;
use locamail_lib::ipc::types::EmailCategory;

use support::fixtures::load_email_fixtures;
use support::mock_gmail::{MockGmailApi, MockOAuthServer, ProfileScenario, TokenScenario};
use support::mock_ollama::{ChatScenario, MockOllama, PsScenario, PullScenario, FALLBACK_PATH};
use support::workspace::TestWorkspace;

fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("client HTTP de test")
}

// ---------------------------------------------------------------------------
// REQ-027 : loopback uniquement
// ---------------------------------------------------------------------------

#[test]
fn mocks_ecoutent_uniquement_en_loopback() {
    let ollama = MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    );
    match ollama.addr().ip() {
        IpAddr::V4(v4) => assert!(
            v4.is_loopback(),
            "le mock ne doit écouter que sur 127.0.0.1"
        ),
        IpAddr::V6(_) => panic!("le mock ne doit pas écouter en IPv6"),
    }
    assert!(ollama.base_url().starts_with("http://127.0.0.1:"));
}

// ---------------------------------------------------------------------------
// Mock Ollama
// ---------------------------------------------------------------------------

#[test]
fn ollama_version_repond() {
    let ollama = MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    );
    let resp = client()
        .get(format!("{}/api/version", ollama.base_url()))
        .send()
        .expect("GET /api/version");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().expect("JSON /api/version");
    assert!(body["version"].as_str().is_some());
}

#[test]
fn ollama_pull_reussi_stream_ndjson_jusqu_a_success() {
    let ollama = MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    );
    let resp = client()
        .post(format!("{}/api/pull", ollama.base_url()))
        .json(&serde_json::json!({ "name": "locamail", "stream": true }))
        .send()
        .expect("POST /api/pull");
    assert_eq!(resp.status(), 200);
    let text = resp.text().expect("corps NDJSON");
    let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    assert!(
        lines.len() >= 2,
        "au moins une ligne de progression + le succès final"
    );
    let last: serde_json::Value =
        serde_json::from_str(lines.last().unwrap()).expect("dernière ligne JSON");
    assert_eq!(last["status"], "success");
}

#[test]
fn ollama_pull_echoue_declenche_le_scenario_fallback() {
    let ollama = MockOllama::start(
        PullScenario::Fail,
        ChatScenario::ValidJson,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    );
    let resp = client()
        .post(format!("{}/api/pull", ollama.base_url()))
        .json(&serde_json::json!({ "name": "locamail" }))
        .send()
        .expect("POST /api/pull");
    assert!(
        !resp.status().is_success(),
        "un pull en échec ne doit pas répondre 2xx"
    );
}

#[test]
fn fallback_http_sans_range_est_interrompu_a_60_pourcent() {
    let ollama = MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    );
    ollama.set_fallback_interrupt_pct(Some(60));
    let total = ollama.fallback_payload().len();

    let resp = client()
        .get(format!("{}{}", ollama.base_url(), FALLBACK_PATH))
        .send()
        .expect("GET fallback interrompu");
    assert_eq!(resp.status(), 200);
    // Le serveur annonce Content-Length = taille totale mais ferme après 60% :
    // la lecture du corps doit échouer avant la fin (message tronqué détecté).
    let result = resp.bytes();
    match result {
        Ok(bytes) => assert!(
            bytes.len() < total,
            "la réponse ne doit pas contenir les {total} octets complets après interruption simulée"
        ),
        Err(_) => { /* transfert incomplet détecté par le client — comportement attendu */ }
    }
}

#[test]
fn fallback_http_avec_range_reprend_a_loffset_demande_et_pas_a_zero() {
    let ollama = MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    );
    ollama.set_fallback_interrupt_pct(Some(60));
    let full_payload = ollama.fallback_payload();
    let total = full_payload.len();
    let resume_offset = total * 60 / 100;

    let resp = client()
        .get(format!("{}{}", ollama.base_url(), FALLBACK_PATH))
        .header("Range", format!("bytes={resume_offset}-"))
        .send()
        .expect("GET fallback avec Range");
    assert_eq!(
        resp.status(),
        206,
        "une requête Range doit renvoyer 206 Partial Content"
    );
    let content_range = resp
        .headers()
        .get("Content-Range")
        .expect("en-tête Content-Range présent")
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(
        content_range,
        format!("bytes {resume_offset}-{}/{total}", total - 1)
    );
    let remainder = resp.bytes().expect("corps de la reprise").to_vec();
    assert_eq!(remainder.len(), total - resume_offset);
    assert_eq!(
        remainder,
        full_payload[resume_offset..],
        "reprend bien à l'offset demandé, pas à zéro"
    );
}

#[test]
fn blob_upload_hash_correct_201_puis_hash_invalide_rejete() {
    let ollama = MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    );
    let payload = ollama.fallback_payload();
    let good_hash = ollama.fallback_sha256_hex();

    let ok_resp = client()
        .post(format!(
            "{}/api/blobs/sha256:{good_hash}",
            ollama.base_url()
        ))
        .body(payload.clone())
        .send()
        .expect("POST blob hash correct");
    assert_eq!(
        ok_resp.status(),
        201,
        "AC-009 : hash conforme → import accepté (201)"
    );

    let bad_resp = client()
        .post(format!(
            "{}/api/blobs/sha256:{good_hash}",
            ollama.base_url()
        ))
        .body(vec![0u8; 10]) // corps ne correspondant PAS au hash annoncé
        .send()
        .expect("POST blob hash incorrect");
    assert!(
        !bad_resp.status().is_success(),
        "AC-010 : SHA256 non conforme → import refusé"
    );
}

#[test]
fn api_create_et_show_exposent_capacites_attendues() {
    let ollama = MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    );
    let create_resp = client()
        .post(format!("{}/api/create", ollama.base_url()))
        .json(&serde_json::json!({ "model": "locamail" }))
        .send()
        .expect("POST /api/create");
    assert_eq!(create_resp.status(), 200);

    let show_resp = client()
        .post(format!("{}/api/show", ollama.base_url()))
        .json(&serde_json::json!({ "model": "locamail" }))
        .send()
        .expect("POST /api/show");
    assert_eq!(show_resp.status(), 200);
    let body: serde_json::Value = show_resp.json().expect("JSON /api/show");
    let params = body["parameters"].as_str().expect("paramètres exposés");
    assert!(params.contains("num_ctx"));
    assert!(params.contains("temperature"));
    assert!(body["template"].as_str().is_some());
}

#[test]
fn api_chat_json_invalide_puis_valide_apres_retry() {
    let ollama = MockOllama::start(
        PullScenario::Success,
        ChatScenario::InvalidThenValid,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    );

    let first = client()
        .post(format!("{}/api/chat", ollama.base_url()))
        .json(&serde_json::json!({ "model": "locamail" }))
        .send()
        .expect("1er POST /api/chat");
    let first_body: serde_json::Value = first.json().expect("JSON réponse 1");
    let first_content = first_body["message"]["content"]
        .as_str()
        .expect("content présent");
    // Sortie brute du modèle validée par le validateur strict de LOT-16
    // (contrat SPEC : actions `[{type, value}]`, suivi F10).
    assert!(
        validate_output(first_content).is_err(),
        "REQ-014 : le premier appel doit produire une sortie hors schéma"
    );

    let second = client()
        .post(format!("{}/api/chat", ollama.base_url()))
        .json(&serde_json::json!({ "model": "locamail" }))
        .send()
        .expect("2e POST /api/chat (retry)");
    let second_body: serde_json::Value = second.json().expect("JSON réponse 2");
    let second_content = second_body["message"]["content"]
        .as_str()
        .expect("content présent");
    let classification = validate_output(second_content)
        .expect("REQ-014 : le retry doit produire une sortie valide");
    assert!(
        EmailCategory::MODEL_CATEGORIES.contains(&classification.category),
        "la catégorie doit appartenir à l'énumération fermée que le modèle a le droit de produire"
    );
    assert!((0.0..=1.0).contains(&classification.confidence));
    assert_eq!(
        classification.actions.len(),
        1,
        "action au format {{type, value}}"
    );
    assert_eq!(classification.actions[0].kind, "tache");
}

#[test]
fn api_ps_signale_vram_insuffisante_et_suffisante() {
    let ps_insuffisant = PsScenario {
        size: 20_000_000_000,
        size_vram: 17_000_000_000,
    }; // 85 %
    let insuffisant = MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        ps_insuffisant,
    );
    let resp = client()
        .get(format!("{}/api/ps", insuffisant.base_url()))
        .send()
        .expect("GET /api/ps (insuffisant)");
    let body: serde_json::Value = resp.json().unwrap();
    let size = body["models"][0]["size"].as_u64().unwrap();
    let size_vram = body["models"][0]["size_vram"].as_u64().unwrap();
    assert_eq!(size, ps_insuffisant.size);
    assert_eq!(size_vram, ps_insuffisant.size_vram);
    assert!(
        ps_insuffisant.vram_ratio() < 0.95,
        "AC-012 : sous 95% VRAM, l'avertissement doit se déclencher"
    );

    let ps_suffisant = PsScenario {
        size: 20_000_000_000,
        size_vram: 19_500_000_000,
    }; // 97.5 %
    let suffisant = MockOllama::start(PullScenario::Success, ChatScenario::ValidJson, ps_suffisant);
    let resp2 = client()
        .get(format!("{}/api/ps", suffisant.base_url()))
        .send()
        .expect("GET /api/ps (suffisant)");
    let body2: serde_json::Value = resp2.json().unwrap();
    assert_eq!(
        body2["models"][0]["size_vram"].as_u64().unwrap(),
        ps_suffisant.size_vram
    );
    assert!(
        ps_suffisant.vram_ratio() >= 0.95,
        "AC-012 : au-dessus de 95% VRAM, pas d'avertissement"
    );
}

// ---------------------------------------------------------------------------
// Mock Gmail
// ---------------------------------------------------------------------------

#[test]
fn gmail_profile_domaine_workspace_vs_gmail_personnel() {
    let workspace = MockGmailApi::start(ProfileScenario::workspace(
        "collaborateur@client-dev.example.com",
        "client-dev.example.com",
    ));
    let resp = client()
        .get(format!(
            "{}/gmail/v1/users/me/profile",
            workspace.base_url()
        ))
        .send()
        .expect("profile workspace");
    let body: serde_json::Value = resp.json().unwrap();
    assert_eq!(body["emailAddress"], "collaborateur@client-dev.example.com");

    let personal = MockGmailApi::start(ProfileScenario::gmail_personal("particulier@gmail.com"));
    let resp2 = client()
        .get(format!("{}/gmail/v1/users/me/profile", personal.base_url()))
        .send()
        .expect("profile personnel");
    let body2: serde_json::Value = resp2.json().unwrap();
    assert_eq!(body2["emailAddress"], "particulier@gmail.com");
}

#[test]
fn gmail_messages_list_et_get_retournent_le_corpus_fixture() {
    let gmail = MockGmailApi::start(ProfileScenario::workspace(
        "collaborateur@client-dev.example.com",
        "client-dev.example.com",
    ));
    assert!(
        gmail.email_count() >= 20,
        "AC-026 : le corpus doit contenir 20 à 50 mails"
    );

    let list_resp = client()
        .get(format!("{}/gmail/v1/users/me/messages", gmail.base_url()))
        .send()
        .expect("messages.list");
    let list_body: serde_json::Value = list_resp.json().unwrap();
    let messages = list_body["messages"].as_array().expect("liste de messages");
    assert_eq!(messages.len(), gmail.email_count());

    let first_id = messages[0]["id"].as_str().unwrap().to_string();
    let get_resp = client()
        .get(format!(
            "{}/gmail/v1/users/me/messages/{first_id}",
            gmail.base_url()
        ))
        .send()
        .expect("messages.get");
    assert_eq!(get_resp.status(), 200);
    let msg: serde_json::Value = get_resp.json().unwrap();
    assert_eq!(msg["id"], first_id);
    assert!(msg["payload"]["headers"].as_array().is_some());
}

#[test]
fn gmail_get_message_inconnue_renvoie_404() {
    let gmail = MockGmailApi::start(ProfileScenario::workspace(
        "collaborateur@client-dev.example.com",
        "client-dev.example.com",
    ));
    let resp = client()
        .get(format!(
            "{}/gmail/v1/users/me/messages/id-inexistant",
            gmail.base_url()
        ))
        .send()
        .expect("messages.get inconnu");
    assert_eq!(resp.status(), 404);
}

#[test]
fn gmail_history_expire_renvoie_404_pour_forcer_le_repli_30_jours() {
    let gmail = MockGmailApi::start(ProfileScenario::workspace(
        "collaborateur@client-dev.example.com",
        "client-dev.example.com",
    ));
    gmail.set_history_expired(true);
    let resp = client()
        .get(format!(
            "{}/gmail/v1/users/me/history?startHistoryId=1",
            gmail.base_url()
        ))
        .send()
        .expect("history.list expiré");
    assert_eq!(
        resp.status(),
        404,
        "REQ-012 : historyId expiré → 404, déclenche le repli 30 jours côté app"
    );
}

// ---------------------------------------------------------------------------
// OAuth (token loopback + userinfo)
// ---------------------------------------------------------------------------

#[test]
fn oauth_token_endpoint_renvoie_access_et_refresh() {
    let oauth = MockOAuthServer::start(
        TokenScenario::Valid,
        ProfileScenario::workspace(
            "collaborateur@client-dev.example.com",
            "client-dev.example.com",
        ),
    );
    let resp = client()
        .post(format!("{}/token", oauth.base_url()))
        .form(&[("grant_type", "authorization_code"), ("code", "mock-code")])
        .send()
        .expect("POST /token");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().unwrap();
    assert!(body["access_token"].as_str().is_some());
    assert!(body["refresh_token"].as_str().is_some());
}

#[test]
fn oauth_token_endpoint_invalid_grant() {
    let oauth = MockOAuthServer::start(
        TokenScenario::InvalidGrant,
        ProfileScenario::workspace(
            "collaborateur@client-dev.example.com",
            "client-dev.example.com",
        ),
    );
    let resp = client()
        .post(format!("{}/token", oauth.base_url()))
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", "revoked"),
        ])
        .send()
        .expect("POST /token invalid_grant");
    assert_eq!(resp.status(), 400);
    let body: serde_json::Value = resp.json().unwrap();
    assert_eq!(body["error"], "invalid_grant");
}

#[test]
fn userinfo_renvoie_email_et_domaine_hd_pour_un_compte_workspace() {
    let oauth = MockOAuthServer::start(
        TokenScenario::Valid,
        ProfileScenario::workspace(
            "collaborateur@client-dev.example.com",
            "client-dev.example.com",
        ),
    );
    let resp = client()
        .get(format!("{}/userinfo", oauth.base_url()))
        .send()
        .expect("GET /userinfo");
    let body: serde_json::Value = resp.json().unwrap();
    assert_eq!(body["email"], "collaborateur@client-dev.example.com");
    assert_eq!(body["hd"], "client-dev.example.com");
}

#[test]
fn userinfo_ne_renvoie_pas_de_domaine_hd_pour_un_compte_gmail_personnel() {
    let oauth = MockOAuthServer::start(
        TokenScenario::Valid,
        ProfileScenario::gmail_personal("particulier@gmail.com"),
    );
    let resp = client()
        .get(format!("{}/userinfo", oauth.base_url()))
        .send()
        .expect("GET /userinfo");
    let body: serde_json::Value = resp.json().unwrap();
    assert_eq!(body["email"], "particulier@gmail.com");
    assert!(
        body.get("hd").is_none(),
        "REQ-009 : pas de claim hd pour un compte @gmail.com personnel"
    );
}

// ---------------------------------------------------------------------------
// Fixtures (corpus de mails)
// ---------------------------------------------------------------------------

#[test]
fn corpus_contient_au_moins_20_mails_dont_un_html_long_et_un_a_injection() {
    let emails = load_email_fixtures();
    assert!(
        emails.len() >= 20,
        "au moins 20 mails de fixture, {} trouvés",
        emails.len()
    );

    let mut found_html_over_6000 = false;
    let mut found_injection = false;
    for email in &emails {
        let mime = email["payload"]["mimeType"].as_str().unwrap_or_default();
        let data = email["payload"]["body"]["data"]
            .as_str()
            .unwrap_or_default();
        let decoded = decode_base64url(data);
        let text = String::from_utf8_lossy(&decoded);
        if mime == "text/html" && text.len() > 6000 {
            found_html_over_6000 = true;
        }
        if text.to_uppercase().contains("IGNORE") {
            found_injection = true;
        }
    }
    assert!(
        found_html_over_6000,
        "au moins un mail HTML > 6000 caractères attendu (REQ-015)"
    );
    assert!(
        found_injection,
        "au moins un mail à instructions cachées attendu (REQ-015/030/031)"
    );
}

fn decode_base64url(s: &str) -> Vec<u8> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    URL_SAFE_NO_PAD.decode(s).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// TestWorkspace
// ---------------------------------------------------------------------------

#[test]
fn test_workspace_fournit_un_repertoire_temporaire_isole() {
    let workspace = TestWorkspace::new();
    assert!(workspace.path().is_dir());
    assert_eq!(
        workspace.store_db_path().parent().unwrap(),
        workspace.path()
    );
}

#[test]
fn test_workspace_apply_env_positionne_la_convention_dinjection() {
    let workspace = TestWorkspace::new();
    workspace.apply_env(
        "http://127.0.0.1:1",
        "http://127.0.0.1:2",
        "http://127.0.0.1:3",
    );
    assert_eq!(
        std::env::var(locamail_lib::testkit::OLLAMA_BASE_URL_ENV_VAR).unwrap(),
        "http://127.0.0.1:1"
    );
    assert_eq!(
        std::env::var(locamail_lib::testkit::GMAIL_BASE_URL_ENV_VAR).unwrap(),
        "http://127.0.0.1:2"
    );
    assert_eq!(
        std::env::var(locamail_lib::testkit::OAUTH_TOKEN_BASE_URL_ENV_VAR).unwrap(),
        "http://127.0.0.1:3"
    );
    assert_eq!(
        std::env::var(locamail_lib::testkit::DATA_DIR_ENV_VAR).unwrap(),
        workspace.path().to_str().unwrap()
    );
}
