//! LOT-09 — pipeline d'installation 6 étapes contre le mock Ollama LOT-02 :
//! succès, US-01 (8 Go → rien), idempotence, reprise après coupure (US-03),
//! fallback HF, test d'inférence lent, GPU < 95 %, redémarrage moteur.
//! Aucun vrai modèle téléchargé, aucun terminal ouvert.
//!
//! Tests dans `mod install_pipeline` : `cargo test --all-features install_pipeline::`.

#![cfg(feature = "testkit")]

#[allow(dead_code)]
mod support;

mod install_pipeline {
    use std::future::Future;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use locamail_lib::download::{partial_path, state_path, ModelSource, MSG_INTERRUPTED};
    use locamail_lib::engine::OllamaClient;
    use locamail_lib::error::{AppErrorKind, AppResult};
    use locamail_lib::install_pipeline::{
        alias_conforme, get_install_state_at, load_state, run_install, InstallBackend,
        InstallConfig, PersistedModel,
    };
    use locamail_lib::ipc::types::{InstallState, InstallStep, InstallStepStatus, PreflightReport};
    use locamail_lib::model_profile::{select_profile, MODEL_ALIAS, REDUCED_PERF_MARKER};
    use locamail_lib::preflight::{run_preflight_with, SystemProbe};

    use crate::support::http_mock::{HttpMock, MockAction, MockRequest};
    use crate::support::mock_ollama::{
        ChatScenario, MockOllama, PsScenario, PullScenario, FALLBACK_PATH,
    };
    use crate::support::workspace::TestWorkspace;

    const GIB: u64 = 1024 * 1024 * 1024;
    const STEPS: [InstallStep; 6] = [
        InstallStep::Preflight,
        InstallStep::Engine,
        InstallStep::Model,
        InstallStep::Alias,
        InstallStep::InferenceTest,
        InstallStep::Gpu,
    ];

    // --- Préflight simulé (sonde LOT-03 injectée) ------------------------------

    struct FakeMac {
        ram_gb: u64,
    }

    impl SystemProbe for FakeMac {
        fn arch(&self) -> String {
            "aarch64".into()
        }
        fn macos_version(&self) -> Option<String> {
            Some("15.1".into())
        }
        fn memory_bytes(&self) -> Option<u64> {
            Some(self.ram_gb * GIB)
        }
        fn free_disk_bytes(&self, _: &Path) -> Option<u64> {
            Some(200_000_000_000)
        }
        fn filevault_enabled(&self) -> Option<bool> {
            Some(true)
        }
    }

    // --- Backend de test --------------------------------------------------------

    /// `urls[i]` = moteur renvoyé au i-ème démarrage (le dernier se répète).
    struct TestBackend {
        ram_gb: u64,
        dir: PathBuf,
        urls: Vec<String>,
        starts: AtomicU32,
    }

    impl TestBackend {
        fn new(ram_gb: u64, dir: &Path, urls: Vec<String>) -> Self {
            Self {
                ram_gb,
                dir: dir.to_path_buf(),
                urls,
                starts: AtomicU32::new(0),
            }
        }
        fn starts(&self) -> u32 {
            self.starts.load(Ordering::SeqCst)
        }
    }

    impl InstallBackend for TestBackend {
        fn preflight(&self) -> impl Future<Output = AppResult<PreflightReport>> + Send {
            run_preflight_with(
                FakeMac {
                    ram_gb: self.ram_gb,
                },
                self.dir.clone(),
            )
        }
        fn start_engine(&self) -> impl Future<Output = AppResult<OllamaClient>> + Send {
            let n = self.starts.fetch_add(1, Ordering::SeqCst) as usize;
            let url = self.urls[n.min(self.urls.len() - 1)].clone();
            async move { OllamaClient::new(url) }
        }
    }

    // --- Utilitaires --------------------------------------------------------------

    fn mock(pull: PullScenario, size_vram: u64) -> MockOllama {
        MockOllama::start(
            pull,
            ChatScenario::ValidJson,
            PsScenario {
                size: 100,
                size_vram,
            },
        )
    }

    fn source_for(mock: &MockOllama) -> ModelSource {
        ModelSource {
            ollama_model: "hf.co/example/qwen3.5-9b-gguf:Q4_K_M".into(),
            hf_url: format!("{}{}", mock.base_url(), FALLBACK_PATH),
            sha256: mock.fallback_sha256_hex(),
            file_name: "qwen3.5-9b-q4_k_m.gguf".into(),
        }
    }

