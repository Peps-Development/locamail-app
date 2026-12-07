//! Pause globale + liste d'exclusion (expéditeur, libellé, dossier — REQ-023)
//! — M1. Propriétaire : LOT-23.4.
//!
//! # Conception
//!
//! - **Pause** (`app_setting`, clé [`PAUSE_SETTING_KEY`]) : un booléen
//!   persisté, même table/convention que le réglage télémétrie
//!   ([`crate::store::telemetry_setting`]). [`is_paused`] est la garde lue
//!   par `sync` (LOT-22.1) avant toute nouvelle classification (AC-043).
//! - **Exclusion** (table `exclusion`, LOT-04) : une ligne par expéditeur,
//!   libellé ou dossier soustrait au tri interne. [`is_excluded`] est la
//!   garde lue par `sync` pour un expéditeur (AC-044). Les libellés/dossiers
//!   restent des métadonnées lues en lecture seule en M1 (pas encore de
//!   garde consommée pour ces deux natures).
//! - **Compte unique** : comme `simulation.rs`/`oauth/mod.rs`, l'application
//!   gère un seul compte Gmail en M1/M0 ([`SINGLE_ACCOUNT_ID`] = 1.
//! - **Normalisation** : une valeur d'exclusion est comparée après
//!   `trim()` + minuscules, pour qu'un expéditeur `Promo@X.fr` et
//!   `promo@x.fr` désignent la même entrée (AC-044). La contrainte
//!   `UNIQUE(account_id, kind, value)` de la table `exclusion` rend un double
//!   ajout idempotent (une seule ligne), jamais une erreur.
//! - **Journal** ([`crate::journal::record`]) : chaque changement de pause ou
//!   d'exclusion est consigné. Le `target` consigné est toujours la *nature*
//!   de l'entrée (`"global"` pour la pause, `kind` — `sender`/`label`/
//!   `folder` — pour une exclusion), **jamais** la valeur elle-même : un
//!   expéditeur exclu est une donnée personnelle, qui ne doit jamais être
//!   écrite dans le journal (ni dans aucun journal applicatif/log).
//! - **Aucune connexion persistante** : chaque appel IPC ouvre sa propre
//!   connexion SQLCipher via [`Store::open_default`], comme
//!   `gdpr.rs`/`telemetry_setting.rs`. [`is_paused`]/[`is_excluded`]
//!   reçoivent en revanche un [`Store`] déjà ouvert : signature contractuelle
//!   (LOT-22.0) destinée à `sync` (LOT-22.1), qui possède déjà sa connexion.
//!
//! **Hors périmètre connu (signalé, non résolu ici)** : [`crate::journal`]
//! (propriété LOT-23.3) n'a, au moment de ce lot, qu'un corps stub
//! (`record` = no-op, `list` = `NotImplemented`). Les appels à
//! `journal::record` ci-dessous respectent la signature contractuelle et
//! produiront de vraies entrées une fois LOT-23.3 fusionné ; en isolation,
//! ils ne persistent rien. Le critère de validation du lot « chaque
//! changement produit une entrée journal (vérifié via `journal::list`) »
//! n'est donc testable de bout en bout qu'après fusion des deux lots — voir
//! le résumé de fin de lot.

use rusqlite::OptionalExtension;

use crate::error::{AppError, AppResult};
use crate::ipc::types::{Controls, ExclusionItem};
use crate::journal;
use crate::store::Store;

/// Identifiant du compte unique géré par l'application (voir la doc de tête
/// — même convention que `simulation.rs`/`oauth/mod.rs`).
const SINGLE_ACCOUNT_ID: i64 = 1;

/// Clé `app_setting.key` du drapeau de pause globale.
const PAUSE_SETTING_KEY: &str = "controls_paused";

/// Natures d'exclusion acceptées (contrainte `CHECK` de la table `exclusion`,
/// vérifiée côté Rust pour un message d'erreur clair plutôt qu'une violation
/// de contrainte SQL brute).
const VALID_KINDS: [&str; 3] = ["sender", "label", "folder"];

