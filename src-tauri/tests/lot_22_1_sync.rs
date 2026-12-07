//! LOT-22.1 — synchronisation incrémentale Gmail (`sync::run_sync_with`) de
//! bout en bout contre le harnais partagé LOT-02 (`MockGmailApi` +
//! `MockOllama`) : lecture seule stricte (`only_reads_received`), repli
//! resynchronisation 30 jours quand l'historique est absent ou expiré
//! (REQ-012 crit. 2, AC-025), et arrêt net sur un compte qui exige une
//! reconnexion, avant tout appel Gmail (REQ-010, AC-021).
//!
//! Les scénarios qui ont besoin de `messagesAdded` non vides pour un
//! `startHistoryId` donné (AC-024, « seuls les mails postérieurs sont
//! classés ») restent dans `src/sync.rs` (mock auto-contenu) : le mock
//! partagé `MockGmailApi::handle_history` renvoie toujours `messagesAdded:
//! []` sur la branche non expirée — ce fichier ne le modifie pas (partagé
//! par les 17 sous-lots M1 en parallèle).

#![cfg(feature = "testkit")]

#[allow(dead_code)]
mod support;

use locamail_lib::classify::ClassifierConfig;
use locamail_lib::engine::OllamaClient;
use locamail_lib::gmail_client::GmailClient;
use locamail_lib::ipc::types::ConnectionStatus;
use locamail_lib::keychain::MemorySecretStore;
use locamail_lib::store::{Store, DB_FILE_NAME};
use locamail_lib::sync::run_sync_with;

use support::mock_gmail::{MockGmailApi, ProfileScenario};
use support::mock_ollama::{ChatScenario, MockOllama, PsScenario, PullScenario};

fn open_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("data").join(DB_FILE_NAME);
    let secrets = MemorySecretStore::new();
    let store = Store::open_with(&path, &secrets).unwrap();
    (dir, store)
}

fn seed_account(store: &Store, status: &str, history_id: Option<&str>) {
    store
        .conn()
        .execute(
            "INSERT INTO account (id, email, status, history_id, created_at, updated_at)
             VALUES (1, 'alice@client-dev.example.com', ?1, ?2,
                     '2026-09-25T10:00:00Z', '2026-09-25T10:00:00Z')",
            rusqlite::params![status, history_id],
        )
        .unwrap();
}

fn gmail_profile() -> ProfileScenario {
    ProfileScenario::workspace("alice@client-dev.example.com", "client-dev.example.com")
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

// ---------------------------------------------------------------------------
// Pas de `history_id` connu (première synchronisation) : repli direct sur la
// resynchronisation 30 jours (REQ-012 crit. 2). Le mock partagé expose
// `users.messages.list` (bornée par le corpus de fixtures, 20-50 mails,
// AC-026) et `users.getProfile` (nouveau `historyId` de référence) sans
// modification. Preuve exécutable de la lecture seule stricte (REQ-013
// crit. 2 étendu à la sync, M1).
// ---------------------------------------------------------------------------

#[tokio::test]
async fn premiere_sync_resynchronise_30_jours_et_reste_lecture_seule() {
    let (_dir, mut store) = open_store();
    seed_account(&store, "connected", None);

    let gmail_mock = MockGmailApi::start(gmail_profile());
    let fixture_count = gmail_mock.email_count() as u32;
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();
    let cfg = ClassifierConfig::default();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();

    assert!(
        outcome.resynced_30d,
        "aucun history_id de départ : repli attendu"
    );
    assert_eq!(outcome.new_count, fixture_count);
    assert_eq!(outcome.account_status, ConnectionStatus::Connected);
    assert_eq!(
        outcome.history_id, "10000",
        "historyId renvoyé par le mock getProfile"
    );

    assert!(
        gmail_mock.only_reads_received(),
        "le mock Gmail ne doit recevoir que des lectures : {:?}",
        gmail_mock.requests()
    );
    assert!(
        gmail_mock
            .requests()
            .iter()
            .all(|(_, p)| p != "/gmail/v1/users/me/history"),
        "sans history_id de départ, history.list ne doit pas être appelé : {:?}",
        gmail_mock.requests()
    );

    let persisted: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM email_meta", [], |r| r.get(0))
        .unwrap();
    assert_eq!(persisted as u32, fixture_count);
}

// ---------------------------------------------------------------------------
// Historique expiré (`set_history_expired(true)`, HTTP 404 côté mock) :
// même repli resynchronisation 30 jours, jamais un re-téléchargement complet
// hors fenêtre (AC-025).
// ---------------------------------------------------------------------------

#[tokio::test]
async fn sync_resynchronise_30_jours_si_history_list_expire() {
    let (_dir, mut store) = open_store();
    seed_account(&store, "connected", Some("un-historique-perime"));

    let gmail_mock = MockGmailApi::start(gmail_profile());
    gmail_mock.set_history_expired(true);
    let fixture_count = gmail_mock.email_count() as u32;
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();
    let cfg = ClassifierConfig::default();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();

    assert!(outcome.resynced_30d);
    assert_eq!(outcome.new_count, fixture_count);
    assert_eq!(outcome.history_id, "10000");

    // `history.list` a bien été tenté (404) avant le repli — contrairement
    // au cas "pas de history_id" ci-dessus.
    assert!(gmail_mock
        .requests()
        .iter()
        .any(|(m, p)| m == "GET" && p == "/gmail/v1/users/me/history"));
    assert!(
        gmail_mock.only_reads_received(),
        "le mock Gmail ne doit recevoir que des lectures : {:?}",
        gmail_mock.requests()
    );
}

// ---------------------------------------------------------------------------
// AC-021 : compte qui exige une reconnexion → aucun appel Gmail, quel que
// soit le mock démarré. Même preuve exécutable que
// `tests/simulation.rs::refresh_invalid_grant_marque_needs_reconnect_avant_tout_appel_gmail`,
// au niveau de `sync::run_sync_with` cette fois.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn sync_needs_reconnect_aucun_appel_gmail() {
    let (_dir, mut store) = open_store();
    seed_account(&store, "needs_reconnect", Some("peu-importe"));

    let gmail_mock = MockGmailApi::start(gmail_profile());
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();
    let cfg = ClassifierConfig::default();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();

    assert_eq!(outcome.new_count, 0);
    assert_eq!(outcome.account_status, ConnectionStatus::NeedsReconnect);
    assert_eq!(outcome.history_id, "peu-importe");
    assert!(
        gmail_mock.requests().is_empty(),
        "aucun appel Gmail ne doit avoir lieu quand le compte exige une reconnexion : {:?}",
        gmail_mock.requests()
    );
}
