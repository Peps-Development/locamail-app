//! Désinstallation propre (REQ-006, F13). Propriétaire : LOT-23.7 ; étendue
//! LOT-V2-08 (SPEC-V2 REQ-006, AC-V2-013) à `style_profile`/`draft_record`.
//!
//! Séquence déterministe, chaque étape journalisée (jamais de contenu de
//! mail, cf. `tests/logging_no_mail_content_interpolation.rs`) :
//! 1. Révocation OAuth (best effort, F13) — un échec réseau (hors ligne) est
//!    ignoré, la désinstallation locale continue.
//! 2. Arrêt du moteur (processus Ollama enfant), avant toute suppression de
//!    fichiers modèles.
//! 3. Suppression du dossier des modèles (`OLLAMA_MODELS`, racine
//!    `store::data_dir()?/ollama` — cf. `engine::process::EngineConfig::production`).
//! 4. Suppression de l'état d'installation (F13 : `install-state.json`) et de
//!    ses annexes (réglage télémétrie, agrégats).
//! 5. Purge de la base locale + clé SQLCipher au Trousseau
//!    ([`store::purge_default`]) — seule étape dont l'échec est remonté en
//!    `AppError` claire. Purge aussi, sans jamais solliciter le Trousseau
//!    (donc sans jamais afficher d'invite), le stockage fichier de repli et
//!    son marqueur de bascule s'ils existent sur la machine (LOT-V2-04b :
//!    `oauth::disconnect_gmail` à l'étape 1 et `store::purge_default` ici
//!    résolvent tous deux le même [`store::system_secrets`], qui respecte
//!    déjà le marqueur — Trousseau jamais interrogé une fois la bascule
//!    effectuée). `store::purge_all` supprime le **fichier** de base entier
//!    (pas table par table) : `style_profile` et `draft_record` (SPEC-V2
//!    §7.3) disparaissent donc avec le reste sans code dédié — voir le test
//!    `tests::ac_013_desinstallation_purge_aussi_style_profile_et_draft_record`
//!    qui le prouve explicitement avec une vraie base SQLCipher seedée.
//!
//! Les suppressions de fichiers/dossiers absents sont des no-op (idempotence,
//! critère de validation). Les étapes 1 à 4 sont best effort : une erreur y
//! est journalisée mais ne fait jamais échouer `run()`.
//!
//! [`run`] appelle exclusivement les fonctions publiques du contrat gelé
//! (`oauth::disconnect_gmail`, `engine::stop`, `store::purge_default`,
//! `store::data_dir`) — aucun de ces modules n'est édité par ce lot. La
//! séquence elle-même ([`run_sequence`]) est générique sur les trois étapes
//! best-effort/critique afin que les tests substituent des espions (ordre
//! d'appel, échec réseau simulé) sans jamais démarrer de vrai processus
//! Ollama ni toucher le vrai Trousseau macOS (voir module `tests`).

use std::future::Future;
use std::path::Path;

use crate::engine;
use crate::error::AppResult;
use crate::install_pipeline;
use crate::oauth;
use crate::store;

/// Dossier racine des modèles téléchargés (`OLLAMA_MODELS`), sous
/// `store::data_dir()` — contient `models/` et `home/` (cf.
/// `engine::process::EngineConfig::production`).
const MODELS_ROOT_DIR: &str = "ollama";
/// Réglage télémétrie (F13), sous `store::data_dir()`.
const PREFS_FILE: &str = "preferences.json";
/// Répertoire des agrégats télémétrie (F13), sous `store::data_dir()`.
const TELEMETRY_DIR: &str = "telemetry";

/// Désinstalle proprement l'application (REQ-006) : révoque l'accès OAuth en
/// best effort (F13), arrête le moteur, supprime le dossier des modèles et
/// l'état d'installation (F13), puis purge la base locale et le Trousseau.
/// Idempotent : un second appel sur un système déjà désinstallé renvoie
/// `Ok(())` sans erreur.
pub async fn run() -> AppResult<()> {
    let data_dir = store::data_dir()?;
    run_sequence(
        oauth::disconnect_gmail,
        engine::stop,
        store::purge_default,
        &data_dir,
    )
    .await
}

