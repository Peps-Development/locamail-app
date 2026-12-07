//! AC-024 (REQ-012 crit. 1), positif, au niveau du **harnais partagé**
//! (`support::mock_gmail::MockGmailApi`) — QA, LOT-23.13.
//!
//! `tests/lot_22_1_sync.rs` (LOT-22.1) documente explicitement que le mock
//! partagé ne pouvait pas encore prouver AC-024 positivement : avant ce
//! fichier, seul le mock auto-contenu interne à `src/sync.rs`
//! (`mod tests::SyncMock`) exerçait la branche « historyId connu → seuls
//! les ids postérieurs sont classés ». `MockGmailApi::set_history_page`
//! (ajouté par ce lot) ferme cet écart : la preuve tourne maintenant contre
//! `sync::run_sync_with` exactement comme les autres scénarios LOT-22.1,
//! avec le même harnais que les 17 autres sous-lots M1.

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

fn seed_account(store: &Store, history_id: Option<&str>) {
    store
        .conn()
        .execute(
            "INSERT INTO account (id, email, status, history_id, created_at, updated_at)
             VALUES (1, 'alice@client-dev.example.com', 'connected', ?1,
                     '2026-09-25T10:00:00Z', '2026-09-25T10:00:00Z')",
            rusqlite::params![history_id],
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

/// AC-024 : un `historyId` connu et non expiré → seuls les ids renvoyés par
/// `history.list` (postérieurs à ce point) sont classés, jamais le reste du
/// corpus de fixtures (24 mails). Preuve exécutable supplémentaire,
/// indépendante du `startHistoryId` effectivement transmis par
/// `gmail_client::GmailClient::list_history` (déjà couverte par
/// `gmail_client.rs`, LOT-17) : ici on prouve l'effet de bout en bout sur
/// `sync::run_sync_with` — persistance bornée aux deux ids positifs, aucun
/// listing complet.
#[tokio::test]
async fn sync_ne_classe_que_les_ids_posterieurs_au_history_id_connu_ac024() {
    let (_dir, mut store) = open_store();
    seed_account(&store, Some("90000"));

    let gmail_mock = MockGmailApi::start(gmail_profile());
    gmail_mock.set_history_page(&["msg-0001", "msg-0002"], "90001");
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();
    let cfg = ClassifierConfig::default();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();

    assert!(
        !outcome.resynced_30d,
        "un historyId connu et non expiré ne doit jamais déclencher le repli 30 jours"
    );
    assert_eq!(
        outcome.new_count, 2,
        "seuls les 2 ids renvoyés par history.list doivent être classés, pas les 24 fixtures"
    );
    assert_eq!(outcome.history_id, "90001");
    assert_eq!(outcome.account_status, ConnectionStatus::Connected);

    assert!(
        gmail_mock.only_reads_received(),
        "le mock Gmail ne doit recevoir que des lectures : {:?}",
        gmail_mock.requests()
    );
    assert!(
        gmail_mock
            .requests()
            .iter()
            .all(|(_, p)| !p.starts_with("/gmail/v1/users/me/messages?")
                && p != "/gmail/v1/users/me/messages"),
        "aucun listing complet (messages.list) ne doit être appelé quand l'historique est connu : {:?}",
        gmail_mock.requests()
    );

    let mut persisted: Vec<String> = store
        .conn()
        .prepare("SELECT gmail_id FROM email_meta ORDER BY gmail_id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    persisted.sort();
    assert_eq!(
        persisted,
        vec!["msg-0001".to_string(), "msg-0002".to_string()],
        "seuls les 2 mails postérieurs au historyId doivent être persistés"
    );

    let new_history_id: Option<String> = store
        .conn()
        .query_row("SELECT history_id FROM account WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(new_history_id, Some("90001".to_string()));
}

/// Variante à un seul id ajouté : confirme que le compte ne dépend pas d'un
/// nombre pair de candidats et que `history_id` suit bien la page renvoyée,
/// pas un recalcul côté client.
#[tokio::test]
async fn sync_classe_un_seul_id_posterieur_quand_history_list_n_en_renvoie_qu_un_ac024() {
    let (_dir, mut store) = open_store();
    seed_account(&store, Some("55000"));

    let gmail_mock = MockGmailApi::start(gmail_profile());
    gmail_mock.set_history_page(&["msg-0003"], "55001");
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();
    let cfg = ClassifierConfig::default();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();

    assert_eq!(outcome.new_count, 1);
    assert_eq!(outcome.history_id, "55001");
    assert!(!outcome.resynced_30d);

    let persisted: i64 = store
        .conn()
        .query_row(
            "SELECT count(*) FROM email_meta WHERE gmail_id = 'msg-0003'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(persisted, 1);
}
