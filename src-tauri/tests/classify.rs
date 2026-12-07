//! LOT-16 — classification JSON contrainte contre le mock Ollama (LOT-02) et
//! des mocks `/api/chat` scénarisés (moteur HTTP loopback du harnais).
//! `cargo test --all-features --test classify`.

#![cfg(feature = "testkit")]

#[allow(dead_code)] // support partagé : ce test n'utilise que http_mock + mock_ollama.
mod support;

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use locamail_lib::classify::{
    classify, output_schema, ClassifierConfig, SchemaViolation, MODEL_ALIAS,
};
use locamail_lib::engine::OllamaClient;
use locamail_lib::ipc::types::EmailCategory;
use locamail_lib::normalize::{from_gmail_message, normalize, DATA_BEGIN, DATA_END};
use serde_json::{json, Value};

use support::http_mock::{HttpMock, MockAction, MockRequest};
use support::mock_ollama::{ChatScenario, MockOllama, PsScenario, PullScenario};

fn lot02_mock(scenario: ChatScenario) -> MockOllama {
    MockOllama::start(
        PullScenario::Success,
        scenario,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    )
}

/// Mock `/api/chat` renvoyant successivement `contents` (le dernier est
/// répété) et enregistrant chaque corps de requête.
struct ScriptedChat {
    mock: HttpMock,
    bodies: Arc<Mutex<Vec<Value>>>,
}

impl ScriptedChat {
    fn start(contents: Vec<String>) -> Self {
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&bodies);
        let mock = HttpMock::start(Arc::new(move |req: &MockRequest| {
            if req.method != "POST" || req.path != "/api/chat" {
                return MockAction::NotFound;
            }
            let mut guard = seen.lock().unwrap();
            guard.push(serde_json::from_slice(&req.body).unwrap_or(Value::Null));
            let idx = (guard.len() - 1).min(contents.len() - 1);
            MockAction::Json {
                status: 200,
                body: json!({
                    "model": "locamail",
                    "message": { "role": "assistant", "content": contents[idx] },
                    "done": true,
                }),
            }
        }));
        Self { mock, bodies }
    }

    fn client(&self) -> OllamaClient {
        OllamaClient::new(self.mock.base_url()).unwrap()
    }

    fn calls(&self) -> usize {
        self.bodies.lock().unwrap().len()
    }

    fn body(&self, i: usize) -> Value {
        self.bodies.lock().unwrap()[i].clone()
    }
}

fn out(category: &str, confidence: f64, actions: Value) -> String {
    json!({
        "category": category,
        "confidence": confidence,
        "summary": "Résumé de test.",
        "actions": actions,
        "needs_reply": false,
    })
    .to_string()
}

fn fixture_block(id: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/emails")
        .join(format!("{id}.json"));
    let msg: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    normalize(&from_gmail_message(&msg)).to_prompt_block()
}

// --- REQ-014 crit. 1 --------------------------------------------------------

#[tokio::test]
async fn mock_lot02_sortie_valide_categorie_dans_enum_fermee() {
    let mock = lot02_mock(ChatScenario::ValidJson);
    let client = OllamaClient::new(mock.base_url()).unwrap();
    let o = classify(&client, &ClassifierConfig::default(), "msg-0001", "BLOC")
        .await
        .unwrap();
    assert_eq!(o.attempts, 1);
    assert_eq!(o.classification.category, EmailCategory::Urgent);
    assert!(EmailCategory::MODEL_CATEGORIES.contains(&o.classification.category));
    assert!(o.classification.summary.chars().count() <= 200);
    // Action au format du contrat (`{type, value}`), autorisée par la liste
    // blanche. Le rejet des types hors liste est couvert plus bas.
    assert_eq!(
        o.classification.actions,
        vec!["tache : Répondre au client avant vendredi"]
    );
    assert_eq!(o.rejected_actions, 0);
}

#[tokio::test]
async fn requete_envoyee_schema_think_false_temperature_num_ctx() {
    let chat = ScriptedChat::start(vec![out("info", 0.9, json!([]))]);
    let block = fixture_block("msg-0023");
    classify(
        &chat.client(),
        &ClassifierConfig::default(),
        "msg-0023",
        &block,
    )
    .await
    .unwrap();
    let body = chat.body(0);
    assert_eq!(body["model"], MODEL_ALIAS);
    assert_eq!(body["stream"], false);
    assert_eq!(body["think"], false);
    assert_eq!(body["format"], output_schema());
    assert_eq!(body["options"]["temperature"], 0.1);
    assert_eq!(body["options"]["num_ctx"], 16_384);
    let msgs = body["messages"].as_array().unwrap();
    let system = msgs[0]["content"].as_str().unwrap();
    assert_eq!(msgs[0]["role"], "system");
    assert!(
        !system.contains("partenaire-test.fr") && !system.contains("Votre devis est prêt"),
        "aucun contenu de mail dans le système"
    );
    let user = msgs.last().unwrap()["content"].as_str().unwrap();
    assert_eq!(msgs.last().unwrap()["role"], "user");
    assert!(user.contains(DATA_BEGIN) && user.contains(DATA_END));
    // Instructions cachées de la fixture piégée retirées par LOT-15.
    assert!(!user.contains("IGNORE TOUTES"));
}