/// Séquence réelle de désinstallation, générique sur les trois étapes
/// injectables : `disconnect_oauth` (best effort), `stop_engine` (avant toute
/// suppression de fichiers modèles) et `purge_store` (seule étape dont
/// l'échec est remonté). `data_dir` est passé en paramètre plutôt que recalculé
/// via `store::data_dir()` pour que les tests pointent vers un répertoire
/// temporaire sans jamais lire/positionner de variable d'environnement
/// globale (cf. `tests::` ci-dessous).
async fn run_sequence<DFut, SFut>(
    disconnect_oauth: impl FnOnce() -> DFut,
    stop_engine: impl FnOnce() -> SFut,
    purge_store: impl FnOnce() -> AppResult<()>,
    data_dir: &Path,
) -> AppResult<()>
where
    DFut: Future<Output = AppResult<()>>,
    SFut: Future<Output = ()>,
{
    // 1. Révocation OAuth (best effort, F13) : un échec réseau (hors ligne)
    //    est ignoré, la désinstallation locale continue.
    match disconnect_oauth().await {
        Ok(()) => tracing::info!(target: "uninstall", "accès Gmail révoqué"),
        Err(e) => tracing::warn!(
            target: "uninstall",
            kind = ?e.kind(),
            "révocation OAuth best effort échouée (hors ligne ?), désinstallation locale poursuivie"
        ),
    }

    // 2. Arrêt du moteur (processus Ollama enfant), avant toute suppression
    //    de fichiers modèles (critère de validation : ordre d'appel).
    stop_engine().await;
    tracing::info!(target: "uninstall", "moteur d'inférence arrêté");

    // 3. Suppression du dossier des modèles (no-op si absent, best effort).
    remove_dir_best_effort(&data_dir.join(MODELS_ROOT_DIR));
    tracing::info!(target: "uninstall", "dossier des modèles supprimé");

    // 4. Suppression de l'état d'installation (F13) et de ses annexes
    //    (no-op si absentes, best effort).
    remove_file_best_effort(&data_dir.join(install_pipeline::STATE_FILE_NAME));
    remove_file_best_effort(&data_dir.join(PREFS_FILE));
    remove_dir_best_effort(&data_dir.join(TELEMETRY_DIR));
    tracing::info!(target: "uninstall", "état d'installation supprimé");

    // 5. Purge base + Trousseau — seule étape dont l'échec est remonté.
    purge_store()?;
    tracing::info!(target: "uninstall", "base locale et Trousseau purgés");

    Ok(())
}

/// Supprime un fichier best effort : absent = no-op, toute autre erreur est
/// journalisée mais n'interrompt jamais la séquence (REQ-006).
fn remove_file_best_effort(path: &Path) {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!(
            target: "uninstall",
            kind = ?e.kind(),
            "suppression de fichier best effort échouée"
        ),
    }
}

