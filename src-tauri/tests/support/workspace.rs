//! Répertoire de travail isolé pour un test + application de la convention
//! d'injection définie dans `locamail_lib::testkit`.

use std::path::{Path, PathBuf};

use locamail_lib::testkit::{
    DATA_DIR_ENV_VAR, GMAIL_BASE_URL_ENV_VAR, OAUTH_TOKEN_BASE_URL_ENV_VAR, OLLAMA_BASE_URL_ENV_VAR,
};
use tempfile::TempDir;

/// Répertoire temporaire nettoyé à la destruction. Tient lieu de « base
/// SQLCipher temporaire » (LOT-02 plan) tant que LOT-04 (`store`) n'existe pas
/// encore : seul un chemin conventionnel est fourni, aucun fichier chiffré
/// n'est créé ici (ce n'est pas le rôle de ce lot).
pub struct TestWorkspace {
    dir: TempDir,
}

impl TestWorkspace {
    pub fn new() -> Self {
        let dir = TempDir::new().expect("créer un répertoire temporaire de test");
        Self { dir }
    }

    /// Racine du répertoire temporaire (répertoire de données de l'app en mode test).
    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Chemin conventionnel de la base locale de test (LOT-04 choisit
    /// librement son propre nom de fichier ; simple suggestion pour ne pas
    /// bloquer les lots qui veulent un chemin dès maintenant).
    pub fn store_db_path(&self) -> PathBuf {
        self.dir.path().join("locamail-test.db")
    }

    /// Positionne, pour la durée du process de test courant, les variables
    /// d'environnement de la convention d'injection proposée par `testkit`
    /// (voir sa documentation). L'environnement du process étant global, un
    /// test qui appelle ceci doit tourner seul dans son binaire de test ou
    /// protéger l'accès par un mutex partagé si plusieurs tests l'utilisent.
    pub fn apply_env(&self, ollama_base_url: &str, gmail_base_url: &str, oauth_base_url: &str) {
        std::env::set_var(OLLAMA_BASE_URL_ENV_VAR, ollama_base_url);
        std::env::set_var(GMAIL_BASE_URL_ENV_VAR, gmail_base_url);
        std::env::set_var(OAUTH_TOKEN_BASE_URL_ENV_VAR, oauth_base_url);
        std::env::set_var(DATA_DIR_ENV_VAR, self.path());
    }
}

impl Default for TestWorkspace {
    fn default() -> Self {
        Self::new()
    }
}