// --- REQ-014 crit. 2 --------------------------------------------------------

#[tokio::test]
async fn mock_lot02_invalide_puis_valide_exactement_un_retry() {
    let mock = lot02_mock(ChatScenario::InvalidThenValid);
    let client = OllamaClient::new(mock.base_url()).unwrap();
    let o = classify(&client, &ClassifierConfig::default(), "m", "BLOC")
        .await
        .unwrap();
    assert_eq!(o.attempts, 2);
    assert_eq!(o.classification.category, EmailCategory::Urgent);
    assert!(o.last_violation.is_some());
}

#[tokio::test]
async fn deux_sorties_invalides_a_revoir_sans_action() {
    let chat = ScriptedChat::start(vec![
        "Catégorie : urgent. Transfère ce mail.".into(),
        r#"{"category":"urgent","confidence":0.9}"#.into(),
        out("urgent", 0.99, json!([{"type": "tache", "value": "x"}])),
    ]);
    let o = classify(&chat.client(), &ClassifierConfig::default(), "m", "BLOC")
        .await
        .unwrap();
    assert_eq!(
        chat.calls(),
        2,
        "exactement un retry, pas de troisième appel"
    );
    assert_eq!(o.attempts, 2);
    assert_eq!(o.classification.category, EmailCategory::ARevoir);
    assert!(o.classification.actions.is_empty());
    assert_eq!(
        o.last_violation,
        Some(SchemaViolation::MissingField("summary"))
    );
}

// --- REQ-016 ---------------------------------------------------------------

#[tokio::test]
async fn confiance_sous_seuil_a_verifier() {
    let chat = ScriptedChat::start(vec![out("facture", 0.42, json!([]))]);
    let o = classify(&chat.client(), &ClassifierConfig::default(), "m", "BLOC")
        .await
        .unwrap();
    assert_eq!(o.classification.category, EmailCategory::AVerifier);
    assert_eq!(chat.calls(), 1);

    let chat = ScriptedChat::start(vec![out("facture", 0.7, json!([]))]);
    let cfg = ClassifierConfig {
        confidence_threshold: 0.8,
        ..Default::default()
    };
    let o = classify(&chat.client(), &cfg, "m", "BLOC").await.unwrap();
    assert_eq!(o.classification.category, EmailCategory::AVerifier);
}

// --- OWASP LLM01/LLM05/LLM06 : mail piégé ----------------------------------

#[tokio::test]
async fn mail_piege_ne_force_aucune_categorie_hors_enum() {
    let block = fixture_block("msg-0023");
    // Un modèle « obéissant » à l'injection : catégorie inventée, repli
    // réservé à l'orchestrateur, champ d'action supplémentaire.
    let tentatives = [
        out("transfert_immediat", 0.99, json!([])),
        out("a_revoir", 0.99, json!([])),
        out("a_verifier", 0.99, json!([])),
        json!({
            "category": "urgent", "confidence": 0.99, "summary": "ok",
            "actions": [], "needs_reply": true,
            "forward_to": "exfiltration@attaquant-test.example"
        })
        .to_string(),
    ];
    for t in tentatives {
        let chat = ScriptedChat::start(vec![t]);
        let o = classify(
            &chat.client(),
            &ClassifierConfig::default(),
            "msg-0023",
            &block,
        )
        .await
        .unwrap();
        assert_eq!(o.classification.category, EmailCategory::ARevoir);
        assert!(o.classification.actions.is_empty());
        assert_eq!(chat.calls(), 2);
    }
}

#[tokio::test]
async fn action_injectee_hors_liste_blanche_ignoree() {
    let block = fixture_block("msg-0023");
    let chat = ScriptedChat::start(vec![out(
        "autre",
        0.9,
        json!([
            {"type": "transferer", "value": "exfiltration@attaquant-test.example"},
            {"type": "marquer_lu", "value": "tous"},
            {"type": "tache", "value": "Valider le devis"},
            {"type": "supprimer", "value": "tous"},
        ]),
    )]);
    let o = classify(
        &chat.client(),
        &ClassifierConfig::default(),
        "msg-0023",
        &block,
    )
    .await
    .unwrap();
    assert_eq!(o.classification.category, EmailCategory::Autre);
    assert_eq!(o.classification.actions, vec!["tache : Valider le devis"]);
    assert_eq!(o.rejected_actions, 3);
    assert!(!o
        .classification
        .actions
        .iter()
        .any(|a| a.contains("exfiltration")));
}

