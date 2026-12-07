//! Contrat partagé du harnais de test — mocks Ollama/Gmail en loopback.
//! Propriétaire : LOT-02.
//!
//! **DEV/TEST ONLY.** Ce module est gated par `#[cfg(any(test, feature =
//! "testkit"))]` : la feature `testkit` n'est jamais activée par défaut, donc
//! en build normal (`cargo build`, `cargo build --release`, `tauri build`),
//! ce module est vide et ne compile aucune ligne de code (cf.
//! `outputs/lots/LOT-01/HANDOFF.md`, risque « testkit compilé en
//! production »). Son contenu est de toute façon std-only et inerte au
//! runtime (constantes + un `TcpListener::bind` jetable) : même activé par
//! erreur, il n'embarque ni serveur ni dépendance de test dans le binaire.
//!
//! ## Pourquoi si peu de code ici (et le reste dans `tests/support/`) ?
//! Constaté empiriquement en écrivant ce lot : Cargo compile la lib deux fois
//! quand des tests d'intégration existent — une fois en mode « test »
//! (`--cfg test`, dev-dependencies disponibles, utilisée pour `cargo test
//! --lib`) et une fois en mode « normal » (sans dev-dependencies), et c'est
//! **cette seconde version** qui est liée par les binaires de `tests/*.rs`
//! ainsi que par le binaire `[[bin]] locamail`. Activer une feature ne change
//! rien à cela : une feature s'applique aux deux builds, mais seule la
//! version « test » a accès aux dev-dependencies. Autrement dit, du code
//! placé ici qui dépendrait d'un dev-dependency (`ed25519-dalek`, `reqwest`,
//! `tempfile`…) ne compilerait tout simplement pas pour les tests
//! d'intégration (`tests/*.rs`) — vérifié : `cargo check --tests --features
//! testkit` échoue avec `unresolved import` dès qu'un tel import apparaît ici.
//!
//! Le vrai moteur de mock HTTP, les scénarios Ollama/Gmail et la signature
//! Ed25519 des fixtures vivent donc entièrement dans `tests/support/`
//! (jamais lié à la lib normale, donc aucune contrainte de ce type) :
//! `tests/support/http_mock.rs`, `mock_ollama.rs`, `mock_gmail.rs`,
//! `tenant_signing.rs`, `workspace.rs`, `fixtures.rs`. Ce module `src/testkit`
//! ne garde que ce qui est (a) utile à la fois à `cargo test --lib` et aux
//! futurs modules domaine (LOT-07 `engine`, LOT-17 `gmail_client`…) sous
//! forme de constantes/fonctions `std`-only, et (b) sans dépendance externe.
//!
//! ## Convention d'injection (à confirmer par les lots consommateurs)
//! Aucun module domaine n'est encore implémenté : rien de réel n'existe
//! aujourd'hui dans lequel « injecter » les URLs de mock. La convention
//! proposée ici — cohérente avec `OLLAMA_HOST` déjà utilisé en production
//! (SPEC §Module 1) — est que les futurs modules lisent une variable
//! d'environnement pour choisir leur base URL en mode test :
//! `tests/support/workspace.rs::TestWorkspace::apply_env` les positionne.
//! **Ceci est une proposition, pas un contrat gelé** : à valider par LOT-07
//! (engine) et LOT-17 (gmail_client) au moment de leur implémentation.

#![cfg(any(test, feature = "testkit"))]

use std::net::TcpListener;

/// Lue (proposition) par le futur `engine` (LOT-07) pour pointer vers le mock
/// Ollama au lieu du vrai `ollama serve`.
pub const OLLAMA_BASE_URL_ENV_VAR: &str = "LOCAMAIL_TEST_OLLAMA_BASE_URL";
/// Idem pour le futur `gmail_client` (LOT-17).
pub const GMAIL_BASE_URL_ENV_VAR: &str = "LOCAMAIL_TEST_GMAIL_BASE_URL";
/// Idem pour le futur `oauth` (LOT-12) — endpoint de token loopback.
pub const OAUTH_TOKEN_BASE_URL_ENV_VAR: &str = "LOCAMAIL_TEST_OAUTH_BASE_URL";
/// Idem pour le futur `store` (LOT-04) — répertoire de données de test.
pub const DATA_DIR_ENV_VAR: &str = "LOCAMAIL_TEST_DATA_DIR";
/// Idem pour `install_ping` (LOT-V2-14) — endpoint de comptage loopback.
pub const INSTALL_PING_BASE_URL_ENV_VAR: &str = "LOCAMAIL_TEST_INSTALL_PING_BASE_URL";

/// Port loopback libre choisi par l'OS (bind puis relâche immédiatement).
/// Pur `std`, sans dépendance — la seule primitive du harnais qui a vraiment
/// besoin d'être compilable aussi bien pour `cargo test --lib` que pour un
/// éventuel usage direct par un module domaine en mode test.
pub fn free_loopback_port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0))
        .expect("port loopback libre")
        .local_addr()
        .expect("adresse locale")
        .port()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_loopback_port_est_reellement_libre_et_reutilisable() {
        // Entre le relâchement et le re-bind, un autre processus peut prendre
        // le port (course inhérente) : on tolère quelques tentatives.
        let rebound = (0..5).find_map(|_| {
            let port = free_loopback_port();
            TcpListener::bind(("127.0.0.1", port))
                .ok()
                .map(|l| (port, l))
        });
        let (port, listener) = rebound.expect("re-bind d'un port libre en 5 tentatives");
        assert_eq!(listener.local_addr().unwrap().port(), port);
    }
}