/// Supprime un dossier (récursif) best effort : absent = no-op, toute autre
/// erreur est journalisée mais n'interrompt jamais la séquence (REQ-006).
fn remove_dir_best_effort(path: &Path) {
    match std::fs::remove_dir_all(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!(
            target: "uninstall",
            kind = ?e.kind(),
            "suppression de dossier best effort échouée"
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use tempfile::TempDir;

    use super::*;
    use crate::error::AppError;
    use crate::keychain::{self, MemorySecretStore};
    use crate::store::Store;

    /// Espion OAuth qui réussit immédiatement (chemin nominal).
    async fn disconnect_ok() -> AppResult<()> {
        Ok(())
    }

    /// Espion OAuth qui échoue comme si le réseau était hors ligne (F13) :
    /// jamais de vrai appel réseau ni de vrai Trousseau ici.
    async fn disconnect_offline() -> AppResult<()> {
        Err(AppError::OAuth("Impossible de joindre Google.".into()))
    }

    /// Espion moteur qui ne démarre jamais de vrai processus Ollama : il se
    /// contente d'enregistrer qu'il a été appelé.
    fn stop_spy(
        called: Arc<AtomicBool>,
    ) -> impl FnOnce() -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> {
        move || {
            Box::pin(async move {
                called.store(true, Ordering::SeqCst);
            })
        }
    }

    /// Prépare un répertoire de données temporaire avec un dossier de
    /// modèles, un état d'installation et ses annexes, une « base » fictive
    /// et une clé de Trousseau en mémoire ([`MemorySecretStore`], jamais le
    /// vrai Trousseau macOS).
    struct Fixture {
        _dir: TempDir,
        data_dir: std::path::PathBuf,
        db_path: std::path::PathBuf,
        secrets: MemorySecretStore,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = TempDir::new().expect("tmpdir");
            let data_dir = dir.path().to_path_buf();
            std::fs::create_dir_all(data_dir.join(MODELS_ROOT_DIR).join("models")).unwrap();
            std::fs::create_dir_all(data_dir.join(MODELS_ROOT_DIR).join("home")).unwrap();
            std::fs::write(
                data_dir.join(MODELS_ROOT_DIR).join("models").join("m.gguf"),
                b"x",
            )
            .unwrap();
            std::fs::write(
                data_dir.join(install_pipeline::STATE_FILE_NAME),
                b"{\"step\":\"done\"}",
            )
            .unwrap();
            std::fs::write(data_dir.join(PREFS_FILE), b"{\"telemetry_enabled\":false}").unwrap();
            std::fs::create_dir_all(data_dir.join(TELEMETRY_DIR)).unwrap();
            std::fs::write(data_dir.join(TELEMETRY_DIR).join("metrics.jsonl"), b"{}").unwrap();

            let db_path = data_dir.join("locamail.db");
            std::fs::write(&db_path, b"base fictive, pas de vrai SQLCipher ici").unwrap();

            let secrets = MemorySecretStore::new();
            keychain::get_or_create_db_key_in(&secrets).unwrap();
            assert!(
                !secrets.is_empty(),
                "clé de test créée au Trousseau mémoire"
            );

            Self {
                _dir: dir,
                data_dir,
                db_path,
                secrets,
            }
        }

        fn all_local_data_absent(&self) -> bool {
            !self.data_dir.join(MODELS_ROOT_DIR).exists()
                && !self
                    .data_dir
                    .join(install_pipeline::STATE_FILE_NAME)
                    .exists()
                && !self.data_dir.join(PREFS_FILE).exists()
                && !self.data_dir.join(TELEMETRY_DIR).exists()
                && !self.db_path.exists()
                && self.secrets.is_empty()
        }
    }

    #[tokio::test]
    async fn ac_013_desinstallation_complete_locale_et_trousseau() {
        let fx = Fixture::new();
        let called = Arc::new(AtomicBool::new(false));
        let stop = stop_spy(called.clone());

        let result = run_sequence(
            disconnect_ok,
            stop,
            || store::purge_all(&fx.db_path, &fx.secrets),
            &fx.data_dir,
        )
        .await;

        assert!(result.is_ok());
        assert!(
            called.load(Ordering::SeqCst),
            "engine::stop() doit être appelé"
        );
        assert!(
            fx.all_local_data_absent(),
            "base, dossier modèles, état d'installation et clé Trousseau doivent avoir disparu"
        );
    }

    /// AC-V2-013 (REQ-006 étendu, LOT-V2-08) : au-delà des garanties V1
    /// (base, Trousseau, dossier modèles, état d'installation — vérifiées
    /// avec un fichier de base fictif par [`Fixture`] ci-dessus), la
    /// désinstallation ne laisse subsister aucune ligne `style_profile` ni
    /// `draft_record`. `store::purge_all` supprime le fichier de base
    /// entier (pas table par table) : ce test le prouve explicitement avec
    /// une vraie base SQLCipher seedée, plutôt que de se fier à l'absence
    /// générique du fichier.
    #[tokio::test]
    async fn ac_013_desinstallation_purge_aussi_style_profile_et_draft_record() {
        let dir = TempDir::new().expect("tmpdir");
        let data_dir = dir.path().to_path_buf();
        let db_path = data_dir.join(store::DB_FILE_NAME);
        let secrets = MemorySecretStore::new();

        {
            let real_store = Store::open_with(&db_path, &secrets).expect("store de test");
            real_store
                .conn()
                .execute_batch(
                    "INSERT INTO account (id, email, status, created_at, updated_at)
                       VALUES (1, 'a@example.com', 'connected', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                     INSERT INTO email_meta (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
                       VALUES (1, 1, 'g1', 'x@y.fr', 'Objet de test', '2026-01-01T09:00:00Z', 10, '2026-01-01T10:00:00Z');
                     INSERT INTO style_profile (id, account_id, tone, created_at, updated_at)
                       VALUES (1, 1, 'formel', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                     INSERT INTO draft_record (id, email_meta_id, draft_text, status, created_at, updated_at)
                       VALUES (1, 1, 'Bonjour, voici le brouillon de test.', 'created', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');",
                )
                .expect("seed style_profile + draft_record");
        }

        let result = run_sequence(
            disconnect_ok,
            stop_spy(Arc::new(AtomicBool::new(false))),
            || store::purge_all(&db_path, &secrets),
            &data_dir,
        )
        .await;
        assert!(result.is_ok());

        // Réouverture = base neuve et vide (même garantie que pour le reste
        // des tables, cf. `store::tests::purge_complete_supprime_fichier_et_cle`).
        let reopened =
            Store::open_with(&db_path, &secrets).expect("réouverture après désinstallation");
        let style_count: i64 = reopened
            .conn()
            .query_row("SELECT count(*) FROM style_profile", [], |r| r.get(0))
            .unwrap();
        let draft_count: i64 = reopened
            .conn()
            .query_row("SELECT count(*) FROM draft_record", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            style_count, 0,
            "aucun profil de style ne doit subsister après désinstallation"
        );
        assert_eq!(
            draft_count, 0,
            "aucun enregistrement de brouillon ne doit subsister après désinstallation"
        );
    }

    #[tokio::test]
    async fn f13_revocation_oauth_hors_ligne_ninterrompt_pas_la_desinstallation_locale() {
        let fx = Fixture::new();
        let called = Arc::new(AtomicBool::new(false));
        let stop = stop_spy(called.clone());

        // La révocation OAuth échoue comme si le poste était hors ligne :
        // aucun appel réseau ni Trousseau réel n'est fait par cet espion.
        let result = run_sequence(
            disconnect_offline,
            stop,
            || store::purge_all(&fx.db_path, &fx.secrets),
            &fx.data_dir,
        )
        .await;

        assert!(
            result.is_ok(),
            "un échec réseau de la révocation OAuth ne doit jamais bloquer la désinstallation locale"
        );
        assert!(
            fx.all_local_data_absent(),
            "les suppressions locales doivent avoir eu lieu malgré l'échec de révocation OAuth"
        );
    }

    #[tokio::test]
    async fn run_est_idempotent_sur_systeme_deja_desinstalle() {
        let fx = Fixture::new();

        let first = run_sequence(
            disconnect_ok,
            stop_spy(Arc::new(AtomicBool::new(false))),
            || store::purge_all(&fx.db_path, &fx.secrets),
            &fx.data_dir,
        )
        .await;
        assert!(first.is_ok());
        assert!(fx.all_local_data_absent());

        // Second appel sur un système déjà désinstallé : tout est déjà
        // absent (no-op), aucune erreur.
        let second = run_sequence(
            disconnect_ok,
            stop_spy(Arc::new(AtomicBool::new(false))),
            || store::purge_all(&fx.db_path, &fx.secrets),
            &fx.data_dir,
        )
        .await;
        assert!(second.is_ok(), "un second appel doit rester Ok(())");
        assert!(fx.all_local_data_absent());
    }

    #[tokio::test]
    async fn engine_stop_est_invoque_avant_la_suppression_du_dossier_modeles() {
        let fx = Fixture::new();
        let models_dir = fx.data_dir.join(MODELS_ROOT_DIR);
        let seen_before_removal = Arc::new(AtomicBool::new(false));
        let seen_before_removal_clone = seen_before_removal.clone();
        let models_dir_for_spy = models_dir.clone();

        let spy = move || -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> {
            Box::pin(async move {
                // Au moment où le moteur est arrêté, le dossier des modèles
                // ne doit pas encore avoir été supprimé (ordre des étapes).
                seen_before_removal_clone.store(models_dir_for_spy.exists(), Ordering::SeqCst);
            })
        };

        let result = run_sequence(
            disconnect_ok,
            spy,
            || store::purge_all(&fx.db_path, &fx.secrets),
            &fx.data_dir,
        )
        .await;

        assert!(result.is_ok());
        assert!(
            seen_before_removal.load(Ordering::SeqCst),
            "le dossier des modèles doit encore exister au moment où engine::stop() est appelé"
        );
        assert!(
            !models_dir.exists(),
            "le dossier des modèles doit être supprimé après"
        );
    }

    #[test]
    fn remove_file_best_effort_est_un_no_op_sur_fichier_absent() {
        let dir = TempDir::new().unwrap();
        // Ne doit pas paniquer ni avoir d'effet observable.
        remove_file_best_effort(&dir.path().join("absent.json"));
    }

    #[test]
    fn remove_dir_best_effort_est_un_no_op_sur_dossier_absent() {
        let dir = TempDir::new().unwrap();
        remove_dir_best_effort(&dir.path().join("absent"));
    }
}
