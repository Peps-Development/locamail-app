//! Verrou d'écriture / simulation obligatoire (REQ-018) — M1. Propriétaire :
//! LOT-23.1.
//!
//! Squelette créé par LOT-22.0 : signatures contractuelles, stubs
//! `NotImplemented` jusqu'à implémentation par LOT-23.1.
//!
//! **Lecture seule stricte maintenue en M1** : `WriteGate.writing_unlocked`
//! enregistre une **intention** explicite de l'utilisateur ; aucune de ces
//! fonctions n'autorise ni n'effectue d'écriture Gmail. L'activation
//! effective des écritures (consentement incrémental) reste M2 (REQ-011).
//!
//! # Machine à états
//! ```text
//! simulation_count < 50 ──(confirm_simulation refusé)──┐
//!        │                                              │
//!        │ simulation_count >= 50                       │
//!        ▼                                              │
//! confirm_simulation() ──► simulation_validated = true ◄┘
//!        │
//!        │ (action explicite de l'utilisateur)
//!        ▼
//! unlock_writing() ──► writing_unlocked = true (intention seulement)
//! ```
//! Invariant maintenu par construction (jamais vérifié a posteriori) :
//! `writing_unlocked == true ⇒ simulation_validated == true ⇒
//! simulation_count >= 50` — `unlock_writing` refuse tant que
//! `simulation_validated == false`, et `simulation_validated` ne peut être
//! positionné que par `confirm_simulation`, qui refuse tant que
//! `simulation_count < 50` ([`crate::simulation::MAX_MESSAGES`]).
//!
//! # Persistance
//! Les deux drapeaux (`simulation_validated`, `writing_unlocked`) vivent dans
//! la table générique `app_setting` (LOT-04/LOT-06 F4), sous les clés
//! [`KEY_SIMULATION_VALIDATED`] / [`KEY_WRITING_UNLOCKED`] — même table et
//! même pattern clé/valeur que
//! [`crate::store::telemetry_setting::SqlCipherTelemetrySettingStore`] :
//! aucune connexion persistante, chaque appel ouvre une connexion SQLCipher
//! éphémère via [`Store::open_with`]/[`Store::open_default`], donc les
//! drapeaux survivent naturellement à une réouverture de la base (même
//! fichier, même clé Trousseau).
//!
//! ## Compteur de simulation (Review M1, H-01)
//! Le nombre de mails simulés **ne doit jamais** être recompté depuis la
//! table `classification` : cette table est aussi alimentée par
//! `sync::persist_new_mail` (synchronisation périodique, REQ-012), avec le
//! même motif d'upsert que la simulation. Recompter `classification` (ancien
//! comportement) permettait donc de valider le verrou d'écriture sans
//! qu'aucune simulation n'ait jamais été lancée par l'utilisateur, en
//! laissant simplement la sync de fond tourner assez longtemps — contraire
//! au critère métier REQ-018 crit. 1 (« l'utilisateur a vu et validé un lot
//! de 50 mails »).
//!
//! Le compteur réel vit sous la clé dédiée [`KEY_SIMULATION_RUN_COUNT`] dans
//! `app_setting` (même table, autre clé) et n'est écrit que par
//! [`record_simulation_run`], appelée **uniquement** par
//! `simulation::run_mini_simulation_with`, à la fin d'un run complet et
//! réussi (jamais par `sync`, jamais en cas d'échec en cours de run — voir
//! le suivi F12 du module `simulation`). [`current_simulation_count`] ne
//! recompte plus rien : il relit cette clé via [`simulation_run_count`].

use rusqlite::OptionalExtension;

use crate::error::{AppError, AppResult};
use crate::ipc::types::WriteGate;
use crate::simulation::MAX_MESSAGES;
use crate::store::Store;

/// Clé `app_setting.key` : simulation de 50 mails validée par l'utilisateur.
const KEY_SIMULATION_VALIDATED: &str = "write.simulation_validated";
/// Clé `app_setting.key` : intention explicite de déverrouillage (M2 seule
/// consomme cette intention pour une écriture Gmail réelle).
const KEY_WRITING_UNLOCKED: &str = "write.unlocked";
/// Clé `app_setting.key` : nombre de mails effectivement classés par la
/// dernière simulation réussie (Review M1, H-01) — jamais par la
/// synchronisation de fond. Voir la doc de module.
const KEY_SIMULATION_RUN_COUNT: &str = "write.simulation_run_count";

fn store_err(msg: &str) -> AppError {
    // Message neutre et fixe, jamais le détail SQL sous-jacent (REQ-029),
    // même convention que `store::telemetry_setting::setting_err`.
    AppError::Store(msg.to_owned())
}

