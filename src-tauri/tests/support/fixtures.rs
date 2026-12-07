//! Chargement des fixtures (mails) depuis `tests/fixtures/`.

use std::fs;
use std::path::PathBuf;

use serde_json::Value;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Charge tous les mails de `tests/fixtures/emails/*.json`, triés par nom de
/// fichier (ordre déterministe).
pub fn load_email_fixtures() -> Vec<Value> {
    let dir = fixtures_dir().join("emails");
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("lecture de {dir:?}: {e}"))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|ext| ext == "json").unwrap_or(false))
        .collect();
    entries.sort();
    entries
        .into_iter()
        .map(|path| {
            let content =
                fs::read_to_string(&path).unwrap_or_else(|e| panic!("lecture de {path:?}: {e}"));
            serde_json::from_str(&content)
                .unwrap_or_else(|e| panic!("JSON invalide dans {path:?}: {e}"))
        })
        .collect()
}
