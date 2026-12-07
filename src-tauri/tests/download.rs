//! LOT-08 — téléchargement du modèle contre le mock Ollama LOT-02 :
//! pull streaming, fallback HF reprenable (`Range`, coupure à 60 %), SHA256
//! obligatoire avant import, import blob (201), suppression du GGUF source.
//!
//! Les tests sont dans `mod download` pour être sélectionnables par
//! `cargo test --all-features download::`.

#![cfg(feature = "testkit")]

#[allow(dead_code)] // support partagé : ce test n'utilise que mock_ollama + workspace.
mod support;

mod download {
    use std::path::Path;

    use locamail_lib::download::{
        download_from_hf, install_model, partial_path, resume_offset, state_path, DownloadPhase,
        DownloadProgress, FallbackDownloader, ModelInstall, ModelSource, MSG_INTERRUPTED,
    };
    use locamail_lib::engine::OllamaClient;
    use locamail_lib::error::{AppError, AppErrorKind};

    use crate::support::mock_ollama::{
        ChatScenario, MockOllama, PsScenario, PullScenario, FALLBACK_PATH,
    };
    use crate::support::workspace::TestWorkspace;

    const PAYLOAD_LEN: u64 = 20_000;

    fn mock(pull: PullScenario) -> MockOllama {
        MockOllama::start(
            pull,
            ChatScenario::ValidJson,
            PsScenario {
                size: 100,
                size_vram: 100,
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

    fn assert_source_removed(dir: &Path, source: &ModelSource) {
        assert!(
            !partial_path(dir, source).exists(),
            "le GGUF source doit être supprimé"
        );
        assert!(!state_path(dir, source).exists(), "l'état de reprise aussi");
    }

    /// REQ-003 crit. 1 : coupure à 60 %, « redémarrage de l'app » (nouveau
    /// client, état relu sur disque) → la reprise repart à 60 %, pas à 0 %.
    #[tokio::test]
    async fn reprise_a_60_pourcent_apres_coupure() {
        let mock = mock(PullScenario::Fail);
        mock.set_fallback_interrupt_pct(Some(60));
        let ws = TestWorkspace::new();
        let dir = ws.path().join("model-dl");
        let source = source_for(&mock);

        let first = FallbackDownloader::new().unwrap();
        let err = first
            .fetch(&source, &dir, &mut |_: &DownloadProgress| {})
            .await
            .expect_err("la coupure doit remonter une erreur");
        assert_eq!(err.kind(), AppErrorKind::Download);
        assert_eq!(err.to_string(), MSG_INTERRUPTED);
        drop(first);

        let expected_offset = PAYLOAD_LEN * 60 / 100;
        assert_eq!(resume_offset(&dir, &source), expected_offset);

        // Nouvelle instance (simule un redémarrage) : curseur relu du disque.
        let second = FallbackDownloader::new().unwrap();
        let mut events: Vec<DownloadProgress> = Vec::new();
        let size = second
            .fetch(&source, &dir, &mut |p: &DownloadProgress| {
                events.push(p.clone())
            })
            .await
            .unwrap();
        assert_eq!(size, PAYLOAD_LEN);
        let first_event = events.first().unwrap();
        assert_eq!(first_event.resumed_from, expected_offset);
        assert_eq!(first_event.completed, expected_offset);
        assert_eq!(first_event.percent(), Some(60), "la reprise part de 60 %");
        assert!(events.iter().all(|p| p.completed >= expected_offset));
        assert_eq!(events.last().unwrap().percent(), Some(100));
        assert_eq!(
            std::fs::read(partial_path(&dir, &source)).unwrap(),
            mock.fallback_payload()
        );
    }

    /// REQ-004 crit. 1 + REQ-003 crit. 2 : pull en échec → fallback HF →
    /// SHA256 validé → blob importé (201) → GGUF source supprimé.
    #[tokio::test]
    async fn echec_pull_bascule_sur_fallback_importe_et_supprime_le_gguf() {
        let mock = mock(PullScenario::Fail);
        let ws = TestWorkspace::new();
        let dir = ws.path().join("model-dl");
        let source = source_for(&mock);
        let client = OllamaClient::new(mock.base_url()).unwrap();
        let fallback = FallbackDownloader::new().unwrap();

        let mut phases = Vec::new();
        let outcome = install_model(&client, &fallback, &source, &dir, &mut |p| {
            if phases.last() != Some(&p.phase) {
                phases.push(p.phase);
            }
        })
        .await
        .unwrap();

        assert_eq!(
            outcome,
            ModelInstall::Imported {
                digest: format!("sha256:{}", mock.fallback_sha256_hex()),
                file_name: source.file_name.clone(),
            }
        );
        assert_eq!(
            phases,
            vec![
                DownloadPhase::Fallback,
                DownloadPhase::Verifying,
                DownloadPhase::Importing
            ]
        );
        assert_source_removed(&dir, &source);
    }

    /// Pipeline complet US-03 : coupure à 60 % pendant le fallback, puis
    /// relance de l'étape → reprise à 60 %, import, nettoyage.
    #[tokio::test]
    async fn relance_de_l_etape_apres_coupure_reprend_et_importe() {
        let mock = mock(PullScenario::Fail);
        mock.set_fallback_interrupt_pct(Some(60));
        let ws = TestWorkspace::new();
        let dir = ws.path().join("model-dl");
        let source = source_for(&mock);
        let client = OllamaClient::new(mock.base_url()).unwrap();
        let fallback = FallbackDownloader::new().unwrap();

        let err = install_model(&client, &fallback, &source, &dir, &mut |_| {})
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), MSG_INTERRUPTED);
        assert!(partial_path(&dir, &source).exists());

        let mut resumed_from = None;
        let outcome = install_model(&client, &fallback, &source, &dir, &mut |p| {
            if p.phase == DownloadPhase::Fallback && resumed_from.is_none() {
                resumed_from = Some(p.resumed_from);
            }
        })
        .await
        .unwrap();
        assert_eq!(resumed_from, Some(PAYLOAD_LEN * 60 / 100));
        assert!(matches!(outcome, ModelInstall::Imported { .. }));
        assert_source_removed(&dir, &source);
    }

    /// REQ-004 crit. 2 : SHA256 non conforme → import refusé, erreur
    /// `AppError::Download` explicite, fichier corrompu supprimé. (Un import
    /// tenté aurait produit une erreur `Engine` : le mock répond 400 sur un
    /// digest faux.)
    #[tokio::test]
    async fn sha256_non_conforme_refuse_l_import() {
        let mock = mock(PullScenario::Fail);
        let ws = TestWorkspace::new();
        let dir = ws.path().join("model-dl");
        let source = ModelSource {
            sha256: "0".repeat(64),
            ..source_for(&mock)
        };
        let client = OllamaClient::new(mock.base_url()).unwrap();
        let fallback = FallbackDownloader::new().unwrap();

        let mut imported = false;
        let err = download_from_hf(&client, &fallback, &source, &dir, &mut |p| {
            imported |= p.phase == DownloadPhase::Importing;
        })
        .await
        .unwrap_err();
        assert!(matches!(err, AppError::Download(_)));
        assert!(err.to_string().contains("SHA256"));
        assert!(err.to_string().contains("import refusé"));
        assert!(!imported, "aucune phase d'import après un SHA256 faux");
        assert_source_removed(&dir, &source);
    }

    /// Voie principale : `POST /api/pull` streaming, progression total/completed,
    /// aucun fallback.
    #[tokio::test]
    async fn pull_reussi_relaye_la_progression_sans_fallback() {
        let mock = mock(PullScenario::Success);
        let ws = TestWorkspace::new();
        let dir = ws.path().join("model-dl");
        let source = source_for(&mock);
        let client = OllamaClient::new(mock.base_url()).unwrap();
        let fallback = FallbackDownloader::new().unwrap();

        let mut events = Vec::new();
        let outcome = install_model(&client, &fallback, &source, &dir, &mut |p| {
            events.push(p.clone())
        })
        .await
        .unwrap();
        assert_eq!(
            outcome,
            ModelInstall::Pulled {
                model: source.ollama_model.clone()
            }
        );
        assert!(!events.is_empty());
        assert!(events
            .iter()
            .all(|p| p.phase == DownloadPhase::OllamaPull && p.total == Some(1_000_000)));
        assert!(!partial_path(&dir, &source).exists());
    }

    /// §6.2 : le fallback refuse toute source hors Hugging Face HTTPS.
    #[tokio::test]
    async fn source_hors_hugging_face_refusee() {
        let ws = TestWorkspace::new();
        let fallback = FallbackDownloader::new().unwrap();
        let source = ModelSource {
            ollama_model: "x".into(),
            hf_url: "https://example.com/model.gguf".into(),
            sha256: "a".repeat(64),
            file_name: "m.gguf".into(),
        };
        let err = fallback
            .fetch(&source, ws.path(), &mut |_| {})
            .await
            .unwrap_err();
        assert_eq!(err.kind(), AppErrorKind::Download);
        assert!(err.to_string().contains("non autorisée"));
    }
}