fn bool_str(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// `false` pour toute valeur autre que `"true"` (absente, ou corrompue par
/// une future version) : un drapeau jamais positionné ou illisible est
/// toujours traité comme « non validé »/« non déverrouillé », jamais
/// l'inverse (fail-closed, cohérent avec l'invariant de la machine à états).
fn read_flag(store: &Store, key: &str) -> AppResult<bool> {
    let value: Option<String> = store
        .conn()
        .query_row("SELECT value FROM app_setting WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|_| store_err("Impossible de lire l'état du verrou d'écriture."))?;
    Ok(value.as_deref() == Some("true"))
}

fn write_flag(store: &Store, key: &str, value: bool) -> AppResult<()> {
    store
        .conn()
        .execute(
            "INSERT INTO app_setting (key, value, created_at, updated_at)
             VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%SZ','now'), strftime('%Y-%m-%dT%H:%M:%SZ','now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')",
            rusqlite::params![key, bool_str(value)],
        )
        .map(|_| ())
        .map_err(|_| store_err("Impossible d'enregistrer l'état du verrou d'écriture."))
}

/// Nombre de mails classés par la **dernière simulation réussie** (base
/// locale, aucun appel réseau) — jamais un recompte de `classification`
/// (voir la doc de module, Review M1 H-01).
async fn current_simulation_count() -> AppResult<u32> {
    let store = Store::open_default()?;
    simulation_run_count(&store)
}

/// Lit [`KEY_SIMULATION_RUN_COUNT`] — `0` si jamais écrit ou illisible
/// (fail-closed, cohérent avec [`read_flag`]).
pub(crate) fn simulation_run_count(store: &Store) -> AppResult<u32> {
    let value: Option<String> = store
        .conn()
        .query_row(
            "SELECT value FROM app_setting WHERE key = ?1",
            [KEY_SIMULATION_RUN_COUNT],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| store_err("Impossible de lire le résultat de la dernière simulation."))?;
    Ok(value.and_then(|v| v.parse::<u32>().ok()).unwrap_or(0))
}

/// Enregistre le nombre de mails effectivement classés par la simulation qui
/// vient de se terminer avec succès (Review M1, H-01). Appelée **uniquement**
/// par `simulation::run_mini_simulation_with`, jamais par `sync` — c'est
/// précisément cette séparation qui empêche la synchronisation de fond de
/// faire progresser le verrou d'écriture.
pub(crate) fn record_simulation_run(store: &Store, count: u32) -> AppResult<()> {
    store
        .conn()
        .execute(
            "INSERT INTO app_setting (key, value, created_at, updated_at)
             VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%SZ','now'), strftime('%Y-%m-%dT%H:%M:%SZ','now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')",
            rusqlite::params![KEY_SIMULATION_RUN_COUNT, count.to_string()],
        )
        .map(|_| ())
        .map_err(|_| store_err("Impossible d'enregistrer le résultat de la simulation."))
}

// ---------------------------------------------------------------------------
// Cœur testable (dépendances injectées — pas de Trousseau système en test)
// ---------------------------------------------------------------------------

fn get_write_gate_with(store: &Store, simulation_count: u32) -> AppResult<WriteGate> {
    Ok(WriteGate {
        simulation_count,
        simulation_validated: read_flag(store, KEY_SIMULATION_VALIDATED)?,
        writing_unlocked: read_flag(store, KEY_WRITING_UNLOCKED)?,
    })
}

/// `pub(crate)` (plutôt que privé) uniquement pour permettre à
/// `sync::tests` de prouver, sur le vrai chemin de code, qu'une
/// synchronisation ne peut jamais faire progresser ce compteur (Review M1,
/// H-01) — ne change aucune signature de commande IPC : `confirm_simulation`
/// (ci-dessous) reste la seule entrée appelée par `ipc`.
pub(crate) fn confirm_simulation_with(
    store: &Store,
    simulation_count: u32,
) -> AppResult<WriteGate> {
    if simulation_count < MAX_MESSAGES {
        return Err(AppError::Config(
            "Lancez d'abord la simulation sur 50 mails.".to_owned(),
        ));
    }
    write_flag(store, KEY_SIMULATION_VALIDATED, true)?;
    Ok(WriteGate {
        simulation_count,
        simulation_validated: true,
        writing_unlocked: read_flag(store, KEY_WRITING_UNLOCKED)?,
    })
}

fn unlock_writing_with(store: &Store, simulation_count: u32) -> AppResult<WriteGate> {
    if !read_flag(store, KEY_SIMULATION_VALIDATED)? {
        return Err(AppError::Config(
            "Validez d'abord la simulation (confirm_simulation) avant de déverrouiller \
             l'écriture."
                .to_owned(),
        ));
    }
    // M1 : seule l'intention est enregistrée. Aucun appel réseau, aucune
    // demande de scope supplémentaire — l'activation effective de l'écriture
    // (second consentement incrémental, REQ-011) reste M2.
    write_flag(store, KEY_WRITING_UNLOCKED, true)?;
    Ok(WriteGate {
        simulation_count,
        simulation_validated: true,
        writing_unlocked: true,
    })
}

// ---------------------------------------------------------------------------
// Contrat LOT-22.0 (appelé par `ipc`)
// ---------------------------------------------------------------------------

/// État courant du verrou (nombre de mails simulés, simulation validée,
/// intention de déverrouillage).
pub async fn get_write_gate() -> AppResult<WriteGate> {
    let simulation_count = current_simulation_count().await?;
    let store = Store::open_default()?;
    get_write_gate_with(&store, simulation_count)
}

/// Comptabilise une simulation de 50 mails validée par l'utilisateur
/// (condition d'activation du verrou, REQ-018 crit. 1). Refuse tant que
/// moins de [`MAX_MESSAGES`] mails n'ont été classés.
pub async fn confirm_simulation() -> AppResult<WriteGate> {
    let simulation_count = current_simulation_count().await?;
    let store = Store::open_default()?;
    confirm_simulation_with(&store, simulation_count)
}

/// Enregistre l'intention explicite de l'utilisateur de lever le verrou.
/// N'ouvre jamais d'écriture Gmail en M1 (REQ-011, M2) : aucun appel réseau,
/// aucun scope supplémentaire demandé. Refuse tant que la simulation n'a pas
/// été validée par [`confirm_simulation`].
pub async fn unlock_writing() -> AppResult<WriteGate> {
    let simulation_count = current_simulation_count().await?;
    let store = Store::open_default()?;
    unlock_writing_with(&store, simulation_count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::MemorySecretStore;
    use tempfile::TempDir;

    fn open_test_store() -> (TempDir, Store) {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("locamail-test.db");
        let secrets = MemorySecretStore::new();
        let store = Store::open_with(&db_path, &secrets).unwrap();
        (dir, store)
    }

    #[test]
    fn confirm_simulation_echoue_sous_50() {
        let (_dir, store) = open_test_store();
        let err = confirm_simulation_with(&store, 49).unwrap_err();
        assert!(matches!(err, AppError::Config(_)));
        assert!(err.to_string().contains("simulation sur 50 mails"));
        // Aucune mutation en cas de refus : l'état reste non validé.
        assert!(!read_flag(&store, KEY_SIMULATION_VALIDATED).unwrap());
    }

    #[test]
    fn confirm_simulation_reussit_a_50() {
        let (_dir, store) = open_test_store();
        let gate = confirm_simulation_with(&store, 50).unwrap();
        assert_eq!(gate.simulation_count, 50);
        assert!(gate.simulation_validated);
        assert!(!gate.writing_unlocked);
    }

    #[test]
    fn confirm_simulation_reussit_au_dela_de_50() {
        let (_dir, store) = open_test_store();
        let gate = confirm_simulation_with(&store, 73).unwrap();
        assert!(gate.simulation_validated);
    }

    #[test]
    fn unlock_writing_echoue_sans_simulation_validee() {
        let (_dir, store) = open_test_store();
        let err = unlock_writing_with(&store, 50).unwrap_err();
        assert!(matches!(err, AppError::Config(_)));
        assert!(!read_flag(&store, KEY_WRITING_UNLOCKED).unwrap());
    }

    #[test]
    fn unlock_writing_reussit_apres_confirm_simulation() {
        let (_dir, store) = open_test_store();
        confirm_simulation_with(&store, 50).unwrap();
        let gate = unlock_writing_with(&store, 50).unwrap();
        assert!(gate.simulation_validated);
        assert!(gate.writing_unlocked);
    }

    #[test]
    fn invariant_deverrouille_implique_valide() {
        let (_dir, store) = open_test_store();
        confirm_simulation_with(&store, 60).unwrap();
        let gate = unlock_writing_with(&store, 60).unwrap();
        assert!(gate.writing_unlocked);
        assert!(gate.simulation_validated);
        assert!(gate.simulation_count >= MAX_MESSAGES);
    }

    #[test]
    fn get_write_gate_reflete_les_deux_drapeaux() {
        let (_dir, store) = open_test_store();
        let initial = get_write_gate_with(&store, 12).unwrap();
        assert_eq!(initial.simulation_count, 12);
        assert!(!initial.simulation_validated);
        assert!(!initial.writing_unlocked);

        confirm_simulation_with(&store, 50).unwrap();
        unlock_writing_with(&store, 50).unwrap();
        let after = get_write_gate_with(&store, 50).unwrap();
        assert!(after.simulation_validated);
        assert!(after.writing_unlocked);
    }

    /// Les drapeaux survivent à une réouverture de la base (persistance
    /// `app_setting`, critère de validation du lot) : une connexion SQLCipher
    /// fraîche sur le même fichier, avec la même clé (même magasin de
    /// secrets), relit ce qu'une connexion précédente a écrit — exactement
    /// la preuve utilisée par `store::telemetry_setting::tests`.
    #[test]
    fn les_drapeaux_survivent_a_une_reouverture_de_la_base() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("locamail-test.db");
        let secrets = MemorySecretStore::new();

        {
            let store = Store::open_with(&db_path, &secrets).unwrap();
            confirm_simulation_with(&store, 50).unwrap();
            unlock_writing_with(&store, 50).unwrap();
        }
        // Nouvelle connexion, même fichier, même magasin de secrets (donc
        // même clé SQLCipher relue) : simule une réouverture de l'app.
        let reopened = Store::open_with(&db_path, &secrets).unwrap();
        assert!(read_flag(&reopened, KEY_SIMULATION_VALIDATED).unwrap());
        assert!(read_flag(&reopened, KEY_WRITING_UNLOCKED).unwrap());
    }
}