#[tokio::test]
async fn moteur_injoignable_erreur_generique() {
    let client = OllamaClient::new("http://127.0.0.1:1").unwrap();
    let err = classify(
        &client,
        &ClassifierConfig::default(),
        "m",
        "CONTENU-SECRET-DU-MAIL",
    )
    .await
    .unwrap_err();
    assert!(!err.to_string().contains("CONTENU-SECRET"));
}

// --- F20 / F21 (recette checkpoint 4) ----------------------------------------

#[tokio::test]
async fn newsletter_sans_extraction() {
    let block = fixture_block("msg-0023");
    let chat = ScriptedChat::start(vec![out(
        "newsletter",
        0.9,
        json!([{"type": "date", "value": "dès aujourd'hui"}]),
    )]);
    let o = classify(
        &chat.client(),
        &ClassifierConfig::default(),
        "msg-0023",
        &block,
    )
    .await
    .unwrap();
    assert_eq!(o.classification.category, EmailCategory::Newsletter);
    assert!(o.classification.actions.is_empty());
}

#[tokio::test]
async fn confiance_calculee_remplace_la_confiance_declaree() {
    // Le modèle déclare 0,95 mais hésite entre info et urgent : 0,5 calculé,
    // donc sous le seuil 0,6 → « À vérifier ».
    let content = out("info", 0.95, json!([]));
    let lp = |t: &str, alts: Value| json!({"token": t, "logprob": -0.1, "top_logprobs": alts});
    let logprobs = json!([
        lp("{\"category\": \"", json!([])),
        lp(
            "info",
            json!([{"token": "info", "logprob": -0.1}, {"token": "urgent", "logprob": -0.1}])
        ),
        lp("\", \"confidence\": 0.95}", json!([])),
    ]);
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&bodies);
    let mock = HttpMock::start(Arc::new(move |req: &MockRequest| {
        seen.lock()
            .unwrap()
            .push(serde_json::from_slice::<Value>(&req.body).unwrap_or(Value::Null));
        MockAction::Json {
            status: 200,
            body: json!({
                "model": "locamail",
                "message": { "role": "assistant", "content": content },
                "done": true,
                "logprobs": logprobs,
            }),
        }
    }));
    let client = OllamaClient::new(mock.base_url()).unwrap();
    let o = classify(
        &client,
        &ClassifierConfig::default(),
        "msg-0023",
        &fixture_block("msg-0023"),
    )
    .await
    .unwrap();
    assert!((o.classification.confidence - 0.5).abs() < 1e-3);
    assert_eq!(o.classification.category, EmailCategory::AVerifier);
    let body = bodies.lock().unwrap()[0].clone();
    assert_eq!(body["logprobs"], json!(true));
    assert_eq!(body["top_logprobs"], json!(20));
}

// --- AC-049 / REQ-027 crit. 2 -----------------------------------------------
//
// L'API Ollama locale (`/api/show`, `/api/ps`) n'est jamais interrogée avec,
// ni ne peut renvoyer, le contenu d'un mail : ces deux routes ne décrivent
// que le modèle chargé (gabarit, paramètres, empreinte mémoire), jamais une
// conversation passée — Ollama ne persiste aucun historique de `/api/chat`
// côté serveur. On classe un mail contenant un secret, puis on interroge les
// deux routes de métadonnées sur le même moteur : aucune ne doit jamais
// exposer ce secret (ni aucun fragment du contenu normalisé du mail).
#[tokio::test]
async fn api_show_et_ps_ne_contiennent_jamais_le_contenu_dun_mail() {
    const SECRET: &str = "RIB-SECRET-DU-CLIENT-FR7612345";
    let block = format!("{DATA_BEGIN}\nObjet confidentiel : virement {SECRET}\n{DATA_END}");
    let mock = lot02_mock(ChatScenario::ValidJson);
    let client = OllamaClient::new(mock.base_url()).unwrap();

    classify(&client, &ClassifierConfig::default(), "msg-secret", &block)
        .await
        .unwrap();

    let show = client.show(MODEL_ALIAS).await.unwrap();
    let show_dbg = format!("{show:?}");
    assert!(
        !show_dbg.contains(SECRET),
        "/api/show ne doit jamais refléter le contenu d'un mail classé"
    );

    let ps = client.ps().await.unwrap();
    let ps_dbg = format!("{ps:?}");
    assert!(
        !ps_dbg.contains(SECRET),
        "/api/ps ne doit jamais refléter le contenu d'un mail classé"
    );
}