    fn config(ws: &TestWorkspace, source: Option<ModelSource>) -> InstallConfig {
        let mut cfg = InstallConfig::in_dir(ws.path()).unwrap();
        cfg.source_override = source;
        cfg
    }

    #[derive(Clone, Default)]
    struct Events(Arc<Mutex<Vec<InstallState>>>);

    impl Events {
        fn sink(&self) -> impl Fn(InstallState) + Send + Sync + 'static {
            let inner = Arc::clone(&self.0);
            move |s| inner.lock().unwrap().push(s)
        }
        fn all(&self) -> Vec<InstallState> {
            self.0.lock().unwrap().clone()
        }
        fn of(&self, step: InstallStep) -> Vec<InstallState> {
            self.all().into_iter().filter(|s| s.step == step).collect()
        }
    }

    /// URL d'un port loopback fermé (moteur tombé).
    fn dead_url() -> String {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        format!("http://127.0.0.1:{port}")
    }

    fn assert_six_steps_in_order(events: &[InstallState]) {
        let mut order: Vec<InstallStep> = Vec::new();
        for e in events {
            if order.last() != Some(&e.step) {
                order.push(e.step);
            }
        }
        assert_eq!(order, STEPS.to_vec(), "ordre des étapes");
        for step in STEPS {
            let evs: Vec<_> = events.iter().filter(|e| e.step == step).collect();
            assert!(!evs.is_empty(), "aucun install://progress pour {step:?}");
            let last = evs.last().unwrap();
            assert_eq!(last.status, InstallStepStatus::Done, "{step:?}");
            assert_eq!(last.progress_pct, 100);
        }
    }

    // --- Scénarios ----------------------------------------------------------------

    /// REQ-002 crit. 1 + REQ-005 crit. 1 : 6 étapes visibles, test final JSON valide.
    #[tokio::test]
    async fn succes_six_etapes_profil_16_go() {
        let mock = mock(PullScenario::Success, 100);
        let ws = TestWorkspace::new();
        let backend = TestBackend::new(16, ws.path(), vec![mock.base_url()]);
        let cfg = config(&ws, Some(source_for(&mock)));
        let ev = Events::default();

        let fin = run_install(&backend, &cfg, &ev.sink()).await.unwrap();

        let all = ev.all();
        assert_six_steps_in_order(&all);
        for step in STEPS {
            assert!(
                ev.of(step)
                    .iter()
                    .any(|s| s.status == InstallStepStatus::Running),
                "{step:?} doit passer par running"
            );
        }
        assert_eq!(fin.step, InstallStep::Gpu);
        assert_eq!(fin.status, InstallStepStatus::Done);
        assert!(!fin.message.contains(REDUCED_PERF_MARKER));
        // Progression du pull relayée (25/50/75 %).
        assert!(ev
            .of(InstallStep::Model)
            .iter()
            .any(|s| s.progress_pct == 50));
        assert!(ev
            .of(InstallStep::InferenceTest)
            .last()
            .unwrap()
            .message
            .contains("valide"));
        assert!(ev
            .of(InstallStep::Preflight)
            .last()
            .unwrap()
            .message
            .contains("Qwen3.5-9B Q4_K_M"));

        // Profil unique : Q4_K_M / 16 384 ; /api/show conforme (REQ-002 crit. 3).
        let profile = select_profile(16).unwrap();
        assert_eq!((profile.quant, profile.num_ctx), ("Q4_K_M", 16_384));
        let show = OllamaClient::new(mock.base_url())
            .unwrap()
            .show(MODEL_ALIAS)
            .await
            .unwrap();
        assert!(alias_conforme(
            show.template.as_deref(),
            show.parameters.as_deref(),
            &profile
        ));

        let persisted = load_state(&cfg.state_path);
        assert_eq!(persisted.last, fin);
        assert!(matches!(
            persisted.model,
            Some(PersistedModel::Pulled { .. })
        ));
        assert_eq!(get_install_state_at(&cfg.state_path), fin);
    }

    /// US-01 / REQ-001 : Mac 8 Go → blocage chiffré, moteur jamais démarré,
    /// aucun octet téléchargé.
    #[tokio::test]
    async fn mac_8_go_bloque_sans_rien_telecharger() {
        let mock = mock(PullScenario::Success, 100);
        let ws = TestWorkspace::new();
        let backend = TestBackend::new(8, ws.path(), vec![mock.base_url()]);
        let cfg = config(&ws, Some(source_for(&mock)));
        let ev = Events::default();

        let err = run_install(&backend, &cfg, &ev.sink()).await.unwrap_err();
        assert_eq!(err.kind(), AppErrorKind::Preflight);
        let msg = err.to_string();
        assert!(msg.contains("16 Go") && msg.contains("8 Go"), "{msg}");

        assert_eq!(backend.starts(), 0, "le moteur ne doit pas démarrer");
        assert!(!cfg.work_dir.exists(), "aucun téléchargement");
        assert!(ev.all().iter().all(|s| s.step == InstallStep::Preflight));
        let st = get_install_state_at(&cfg.state_path);
        assert_eq!(
            (st.step, st.status),
            (InstallStep::Preflight, InstallStepStatus::Failed)
        );
    }

    /// Relancer après une installation complète ne refait aucune étape lourde.
    #[tokio::test]
    async fn relance_ne_refait_pas_les_etapes_terminees() {
        let mock = mock(PullScenario::Fail, 100);
        let ws = TestWorkspace::new();
        let backend = TestBackend::new(16, ws.path(), vec![mock.base_url()]);
        let cfg = config(&ws, Some(source_for(&mock)));
        run_install(&backend, &cfg, &Events::default().sink())
            .await
            .unwrap();

        // Fallback utilisé : le modèle a été importé via /api/blobs.
        let persisted = load_state(&cfg.state_path);
        assert!(matches!(
            persisted.model,
            Some(PersistedModel::Imported { .. })
        ));

        let ev = Events::default();
        let fin = run_install(&backend, &cfg, &ev.sink()).await.unwrap();
        assert_six_steps_in_order(&ev.all());
        for (step, marker) in [
            (InstallStep::Model, "déjà installé"),
            (InstallStep::Alias, "déjà en place"),
            (InstallStep::InferenceTest, "déjà réussi"),
        ] {
            let evs = ev.of(step);
            assert_eq!(evs.len(), 1, "{step:?} ne doit pas repasser par running");
            assert!(
                evs[0].message.contains(marker),
                "{step:?}: {}",
                evs[0].message
            );
        }
        assert_eq!(ev.of(InstallStep::Gpu).len(), 1);
        assert_eq!(fin, persisted.last);
    }

    /// US-03 / REQ-003 : fallback coupé à 60 %, « relance de l'app » → reprise
    /// à 60 %, SHA256 contrôlé, import, GGUF source supprimé.
    #[tokio::test]
    async fn reprise_apres_coupure_a_60_pourcent_via_fallback() {
        let mock = mock(PullScenario::Fail, 100);
        mock.set_fallback_interrupt_pct(Some(60));
        let ws = TestWorkspace::new();
        let source = source_for(&mock);
        let cfg = config(&ws, Some(source.clone()));

        let backend = TestBackend::new(16, ws.path(), vec![mock.base_url()]);
        let err = run_install(&backend, &cfg, &Events::default().sink())
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), MSG_INTERRUPTED);
        let st = get_install_state_at(&cfg.state_path);
        assert_eq!(
            (st.step, st.status),
            (InstallStep::Model, InstallStepStatus::Failed)
        );
        assert_eq!(st.message, MSG_INTERRUPTED);

        // Relance (nouveau backend, nouvel état relu sur disque).
        mock.set_fallback_interrupt_pct(None);
        let backend = TestBackend::new(16, ws.path(), vec![mock.base_url()]);
        let cfg = config(&ws, Some(source.clone()));
        let ev = Events::default();
        run_install(&backend, &cfg, &ev.sink()).await.unwrap();

        let model = ev.of(InstallStep::Model);
        assert!(model[0].message.contains("Reprise"), "{}", model[0].message);
        let first_pct = model
            .iter()
            .find(|s| s.progress_pct > 0)
            .expect("progression du fallback")
            .progress_pct;
        assert_eq!(first_pct, 60, "la reprise doit repartir de 60 %");
        assert!(model.iter().any(|s| s.message.contains("intégrité")));
        assert!(!partial_path(&cfg.work_dir, &source).exists());
        assert!(!state_path(&cfg.work_dir, &source).exists());
        assert!(matches!(
            load_state(&cfg.state_path).model,
            Some(PersistedModel::Imported { .. })
        ));
    }

    /// REQ-005 crit. 2 : VRAM < 95 % → étape gpu `done` + « performances réduites ».
    #[tokio::test]
    async fn gpu_sous_95_pourcent_avertit_performances_reduites() {
        let mock = mock(PullScenario::Success, 80);
        let ws = TestWorkspace::new();
        let backend = TestBackend::new(16, ws.path(), vec![mock.base_url()]);
        let cfg = config(&ws, Some(source_for(&mock)));

        let fin = run_install(&backend, &cfg, &Events::default().sink())
            .await
            .unwrap();
        assert_eq!(fin.step, InstallStep::Gpu);
        assert_eq!(fin.status, InstallStepStatus::Done);
        assert!(
            fin.message.contains("performances réduites"),
            "{}",
            fin.message
        );
        assert!(fin.message.contains("80 %") && fin.message.contains("plus léger"));
        assert_eq!(get_install_state_at(&cfg.state_path), fin);
    }

    /// Moteur tombé à la première sonde → redémarré, installation complète.
    #[tokio::test]
    async fn redemarrage_du_moteur_puis_succes() {
        let mock = mock(PullScenario::Success, 100);
        let ws = TestWorkspace::new();
        let backend = TestBackend::new(16, ws.path(), vec![dead_url(), mock.base_url()]);
        let cfg = config(&ws, Some(source_for(&mock)));

        let fin = run_install(&backend, &cfg, &Events::default().sink())
            .await
            .unwrap();
        assert_eq!(backend.starts(), 2);
        assert_eq!(fin.status, InstallStepStatus::Done);
    }

    /// Moteur définitivement injoignable → étape engine en échec, message neutre.
    #[tokio::test]
    async fn moteur_injoignable_echoue_a_l_etape_moteur() {
        let ws = TestWorkspace::new();
        let backend = TestBackend::new(16, ws.path(), vec![dead_url()]);
        let cfg = config(&ws, None);

        let err = run_install(&backend, &cfg, &Events::default().sink())
            .await
            .unwrap_err();
        assert_eq!(err.kind(), AppErrorKind::Engine);
        let st = get_install_state_at(&cfg.state_path);
        assert_eq!(
            (st.step, st.status),
            (InstallStep::Engine, InstallStepStatus::Failed)
        );
        assert!(!cfg.work_dir.exists());
    }

    /// Étape 5 : réponse au-delà du délai → « Le modèle répond trop lentement ».
    #[tokio::test]
    async fn test_d_inference_trop_lent() {
        let slow = slow_chat_mock(Duration::from_millis(1500));
        let ws = TestWorkspace::new();
        let backend = TestBackend::new(16, ws.path(), vec![slow.base_url()]);
        let mut cfg = config(&ws, None);
        cfg.inference_timeout = Duration::from_millis(200);

        let err = run_install(&backend, &cfg, &Events::default().sink())
            .await
            .unwrap_err();
        assert_eq!(err.kind(), AppErrorKind::Inference);
        assert!(err.to_string().contains("Le modèle répond trop lentement"));
        let st = get_install_state_at(&cfg.state_path);
        assert_eq!(
            (st.step, st.status),
            (InstallStep::InferenceTest, InstallStepStatus::Failed)
        );
        // Les étapes précédentes restent acquises : pas de nouveau téléchargement.
        let persisted = load_state(&cfg.state_path);
        assert!(persisted.alias_done && persisted.model.is_some());
        assert!(!persisted.inference_done);
    }

    /// Mock Ollama minimal dont `/api/chat` répond après `delay`.
    fn slow_chat_mock(delay: Duration) -> HttpMock {
        HttpMock::start(Arc::new(move |req: &MockRequest| {
            match (req.method.as_str(), req.path.as_str()) {
                ("GET", "/api/version") => MockAction::Json {
                    status: 200,
                    body: serde_json::json!({ "version": "mock" }),
                },
                ("POST", "/api/pull") => MockAction::Raw {
                    status: 200,
                    headers: vec![],
                    body: b"{\"status\":\"success\"}\n".to_vec(),
                },
                ("POST", "/api/create") => MockAction::Json {
                    status: 200,
                    body: serde_json::json!({ "status": "success" }),
                },
                ("POST", "/api/show") => MockAction::Json {
                    status: 200,
                    body: serde_json::json!({
                        "template": "{{ .Prompt }}",
                        "parameters": "num_ctx 16384\ntemperature 0.1",
                    }),
                },
                ("POST", "/api/chat") => {
                    std::thread::sleep(delay);
                    MockAction::Json {
                        status: 200,
                        body: serde_json::json!({
                            "model": "locamail",
                            "message": { "role": "assistant", "content": "{}" },
                            "done": true,
                        }),
                    }
                }
                _ => MockAction::NotFound,
            }
        }))
    }
}
