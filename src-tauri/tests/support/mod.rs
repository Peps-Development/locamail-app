//! Modules partagés par les tests d'intégration du harnais (LOT-02).
//! Test-only : jamais liés à la lib normale (`cargo build`), donc libres
//! d'utiliser les dev-dependencies (`reqwest`, `ed25519-dalek`, `tempfile`…).

pub mod fixtures;
pub mod http_mock;
pub mod mock_gmail;
pub mod mock_ollama;
pub mod workspace;
