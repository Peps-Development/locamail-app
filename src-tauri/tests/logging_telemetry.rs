//! LOT-06 / REQ-029 crit. 2 : réglage télémétrie désactivé par défaut, opt-in
//! explicite et persistant (consentement au comptage d'installation depuis
//! LOT-V2-24) ; `export_logs` renvoie un chemin absolu.
//!
//! Un seul test par binaire pour l'API globale (état `OnceLock` + variable
//! d'environnement du dossier de données).

use locamail_lib::logging::{PrefsFileStore, Telemetry};
// F14 : `locamail_lib::testkit` n'existe (hors `cargo test --lib`) que sous la
// feature `testkit` (cf. `src/testkit/mod.rs`) — ce binaire d'intégration est
// compilé sans `--cfg test`. Seul `api_ipc_globale` ci-dessous en a besoin
// (redirection de `LOCAMAIL_TEST_DATA_DIR`) ; cet import, ainsi que `self`
// (module `logging::`) et `std::path::Path` qui ne servent qu'à ce test,
// sont donc locaux à la fonction et gated avec elle, pour que `cargo test`
// (sans feature) continue de compiler et d'exécuter les deux autres tests de
// ce fichier, qui ne dépendent pas du harnais `testkit`. `cargo test
// --features testkit` exécute toujours les trois.

#[test]
fn telemetrie_par_defaut_desactivee_puis_opt_in_persiste() {
    let dir = tempfile::tempdir().unwrap();
    let t = Telemetry::new(Box::new(PrefsFileStore::new(
        dir.path().join("preferences.json"),
    )));
    assert!(!t.is_enabled(), "désactivée sur installation neuve");

    t.set_enabled(true).unwrap();
    assert!(t.is_enabled());

    // Persistance : une nouvelle instance relit le réglage.
    let t2 = Telemetry::new(Box::new(PrefsFileStore::new(
        dir.path().join("preferences.json"),
    )));
    assert!(t2.is_enabled());

    t.set_enabled(false).unwrap();
    assert!(!t.is_enabled());
}

#[test]
fn prefs_corrompues_valent_desactive() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    std::fs::write(&path, "{pas du json").unwrap();
    let t = Telemetry::new(Box::new(PrefsFileStore::new(&path)));
    assert!(!t.is_enabled());
}

#[cfg(feature = "testkit")]
#[tokio::test]
async fn api_ipc_globale() {
    use locamail_lib::logging;
    use locamail_lib::testkit::DATA_DIR_ENV_VAR as DATA_DIR_ENV;
    use std::path::Path;

    let dir = tempfile::tempdir().unwrap();
    std::env::set_var(DATA_DIR_ENV, dir.path());

    assert!(!logging::get_telemetry_setting().await.unwrap());

    logging::set_telemetry_setting(true).await.unwrap();
    assert!(logging::get_telemetry_setting().await.unwrap());
    let prefs = std::fs::read_to_string(dir.path().join("preferences.json")).unwrap();
    assert!(prefs.contains("\"telemetry_enabled\": true"));
    // LOT-V2-24 : plus aucun compteur d'usage local n'est écrit.
    assert!(!dir.path().join("telemetry").exists());
    logging::set_telemetry_setting(false).await.unwrap();

    tracing::warn!(subject = "Objet ultra confidentiel", "test export global");
    let exported = logging::export_logs().await.unwrap();
    let path = Path::new(&exported);
    assert!(path.is_absolute());
    let canonical_dir = std::fs::canonicalize(dir.path()).unwrap();
    assert!(path.starts_with(&canonical_dir));
    let content = std::fs::read_to_string(path).unwrap();
    assert!(content.contains("test export global"));
    assert!(content.contains("réglage télémétrie modifié"));
    assert!(!content.contains("Objet ultra confidentiel"));
}
