//! LOT-07 — moteur Ollama : supervision du processus enfant + client REST,
//! contre le mock Ollama LOT-02 (URL injectée). Le « binaire » lancé est un
//! script `/bin/sh` inoffensif : on teste le lancement, l'environnement, la
//! sonde `/api/version`, les redémarrages (≤ 3) et l'arrêt, sans matériel.
//!
//! Le test `vrai_binaire_*` (`#[ignore]`) démarre le vrai Ollama embarqué
//! (`bash scripts/fetch-ollama.sh` au préalable) :
//! `cargo test --all-features --test engine -- --ignored`.

#![cfg(feature = "testkit")]

#[allow(dead_code)] // support partagé : ce test n'utilise que mock_ollama + workspace.
mod support;

use std::path::PathBuf;
use std::time::Duration;

use locamail_lib::engine::client::{ChatMessage, ChatRequest, CreateRequest};
use locamail_lib::engine::{Engine, EngineConfig, OllamaClient, MAX_RESTARTS};
use locamail_lib::error::AppErrorKind;
use sha2::{Digest, Sha256};

use support::mock_ollama::{ChatScenario, MockOllama, PsScenario, PullScenario};
use support::workspace::TestWorkspace;

fn mock() -> MockOllama {
    MockOllama::start(
        PullScenario::Success,
        ChatScenario::ValidJson,
        PsScenario {
            size: 100,
            size_vram: 100,
        },
    )
}

/// Config lançant `/bin/sh -c <script>` avec un démarrage court.
fn sh_config(ws: &TestWorkspace, script: &str, base_url: Option<String>) -> EngineConfig {
    let mut cfg = EngineConfig::new("/bin/sh", ws.path().join("ollama").join("models"));
    cfg.args = vec!["-c".into(), script.into()];
    cfg.base_url_override = base_url;
    cfg.startup_timeout = Duration::from_millis(600);
    cfg.probe_interval = Duration::from_millis(50);
    cfg
}

/// URL loopback sur laquelle personne n'écoute.
fn dead_url() -> String {
    let port = locamail_lib::engine::process::free_loopback_port().unwrap();
    format!("http://127.0.0.1:{port}")
}

fn pid_alive(pid: u32) -> bool {
    // `kill -0` : le processus existe-t-il encore ?
    std::process::Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[tokio::test]
async fn demarre_sonde_version_et_arrete_proprement() {
    let ws = TestWorkspace::new();
    let mock = mock();
    let script = r#"echo "env OLLAMA_HOST=$OLLAMA_HOST OLLAMA_MODELS=$OLLAMA_MODELS KV=$OLLAMA_KV_CACHE_TYPE FA=$OLLAMA_FLASH_ATTENTION NP=$OLLAMA_NUM_PARALLEL DEBUG=${OLLAMA_DEBUG:-absent}" >&2; exec sleep 60"#;
    let mut engine = Engine::start(sh_config(&ws, script, Some(mock.base_url())))
        .await
        .expect("le moteur démarre");

    assert_eq!(engine.version(), "0.11.11-mock");
    assert_eq!(engine.launches(), 1);
    let port = engine.port().unwrap();
    let pid = engine.pid().unwrap();
    assert!(pid_alive(pid));

    // Laisse le temps au pump de recopier stderr.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let logs = engine.logs().snapshot().join("\n");
    assert!(
        logs.contains(&format!("OLLAMA_HOST=127.0.0.1:{port}")),
        "{logs}"
    );
    assert!(logs.contains("KV=q8_0 FA=1 NP=1"), "{logs}");
    assert!(logs.contains("DEBUG=absent"), "{logs}");
    let models = ws.path().join("ollama").join("models");
    assert!(logs.contains(&format!("OLLAMA_MODELS={}", models.display())));
    assert!(models.is_dir());

    engine.stop().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!pid_alive(pid), "le processus moteur doit être arrêté");
}

