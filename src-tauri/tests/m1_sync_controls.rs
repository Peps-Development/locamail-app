//! AC-043 / AC-044 (REQ-023), positif, de bout en bout contre
//! `sync::run_sync_with` — QA, LOT-23.13.
//!
//! `src/sync.rs` documentait ces deux branches comme exercées seulement
//! *négativement* (`controls::is_paused`/`is_excluded` câblés mais jamais
//! déclenchés par un test, faute de `controls` réel au moment de LOT-22.1).
//! `controls.rs` (LOT-23.4) est maintenant fusionné : ce fichier pose l'état
//! réel en base (pause active / expéditeur exclu, via les mêmes tables que
//! `controls::set_pause`/`add_exclusion`) puis lance une vraie passe de
//! `sync` contre le harnais partagé, pour prouver que la garde est
//! effectivement respectée — pas seulement compilée.

#![cfg(feature = "testkit")]

#[allow(dead_code)]
mod support;

use locamail_lib::classify::ClassifierConfig;
use locamail_lib::controls;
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

fn seed_account_without_history(store: &Store) {
    store
        .conn()
        .execute(
            "INSERT INTO account (id, email, status, created_at, updated_at)
             VALUES (1, 'alice@client-dev.example.com', 'connected',
                     '2026-09-25T10:00:00Z', '2026-09-25T10:00:00Z')",
            [],
        )
        .unwrap();
}

