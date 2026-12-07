//! LOT-V2-14 — ping d'installation anonyme, opt-in (REQ-040/REQ-042), de
//! bout en bout contre un mock loopback (harnais LOT-02 `HttpMock`) :
//! opt-in désactivé -> rien ; opt-in actif mais installation locale non
//! terminée -> rien ; installation terminée + opt-in -> un seul POST, corps
//! exact `{"v":1}` ; appels répétés -> toujours un seul au total (AC-V2-067,
//! AC-V2-068).
//!
//! Un seul test dans ce binaire (convention du projet, cf.
//! `tests/logging_telemetry.rs`) : ce fichier mute l'état global
//! `logging::telemetry()` (`OnceLock`) et les variables d'environnement
//! `LOCAMAIL_TEST_DATA_DIR`/`LOCAMAIL_TEST_INSTALL_PING_BASE_URL`.

#![cfg(feature = "testkit")]

#[allow(dead_code)]
mod support;

use std::sync::{Arc, Mutex};

use locamail_lib::install_pipeline::{save_state, PersistedInstall, STATE_FILE_NAME};
use locamail_lib::ipc::types::{InstallState, InstallStep, InstallStepStatus};
use locamail_lib::logging;
use locamail_lib::testkit::{DATA_DIR_ENV_VAR, INSTALL_PING_BASE_URL_ENV_VAR};

use support::http_mock::{HttpMock, MockAction, MockRequest};

#[tokio::test]
async fn ping_au_plus_une_fois_selon_opt_in_et_installation_terminee() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var(DATA_DIR_ENV_VAR, dir.path());

    let hits: Arc<Mutex<Vec<MockRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let hits_handler = Arc::clone(&hits);
    let mock = HttpMock::start(Arc::new(move |req: &MockRequest| {
        hits_handler.lock().unwrap().push(req.clone());
        MockAction::Raw {
            status: 204,
            headers: vec![],
            body: vec![],
        }
    }));
    std::env::set_var(INSTALL_PING_BASE_URL_ENV_VAR, mock.base_url());

    // 1. Installation neuve (opt-in désactivé par défaut, aucun état
    //    d'installation persisté) -> aucune tentative réseau (AC-V2-067).
    locamail_lib::install_ping::report_install_ping()
        .await
        .unwrap();
    assert!(hits.lock().unwrap().is_empty(), "rien avant tout opt-in");

    // 2. Opt-in activé, mais installation locale pas encore terminée ->
    //    toujours aucune tentative.
    logging::set_telemetry_setting(true).await.unwrap();
    locamail_lib::install_ping::report_install_ping()
        .await
        .unwrap();
    assert!(
        hits.lock().unwrap().is_empty(),
        "rien avant la fin de l'installation locale"
    );

    // 3. Installation locale terminée (étape GPU faite) + opt-in actif -> un
    //    seul ping, dont le corps ne porte que `{"v":1}` (AC-V2-068).
    let state_path = dir.path().join(STATE_FILE_NAME);
    let gpu_done = InstallState {
        step: InstallStep::Gpu,
        status: InstallStepStatus::Done,
        progress_pct: 100,
        message: "Installation terminée.".into(),
    };
    save_state(
        &state_path,
        &PersistedInstall {
            last: gpu_done,
            ..Default::default()
        },
    )
    .unwrap();

    // Deux appels joints (forme du double montage sous `React.StrictMode`,
    // revue M-02) -> un seul envoi. Non-régression seulement : dans une même
    // tâche, le premier appel pose le marqueur avant que le second ne
    // démarre, ce test ne prouve donc pas `REPORT_LOCK` à lui seul (vérifié
    // par mutation) ; le verrou couvre l'entrelacement réel entre tâches IPC.
    let (a, b) = tokio::join!(
        locamail_lib::install_ping::report_install_ping(),
        locamail_lib::install_ping::report_install_ping()
    );
    a.unwrap();
    b.unwrap();
    let after_first = hits.lock().unwrap().clone();
    assert_eq!(after_first.len(), 1, "un seul ping émis");
    assert_eq!(after_first[0].method, "POST");
    let body: serde_json::Value = serde_json::from_slice(&after_first[0].body).unwrap();
    assert_eq!(body, serde_json::json!({ "v": 1 }));
    assert_eq!(body.as_object().unwrap().len(), 1, "aucun champ de plus");

    // 4. Rejouer (montage répété de l'écran, par ex.) -> toujours un seul
    //    appel réseau au total : le marqueur « déjà envoyé » tient.
    locamail_lib::install_ping::report_install_ping()
        .await
        .unwrap();
    locamail_lib::install_ping::report_install_ping()
        .await
        .unwrap();
    assert_eq!(hits.lock().unwrap().len(), 1, "jamais de second ping");
}