#[tokio::test]
async fn variables_ollama_de_l_utilisateur_ne_fuient_pas() {
    // SAFETY-like: variable propre à ce test, lue uniquement par le processus enfant.
    std::env::set_var("OLLAMA_ORIGINS", "*");
    let ws = TestWorkspace::new();
    let mock = mock();
    let script = r#"echo "origins=${OLLAMA_ORIGINS:-absent}" >&2; exec sleep 60"#;
    let mut engine = Engine::start(sh_config(&ws, script, Some(mock.base_url())))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let logs = engine.logs().snapshot().join("\n");
    engine.stop().await;
    assert!(logs.contains("origins=absent"), "{logs}");
}

#[tokio::test]
async fn redemarre_3_fois_puis_erreur_typee_avec_logs() {
    let ws = TestWorkspace::new();
    // Processus vivant mais qui ne répond jamais à /api/version.
    let cfg = sh_config(
        &ws,
        "echo lancement-moteur >&2; exec sleep 60",
        Some(dead_url()),
    );
    let err = Engine::start(cfg)
        .await
        .expect_err("le moteur ne répond pas");

    assert_eq!(err.attempts, 1 + MAX_RESTARTS);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let logs = err.logs.snapshot();
    let text = logs.join("\n");
    assert_eq!(
        logs.iter()
            .filter(|l| l.contains("lancement-moteur"))
            .count(),
        4,
        "{text}"
    );
    assert_eq!(
        logs.iter()
            .filter(|l| l.contains("[supervision] redémarrage"))
            .count(),
        3,
        "{text}"
    );
    assert!(text.contains("échec définitif"));

    // Logs exportables.
    let out = ws.path().join("engine.log");
    err.logs.write_to(&out).unwrap();
    assert!(std::fs::read_to_string(&out)
        .unwrap()
        .contains("lancement-moteur"));

    let app_err: locamail_lib::error::AppError = err.into();
    assert_eq!(app_err.kind(), AppErrorKind::Engine);
}

#[tokio::test]
async fn processus_qui_meurt_au_demarrage_est_relance() {
    let ws = TestWorkspace::new();
    let cfg = sh_config(&ws, "exit 3", Some(dead_url()));
    let err = Engine::start(cfg).await.expect_err("échec");
    assert_eq!(err.attempts, 4);
    assert!(err
        .logs
        .snapshot()
        .iter()
        .any(|l| l.contains("s'est arrêté au démarrage")));
}

#[tokio::test]
async fn binaire_absent_erreur_typee() {
    let ws = TestWorkspace::new();
    let mut cfg = EngineConfig::new(
        PathBuf::from("/nonexistent/ollama"),
        ws.path().join("models"),
    );
    cfg.startup_timeout = Duration::from_millis(100);
    let err = Engine::start(cfg).await.expect_err("binaire absent");
    assert_eq!(err.attempts, 4);
}

