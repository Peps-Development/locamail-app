//! AC-045 (REQ-024) et renforcement d'AC-037 (REQ-019), positif, de bout en
//! bout contre `sync::run_sync_with` — QA, LOT-23.13.
//!
//! `corrections.rs`/`rules.rs` prouvent déjà unitairement que
//! `load_few_shot`/`load_rules` renvoient les bonnes valeurs, et
//! `classify.rs` prouve unitairement que `build_request` les intègre au
//! prompt. Ce fichier ferme la chaîne manquante entre les deux : que
//! `sync::run_sync_with`, avec un `ClassifierConfig` alimenté par ces deux
//! fonctions (exactement comme le fait `sync::run_sync` en production),
//! envoie réellement au moteur d'inférence une requête `/api/chat` dont le
//! corps porte le texte de la règle NL et l'exemple few-shot — capturé côté
//! mock (`MockOllama::chat_request_bodies`, extension du harnais partagé par
//! ce lot), jamais une relecture de `ClassifierConfig` côté test.

#![cfg(feature = "testkit")]

#[allow(dead_code)]
mod support;

use locamail_lib::classify::ClassifierConfig;
use locamail_lib::corrections;
use locamail_lib::engine::OllamaClient;
use locamail_lib::gmail_client::GmailClient;
use locamail_lib::keychain::MemorySecretStore;
use locamail_lib::rules;
use locamail_lib::store::{Store, DB_FILE_NAME};
use locamail_lib::sync::run_sync_with;

use support::mock_gmail::{MockGmailApi, ProfileScenario};
use support::mock_ollama::{ChatScenario, MockOllama, PsScenario, PullScenario};

const RULE_MARKER: &str = "MARQUEUR-REGLE-ECHEANCE-CONTRACTUELLE-XYZ";
const FEW_SHOT_SUBJECT_MARKER: &str = "MARQUEUR-SUJET-FEWSHOT-ABONNEMENT-XYZ";

fn open_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("data").join(DB_FILE_NAME);
    let secrets = MemorySecretStore::new();
    let store = Store::open_with(&path, &secrets).unwrap();
    (dir, store)
}

fn seed_account_with_history(store: &Store, history_id: &str) {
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

/// Même table que `rules::set_rule` (`rule`, clé `account_id = 1`,
/// contrat lu par `rules::load_rules`) — ce fichier ne peut pas appeler la
/// fonction privée `set_rule_in`, donc il pose la ligne par la même
/// primitive SQL, avec la FK `account` requise par le schéma. Suppose
/// `seed_account_with_history` déjà appelée.
fn seed_rule(store: &Store, category: &str, rule_text: &str) {
    store
        .conn()
        .execute_batch(&format!(
            "INSERT INTO rule (id, account_id, category, rule_text, created_at, updated_at)
               VALUES (1, 1, '{category}', '{rule_text}', '2026-10-05T00:00:00Z', '2026-10-05T00:00:00Z');"
        ))
        .unwrap();
}

/// Seed une correction déjà persistée, même forme que
/// `corrections.rs::tests::seed_classified_with_subject` suivie d'un INSERT
/// direct dans `correction` (`correct_classification_with` est privée à
/// `corrections.rs` — ce fichier ne peut pas l'appeler) : le `few_shot_example`
/// porte `FEW_SHOT_SUBJECT_MARKER`, exactement la forme que
/// `corrections::load_few_shot` (pub, lue ci-dessous) renvoie en production.
fn seed_correction_with_subject(store: &Store, subject: &str) {
    store
        .conn()
        .execute_batch(&format!(
            "INSERT INTO email_meta
                 (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
               VALUES (500, 1, 'seed-fewshot-correction', 'ancien-client@fournisseur.fr', '{subject}',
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

/// AC-045 + AC-037 (renforcement) : une règle NL pour `urgent` et un exemple
/// few-shot issu d'une correction réelle sont tous deux présents, au mot
/// près, dans le corps de la requête `/api/chat` réellement envoyée par
/// `sync::run_sync_with` pour classer un nouveau mail — pas seulement
/// chargés en mémoire par `ClassifierConfig`.
#[tokio::test]
async fn sync_envoie_au_moteur_la_regle_nl_et_l_exemple_few_shot_configures() {
    let (_dir, mut store) = open_store();
    seed_account_with_history(&store, "80000");
    seed_rule(&store, "urgent", RULE_MARKER);
    seed_correction_with_subject(&store, FEW_SHOT_SUBJECT_MARKER);

    // Reconstruit `ClassifierConfig` exactement comme `sync::run_sync`
    // (production) le fait : `rules::load_rules` + `corrections::load_few_shot`
    // sur le même `Store` déjà ouvert.
    let cfg = ClassifierConfig {
        user_rules: rules::load_rules(&store).unwrap(),
        few_shot: corrections::load_few_shot(&store).unwrap(),
        ..ClassifierConfig::default()
    };
    assert_eq!(cfg.user_rules.len(), 1, "précondition : une règle chargée");
    assert_eq!(
        cfg.few_shot.len(),
        1,
        "précondition : un exemple few-shot chargé"
    );

    let gmail_mock = MockGmailApi::start(gmail_profile());
    // Un seul nouveau mail à classer (history.list positif, AC-024) : un
    // seul appel `/api/chat` à inspecter, sans ambiguïté sur le corps capturé.
    gmail_mock.set_history_page(&["msg-0006"], "80001");
    let gmail = GmailClient::new(gmail_mock.base_url()).unwrap();

    let ollama_mock = start_ollama();
    let ollama = OllamaClient::new(ollama_mock.base_url()).unwrap();

    let outcome = run_sync_with("token-de-test", &gmail, &ollama, &cfg, &mut store, &|_| ())
        .await
        .unwrap();
    assert_eq!(outcome.new_count, 1);

    let bodies = ollama_mock.chat_request_bodies();
    assert_eq!(
        bodies.len(),
        1,
        "un seul nouveau mail candidat ⇒ un seul appel /api/chat"
    );
    assert!(
        bodies[0].contains(RULE_MARKER),
        "le corps envoyé au moteur doit porter le texte de la règle NL configurée : {}",
        bodies[0]
    );
    assert!(
        bodies[0].contains(FEW_SHOT_SUBJECT_MARKER),
        "le corps envoyé au moteur doit porter l'exemple few-shot issu de la correction : {}",
        bodies[0]
    );
}