fn controls_err(msg: &str) -> AppError {
    // Message neutre et fixe, jamais le détail SQL ni la valeur fournie par
    // l'utilisateur (REQ-029 ; cf. `store::store_err`).
    AppError::Store(msg.to_owned())
}

fn bool_str(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// Normalise une valeur d'exclusion (espaces, casse) pour une comparaison
/// stable (AC-044).
fn normalize_value(value: &str) -> String {
    value.trim().to_lowercase()
}

fn validate_kind(kind: &str) -> AppResult<()> {
    if VALID_KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(controls_err("Le type d'exclusion est invalide."))
    }
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| controls_err("Erreur interne lors du traitement des contrôles de tri."))?
}

// ---------------------------------------------------------------------------
// Implémentations sur un `Store` déjà ouvert (testables en isolation, et
// réutilisées par `is_paused`/`is_excluded` ainsi que par les commandes IPC).
// ---------------------------------------------------------------------------

fn set_pause_in(store: &mut Store, paused: bool) -> AppResult<()> {
    store
        .conn()
        .execute(
            "INSERT INTO app_setting (key, value, created_at, updated_at)
             VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%SZ','now'), strftime('%Y-%m-%dT%H:%M:%SZ','now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')",
            rusqlite::params![PAUSE_SETTING_KEY, bool_str(paused)],
        )
        .map_err(|_| controls_err("Impossible d'enregistrer l'état de pause."))?;
    let action = if paused { "pause" } else { "reprise" };
    journal::record(store, action, "global")
}

fn add_exclusion_in(store: &mut Store, kind: &str, value: &str) -> AppResult<()> {
    validate_kind(kind)?;
    let normalized = normalize_value(value);
    if normalized.is_empty() {
        return Err(controls_err("La valeur d'exclusion est vide."));
    }
    store
        .conn()
        .execute(
            "INSERT INTO exclusion (account_id, kind, value, created_at)
             VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M:%SZ','now'))
             ON CONFLICT(account_id, kind, value) DO NOTHING",
            rusqlite::params![SINGLE_ACCOUNT_ID, kind, normalized],
        )
        .map_err(|_| controls_err("Impossible d'ajouter l'exclusion."))?;
    journal::record(store, "exclure", kind)
}

fn remove_exclusion_in(store: &mut Store, id: u32) -> AppResult<()> {
    let kind: Option<String> = store
        .conn()
        .query_row(
            "SELECT kind FROM exclusion WHERE id = ?1 AND account_id = ?2",
            rusqlite::params![id, SINGLE_ACCOUNT_ID],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| controls_err("Impossible de retirer l'exclusion."))?;
    // Idempotent : une entrée déjà absente (retirée deux fois, id inconnu)
    // n'est pas une erreur.
    let Some(kind) = kind else {
        return Ok(());
    };
    store
        .conn()
        .execute(
            "DELETE FROM exclusion WHERE id = ?1 AND account_id = ?2",
            rusqlite::params![id, SINGLE_ACCOUNT_ID],
        )
        .map_err(|_| controls_err("Impossible de retirer l'exclusion."))?;
    journal::record(store, "inclure", &kind)
}

fn list_exclusions_in(store: &Store) -> AppResult<Vec<ExclusionItem>> {
    let mut stmt = store
        .conn()
        .prepare(
            "SELECT id, kind, value FROM exclusion
             WHERE account_id = ?1
             ORDER BY created_at ASC, id ASC",
        )
        .map_err(|_| controls_err("Impossible de lire la liste d'exclusion."))?;
    let rows = stmt
        .query_map(rusqlite::params![SINGLE_ACCOUNT_ID], |r| {
            Ok(ExclusionItem {
                id: r.get::<_, i64>(0)? as u32,
                kind: r.get(1)?,
                value: r.get(2)?,
            })
        })
        .map_err(|_| controls_err("Impossible de lire la liste d'exclusion."))?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row.map_err(|_| controls_err("Impossible de lire la liste d'exclusion."))?);
    }
    Ok(items)
}

fn get_controls_in(store: &Store) -> AppResult<Controls> {
    Ok(Controls {
        paused: is_paused(store)?,
        exclusions: list_exclusions_in(store)?,
    })
}