#[tokio::test]
async fn ensure_healthy_relance_un_moteur_mort() {
    let ws = TestWorkspace::new();
    let mock = mock();
    let mut engine = Engine::start(sh_config(&ws, "exec sleep 60", Some(mock.base_url())))
        .await
        .unwrap();
    let pid = engine.pid().unwrap();
    std::process::Command::new("/bin/kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    engine.ensure_healthy().await.expect("relance");
    assert_eq!(engine.launches(), 2);
    assert_ne!(engine.pid().unwrap(), pid);
    engine.stop().await;
}

#[tokio::test]
async fn client_rest_contre_le_mock() {
    let mock = mock();
    let client = OllamaClient::new(mock.base_url()).unwrap();

    assert_eq!(client.version().await.unwrap().version, "0.11.11-mock");

    let mut seen = Vec::new();
    client
        .pull("hf.co/org/model:Q4_K_M", |p| seen.push(p.clone()))
        .await
        .unwrap();
    assert_eq!(seen.last().unwrap().status, "success");
    assert!(seen.iter().any(|p| p.percent() == Some(50)));

    let data = b"blob de test".to_vec();
    let digest = format!("sha256:{:x}", Sha256::digest(&data));
    client.push_blob(&digest, data.clone()).await.unwrap();
    let bad = format!("sha256:{}", "0".repeat(64));
    assert!(client.push_blob(&bad, data.clone()).await.is_err());

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model.gguf");
    std::fs::write(&file, &data).unwrap();
    client.push_blob_file(&digest, &file).await.unwrap();

    client
        .create(&CreateRequest {
            model: "locamail".into(),
            files: Some([("model.gguf".to_string(), digest.clone())].into()),
            ..Default::default()
        })
        .await
        .unwrap();

    let show = client.show("locamail").await.unwrap();
    assert!(show.parameters.unwrap().contains("num_ctx 16384"));

    let chat = client
        .chat(&ChatRequest {
            model: "locamail".into(),
            messages: vec![ChatMessage::user("classer")],
            format: Some(serde_json::json!("json")),
            ..Default::default()
        })
        .await
        .unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&chat.message.content).unwrap();
    assert_eq!(parsed["category"], "urgent");

    let ps = client.ps().await.unwrap();
    assert_eq!(ps.models[0].vram_ratio(), 1.0);
}

#[tokio::test]
async fn pull_en_echec_erreur_typee_generique() {
    let mock = MockOllama::start(
        PullScenario::Fail,
        ChatScenario::ValidJson,
        PsScenario {
            size: 1,
            size_vram: 1,
        },
    );
    let client = OllamaClient::new(mock.base_url()).unwrap();
    let err = client.pull("x", |_| {}).await.unwrap_err();
    assert_eq!(err.kind(), AppErrorKind::Engine);
    assert!(err.to_string().contains("HTTP 500"));
    assert!(!err.to_string().contains("manifest"));
}

#[tokio::test]
async fn moteur_injoignable_erreur_typee() {
    let client = OllamaClient::new(dead_url()).unwrap();
    let err = client.version().await.unwrap_err();
    assert_eq!(err.kind(), AppErrorKind::Engine);
}

/// Démarre le VRAI binaire Ollama embarqué et interroge `/api/version`.
/// Prérequis : `bash scripts/fetch-ollama.sh`.
#[tokio::test]
#[ignore = "nécessite le binaire Ollama (scripts/fetch-ollama.sh)"]
async fn vrai_binaire_demarre_en_loopback_et_repond() {
    let bin = locamail_lib::engine::process::resolve_bundled_binary()
        .expect("binaire absent : lancer scripts/fetch-ollama.sh");
    let ws = TestWorkspace::new();
    let mut cfg = EngineConfig::new(bin, ws.path().join("ollama").join("models"));
    cfg.startup_timeout = Duration::from_secs(30);
    let mut engine = Engine::start(cfg).await.unwrap_or_else(|e| {
        panic!("échec : {}", e.logs.snapshot().join("\n"));
    });
    let port = engine.port().unwrap();
    assert_eq!(engine.version(), locamail_lib::engine::pinned_version());
    assert_eq!(
        engine.client().base_url(),
        format!("http://127.0.0.1:{port}")
    );
    assert!(engine.client().ps().await.unwrap().models.is_empty());

    // REQ-027 : écoute loopback uniquement — pas joignable via une IP non-loopback.
    let lsof = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN"])
        .output()
        .unwrap();
    let listen = String::from_utf8_lossy(&lsof.stdout).to_string();
    println!("{listen}");
    assert!(listen.contains(&format!("127.0.0.1:{port}")), "{listen}");
    assert!(!listen.contains(&format!("*:{port}")), "{listen}");

    // Le magasin de modèles ne contient que l'arborescence modèle.
    println!("version réelle : {}", engine.version());
    engine.stop().await;
}