/// Même table/clé que `controls::set_pause` (`app_setting`,
/// `controls_paused`) — ce fichier ne peut pas appeler la fonction privée
/// `set_pause_in`, donc il pose l'état par la même primitive SQL que le
/// ferait la commande IPC. `ON CONFLICT` permet de rappeler cette fonction
/// pour basculer l'état (pause puis reprise) dans un même test.
fn seed_pause(store: &Store, paused: bool) {
    store
        .conn()
        .execute(
            "INSERT INTO app_setting (key, value, created_at, updated_at)
             VALUES ('controls_paused', ?1, strftime('%Y-%m-%dT%H:%M:%SZ','now'), strftime('%Y-%m-%dT%H:%M:%SZ','now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            rusqlite::params![if paused { "true" } else { "false" }],
        )
        .unwrap();
}

/// Même table que `controls::add_exclusion` (`exclusion`, normalisée en
/// minuscules/trim par `controls::normalize_value`) — `value` doit déjà être
/// normalisée ici puisque ce fichier ne peut pas appeler la fonction privée.
fn seed_exclusion(store: &Store, value: &str) {
    store
        .conn()
        .execute(
            "INSERT INTO exclusion (account_id, kind, value, created_at)
             VALUES (1, 'sender', ?1, strftime('%Y-%m-%dT%H:%M:%SZ','now'))",
            rusqlite::params![value],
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

/// AC-043 : tri en pause → aucune nouvelle action n'est appliquée. Preuve
/// positive : `controls::set_pause`-équivalent posé à `true` avant la passe,
/// puis `run_sync_with` ne doit classer ni journaliser aucun mail — alors
/// même que `users.messages.list` renvoie le corpus de fixtures complet (24
/// mails, aucun `history_id` connu).
#[tokio::test]
async fn sync_en_pause_ne_classe_et_ne_journalise_aucun_mail_ac043() {
    let (_dir, mut store) = open_store();
    seed_account_without_history(&store);
    seed_pause(&store, true);
    assert!(
        controls::is_paused(&store).unwrap(),
        "précondition : la pause doit être active avant la passe de sync"
    );

    let gmail_mock = MockGmailApi::start(gmail_profile());
    let fixture_count = gmail_mock.email_count();
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();
    let cfg = ClassifierConfig::default();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();

    assert_eq!(
        outcome.new_count, 0,
        "aucun mail ne doit être classé pendant que le tri est en pause"
    );

    assert!(
        gmail_mock
            .requests()
            .iter()
            .all(|(_, p)| !p.starts_with("/gmail/v1/users/me/messages/")),
        "la garde de pause doit couper avant tout `messages.get` (aucun contenu de mail lu \
         inutilement) : {:?}",
        gmail_mock.requests()
    );
    assert!(
        ollama_mock.chat_request_bodies().is_empty(),
        "aucune requête de classification ne doit partir vers le moteur pendant la pause"
    );

    let persisted: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM email_meta", [], |r| r.get(0))
        .unwrap();
    assert_eq!(persisted, 0, "aucun mail ne doit être persisté");

    let journal_entries = journal::list_from(&store).unwrap();
    assert!(
        journal_entries.iter().all(|e| e.action != "classer"),
        "aucune entrée « classer » ne doit apparaître au journal pendant la pause : {journal_entries:?}"
    );
    assert!(
        fixture_count > 0,
        "précondition : le corpus de fixtures ne doit pas être vide"
    );
}

/// AC-044 : un expéditeur exclu n'est pas traité. Preuve positive :
/// l'expéditeur réel de `msg-0001` (fixture) est ajouté à la liste
/// d'exclusion avant la passe ; tous les autres mails du corpus doivent
/// être classés normalement, celui-ci jamais.
#[tokio::test]
async fn sync_expediteur_exclu_n_est_pas_traite_ac044() {
    let (_dir, mut store) = open_store();
    seed_account_without_history(&store);
    // Expéditeur réel de `tests/fixtures/emails/msg-0001.json`
    // (`direction@partenaire-fictif.com`), déjà en minuscules.
    const EXCLUDED_SENDER: &str = "direction@partenaire-fictif.com";
    seed_exclusion(&store, EXCLUDED_SENDER);
    assert!(
        controls::is_excluded(&store, EXCLUDED_SENDER).unwrap(),
        "précondition : l'expéditeur doit être exclu avant la passe de sync"
    );
    assert!(!controls::is_paused(&store).unwrap());

    let gmail_mock = MockGmailApi::start(gmail_profile());
    let fixture_count = gmail_mock.email_count() as u32;
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();
    let cfg = ClassifierConfig::default();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();

    assert_eq!(
        outcome.new_count,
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
        "le mail de l'expéditeur exclu ne doit jamais être persisté/classé"
    );

    let others: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM email_meta", [], |r| r.get(0))
        .unwrap();
    assert_eq!(others as u32, fixture_count - 1);

    let journal_entries = journal::list_from(&store).unwrap();
    let classer_count = journal_entries
        .iter()
        .filter(|e| e.action == "classer")
        .count();
    assert_eq!(
        classer_count as u32,
        fixture_count - 1,
        "le journal doit porter une entrée « classer » par mail effectivement traité, pas pour \
         l'expéditeur exclu"
    );

    assert!(
        gmail_mock.only_reads_received(),
        "le mock Gmail ne doit recevoir que des lectures : {:?}",
        gmail_mock.requests()
    );
}

/// Review M1, H-02 — bout en bout : pendant la pause, `history_id` ne doit
/// pas avancer, sinon les mails reçus pendant la pause deviendraient
/// antérieurs au nouveau point de départ et ne seraient plus jamais renvoyés
/// par `history.list` à la reprise (perte définitive). Ce test pose un
/// `history_id` connu, met en pause, prouve qu'aucun appel Gmail n'a lieu et
/// que `history_id` n'a pas bougé, puis reprend et prouve que le mail
/// « arrivé pendant la pause » est bien classé par la passe suivante.
#[tokio::test]
async fn sync_pause_puis_reprise_classe_les_mails_arrives_pendant_la_pause_h02() {
    let (_dir, mut store) = open_store();
    store
        .conn()
        .execute(
            "INSERT INTO account (id, email, status, history_id, created_at, updated_at)
             VALUES (1, 'alice@client-dev.example.com', 'connected',
                     '80000', '2026-09-25T10:00:00Z', '2026-09-25T10:00:00Z')",
            [],
        )
        .unwrap();
    seed_pause(&store, true);
    assert!(controls::is_paused(&store).unwrap());

    let gmail_mock = MockGmailApi::start(gmail_profile());
    // Un mail « arrive » pendant la pause : configuré côté mock, mais ne
    // doit jamais être consommé tant que le tri est en pause.
    gmail_mock.set_history_page(&["msg-0002"], "80001");
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();
    let cfg = ClassifierConfig::default();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();

    assert_eq!(
        outcome.new_count, 0,
        "rien ne doit être classé pendant la pause"
    );
    assert!(
        gmail_mock.requests().is_empty(),
        "en pause, la passe ne doit même pas contacter Gmail : {:?}",
        gmail_mock.requests()
    );
    let history_during_pause: Option<String> = store
        .conn()
        .query_row("SELECT history_id FROM account WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        history_during_pause,
        Some("80000".to_string()),
        "history_id ne doit pas avancer pendant la pause"
    );

    // Reprise : le tri n'est plus en pause.
    seed_pause(&store, false);
    assert!(!controls::is_paused(&store).unwrap());

    let outcome_resumed =
        run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
            .await
            .unwrap();

    assert_eq!(
        outcome_resumed.new_count, 1,
        "à la reprise, le mail arrivé pendant la pause doit être classé"
    );
    let persisted: i64 = store
        .conn()
        .query_row(
            "SELECT count(*) FROM email_meta WHERE gmail_id = 'msg-0002'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        persisted, 1,
        "le mail arrivé pendant la pause doit être persisté"
    );
    let history_after_resume: Option<String> = store
        .conn()
        .query_row("SELECT history_id FROM account WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(history_after_resume, Some("80001".to_string()));
}