// ---------------------------------------------------------------------------
// Commandes IPC (signatures contractuelles, LOT-22.0) — ouvrent leur propre
// connexion et délèguent aux fonctions `_in` ci-dessus.
// ---------------------------------------------------------------------------

/// État des contrôles de tri (pause globale + liste d'exclusion).
pub async fn get_controls() -> AppResult<Controls> {
    blocking(|| {
        let store = Store::open_default()?;
        get_controls_in(&store)
    })
    .await
}

/// Met en pause / reprend le tri automatique (REQ-023 crit. 1).
pub async fn set_pause(paused: bool) -> AppResult<()> {
    blocking(move || {
        let mut store = Store::open_default()?;
        set_pause_in(&mut store, paused)
    })
    .await
}

/// Ajoute un expéditeur, libellé ou dossier à la liste d'exclusion
/// (REQ-023 crit. 2). Un doublon (même `kind`/`value` normalisée) est
/// idempotent, jamais une erreur.
pub async fn add_exclusion(kind: String, value: String) -> AppResult<()> {
    blocking(move || {
        let mut store = Store::open_default()?;
        add_exclusion_in(&mut store, &kind, &value)
    })
    .await
}

/// Retire une entrée de la liste d'exclusion. Idempotent : un identifiant
/// déjà absent n'est pas une erreur.
pub async fn remove_exclusion(id: u32) -> AppResult<()> {
    blocking(move || {
        let mut store = Store::open_default()?;
        remove_exclusion_in(&mut store, id)
    })
    .await
}

// ---------------------------------------------------------------------------
// Gardes (signatures contractuelles, LOT-22.0) — consommées par `sync`
// (LOT-22.1) sur un `Store` déjà ouvert.
// ---------------------------------------------------------------------------

/// Vrai si le tri automatique est actuellement en pause (REQ-023 crit. 1).
pub fn is_paused(store: &Store) -> AppResult<bool> {
    let value: Option<String> = store
        .conn()
        .query_row(
            "SELECT value FROM app_setting WHERE key = ?1",
            [PAUSE_SETTING_KEY],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| controls_err("Impossible de lire l'état de pause."))?;
    Ok(value.as_deref() == Some("true"))
}

