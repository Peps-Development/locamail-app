//! Régression (QA, LOT-23.13) : `sync::run_sync_with` et
//! `corrections::correct_classification` consignent au journal
//! l'identifiant **opaque** du mail (`logging::opaque_id`), jamais l'id
//! Gmail brut — contrat documenté par `crate::journal` (« target... jamais
//! sujet/corps/expéditeur en clair... identifiant opaque de mail ») et déjà
//! couvert unitairement pour `journal::record` lui-même
//! (`journal.rs::tests::cible_identifiant_de_mail_est_opaque_jamais_l_id_brut`).
//! Avant le correctif de ce lot, les deux appelants passaient `&gmail_id`
//! brut : ce fichier prouve que l'id Gmail (id de fixture, stable et
//! reconnaissable) n'apparaît plus jamais dans le journal persisté, au
//! niveau de bout en bout (pas seulement de `journal::record` isolé).

#![cfg(feature = "testkit")]

#[allow(dead_code)]
mod support;

use locamail_lib::classify::ClassifierConfig;
use locamail_lib::engine::OllamaClient;
use locamail_lib::gmail_client::GmailClient;
use locamail_lib::journal;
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

fn seed_account(store: &Store, history_id: &str) {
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

/// `sync::run_sync_with` ne doit jamais écrire l'id Gmail brut dans
/// `journal.target` (AC-041, défense en profondeur REQ-029).
#[tokio::test]
async fn sync_journalise_un_id_opaque_jamais_l_id_gmail_brut() {
    const RAW_GMAIL_ID: &str = "msg-0007";

    let (_dir, mut store) = open_store();
    seed_account(&store, "20000");

    let gmail_mock = MockGmailApi::start(gmail_profile());
    gmail_mock.set_history_page(&[RAW_GMAIL_ID], "20001");
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();
    let cfg = ClassifierConfig::default();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();
    assert_eq!(outcome.new_count, 1);

    let entries = journal::list_from(&store).unwrap();
    let classer = entries
        .iter()
        .find(|e| e.action == "classer")
        .expect("une entrée « classer » doit avoir été journalisée");
    assert_ne!(
        classer.target, RAW_GMAIL_ID,
        "le journal ne doit jamais porter l'id Gmail brut"
    );
    assert!(
        !classer.target.contains(RAW_GMAIL_ID),
        "le journal ne doit jamais porter l'id Gmail brut, même en sous-chaîne : {}",
        classer.target
    );
    // Forme attendue : `logging::opaque_id` (`"m-" + 16 hex`).
    assert!(classer.target.starts_with("m-"), "{}", classer.target);
}

// Note (QA, LOT-23.13) : `corrections::correct_classification` applique le
// même correctif (`logging::opaque_id(&gmail_id)` avant `journal::record`,
// voir `src/corrections.rs`) pour une raison symétrique, mais n'a pas
// d'équivalent render-truth exécutable ici : sa seule variante publique
// ouvre `Store::open_default()` (vrai Trousseau macOS, interdit en test) et
// sa variante testable (`correct_classification_with`) n'appelle pas
// `journal::record` (c'est la fonction publique qui l'entoure). Couverture
// par symétrie de code avec `sync` (même motif, même fonction
// `logging::opaque_id`) plutôt que par un test dédié — signalé en ouvert
// dans HANDOFF.md.