/// Vrai si `sender` figure dans la liste d'exclusion (REQ-023 crit. 2),
/// après normalisation (espaces, casse — AC-044).
pub fn is_excluded(store: &Store, sender: &str) -> AppResult<bool> {
    let normalized = normalize_value(sender);
    let count: i64 = store
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM exclusion
             WHERE account_id = ?1 AND kind = 'sender' AND value = ?2",
            rusqlite::params![SINGLE_ACCOUNT_ID, normalized],
            |r| r.get(0),
        )
        .map_err(|_| controls_err("Impossible de vérifier la liste d'exclusion."))?;
    Ok(count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::MemorySecretStore;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn setup() -> (TempDir, PathBuf, MemorySecretStore) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("data").join(crate::store::DB_FILE_NAME);
        (dir, path, MemorySecretStore::new())
    }

    fn open(path: &std::path::Path, secrets: &MemorySecretStore) -> Store {
        Store::open_with(path, secrets).unwrap()
    }

    fn seed_account(store: &Store) {
        store
            .conn()
            .execute_batch(
                "INSERT INTO account (id, email, status, created_at, updated_at)
                 VALUES (1, 'a@example.com', 'connected',
                         '2026-10-05T00:00:00Z', '2026-10-05T00:00:00Z');",
            )
            .unwrap();
    }

    // -- Pause ---------------------------------------------------------

    #[test]
    fn pause_absente_par_defaut() {
        let (_dir, path, secrets) = setup();
        let store = open(&path, &secrets);
        assert!(!is_paused(&store).unwrap());
    }

    #[test]
    fn set_pause_true_puis_false_persiste_apres_reouverture() {
        let (_dir, path, secrets) = setup();
        {
            let mut store = open(&path, &secrets);
            set_pause_in(&mut store, true).unwrap();
        }
        {
            let store = open(&path, &secrets);
            assert!(is_paused(&store).unwrap());
        }
        {
            let mut store = open(&path, &secrets);
            set_pause_in(&mut store, false).unwrap();
        }
        {
            let store = open(&path, &secrets);
            assert!(!is_paused(&store).unwrap());
        }
    }

    // -- Exclusion -------------------------------------------------------

    #[test]
    fn exclusion_normalisation_casse() {
        let (_dir, path, secrets) = setup();
        let mut store = open(&path, &secrets);
        seed_account(&store);
        add_exclusion_in(&mut store, "sender", "promo@x.fr").unwrap();
        assert!(is_excluded(&store, "Promo@X.fr").unwrap());
        assert!(!is_excluded(&store, "autre@x.fr").unwrap());
    }

    #[test]
    fn exclusion_doublon_reste_une_seule_ligne() {
        let (_dir, path, secrets) = setup();
        let mut store = open(&path, &secrets);
        seed_account(&store);
        add_exclusion_in(&mut store, "sender", "promo@x.fr").unwrap();
        add_exclusion_in(&mut store, "sender", "Promo@X.fr").unwrap();
        let controls = get_controls_in(&store).unwrap();
        assert_eq!(controls.exclusions.len(), 1);
    }

    #[test]
    fn remove_exclusion_repasse_a_false_et_reflete_get_controls() {
        let (_dir, path, secrets) = setup();
        let mut store = open(&path, &secrets);
        seed_account(&store);
        add_exclusion_in(&mut store, "sender", "promo@x.fr").unwrap();
        let id = get_controls_in(&store).unwrap().exclusions[0].id;

        remove_exclusion_in(&mut store, id).unwrap();

        assert!(!is_excluded(&store, "promo@x.fr").unwrap());
        assert!(get_controls_in(&store).unwrap().exclusions.is_empty());
    }

    #[test]
    fn remove_exclusion_id_inconnu_est_idempotent() {
        let (_dir, path, secrets) = setup();
        let mut store = open(&path, &secrets);
        seed_account(&store);
        remove_exclusion_in(&mut store, 999).unwrap();
    }

    #[test]
    fn exclusion_type_invalide_est_rejetee() {
        let (_dir, path, secrets) = setup();
        let mut store = open(&path, &secrets);
        seed_account(&store);
        let err = add_exclusion_in(&mut store, "autre", "x@y.fr").unwrap_err();
        assert!(matches!(err, AppError::Store(_)));
    }

    #[test]
    fn exclusion_valeur_vide_est_rejetee() {
        let (_dir, path, secrets) = setup();
        let mut store = open(&path, &secrets);
        seed_account(&store);
        let err = add_exclusion_in(&mut store, "sender", "   ").unwrap_err();
        assert!(matches!(err, AppError::Store(_)));
    }

    #[test]
    fn get_controls_combine_pause_et_exclusions() {
        let (_dir, path, secrets) = setup();
        let mut store = open(&path, &secrets);
        seed_account(&store);
        set_pause_in(&mut store, true).unwrap();
        add_exclusion_in(&mut store, "label", "Promotions").unwrap();

        let controls = get_controls_in(&store).unwrap();
        assert!(controls.paused);
        assert_eq!(controls.exclusions.len(), 1);
        assert_eq!(controls.exclusions[0].kind, "label");
        assert_eq!(controls.exclusions[0].value, "promotions");
    }

    // -- Journal (hors périmètre, cf. doc de tête) ------------------------

    // `journal::record` est un stub no-op tant que LOT-23.3 n'est pas
    // fusionné (voir la doc de tête du module) : ces appels prouvent
    // seulement que `set_pause`/`add_exclusion`/`remove_exclusion` consignent
    // bien au contrat, sans jamais échouer — pas que l'entrée est persistée,
    // ce qui reste à vérifier bout-en-bout après fusion de LOT-23.3.
    #[test]
    fn consignation_journal_nechoue_jamais() {
        let (_dir, path, secrets) = setup();
        let mut store = open(&path, &secrets);
        seed_account(&store);
        set_pause_in(&mut store, true).unwrap();
        add_exclusion_in(&mut store, "sender", "promo@x.fr").unwrap();
        let id = get_controls_in(&store).unwrap().exclusions[0].id;
        remove_exclusion_in(&mut store, id).unwrap();
    }
}
