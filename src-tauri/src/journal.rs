//! Journal des actions internes de tri (REQ-022 volet M1) — M1. Propriétaire :
//! LOT-23.3.
//!
//! Consigne chaque **action interne de tri** (classification, correction,
//! changement de pause/exclusion) avec horodatage et cible, ainsi que la
//! création d'un brouillon Gmail (LOT-V2-07, REQ-037 — seule action de ce
//! module qui écrit effectivement vers Gmail, via `draft::
//! create_gmail_draft_with`, dans la même transaction que l'écriture locale
//! correspondante). L'annulation d'un libellé Gmail (REQ-022 crit. 2) et
//! `reversible = true` restent M2 (REQ-017/022) — [`record`] force toujours
//! `reversible = false` et `undo_status = "none"`, y compris pour un
//! brouillon créé : il n'existe aucun mécanisme d'annulation automatique
//! d'un brouillon Gmail en M1.
//!
//! `action` appartient à l'ensemble fermé [`ALLOWED_ACTIONS`] : aucun texte
//! libre n'est persisté, [`record`] refuse toute autre valeur (AC-041).
//! `target` est une **cible non sensible** — catégorie, identifiant opaque de
//! mail ([`crate::logging::opaque_id`]) ou valeur d'exclusion, **jamais**
//! sujet/corps/expéditeur en clair (REQ-029) : c'est la responsabilité de
//! l'appelant ([`crate::sync`], [`crate::corrections`], [`crate::controls`])
//! de ne jamais passer de contenu de mail brut ici — `record` persiste la
//! cible telle que reçue, sans transformation ni inspection de son contenu.
//!
//! Table `journal` déjà présente (LOT-04, colonnes
//! `action/target/reversible/undo_status/created_at` + FK optionnelle
//! `classification_id`) : aucune migration ajoutée par ce lot.
//!
//! Signatures contractuelles posées par LOT-22.0 (voir
//! `outputs/lots/LOT-22.0/HANDOFF.md`) : ce module remplit les corps sans en
//! changer la signature — `record` reste appelée par `sync`, `corrections`,
//! `controls`.

use crate::error::{AppError, AppResult};
use crate::ipc::types::JournalEntry;
use crate::store::Store;

/// Ensemble fermé des verbes d'action internes acceptés par [`record`]
/// (REQ-022 volet M1). Toute autre valeur est refusée : pas de texte libre
/// en base.
pub const ALLOWED_ACTIONS: [&str; 7] = [
    "classer",
    "corriger",
    "pause",
    "reprise",
    "exclure",
    "inclure",
    "brouillon",
];

/// Nombre maximal d'entrées renvoyées par [`list`] (les plus récentes
/// d'abord), pour l'affichage.
const LIST_LIMIT: usize = 500;

fn store_err(msg: &str) -> AppError {
    AppError::Store(msg.to_owned())
}

fn read_err() -> AppError {
    store_err("Impossible de lire le journal des actions.")
}

/// Journal des actions internes de tri, les plus récentes en tête (bornées à
/// [`LIST_LIMIT`] entrées).
pub async fn list() -> AppResult<Vec<JournalEntry>> {
    let store = Store::open_default()?;
    list_from(&store)
}

/// Cœur testable de [`list`] (base injectée, sans dépendre de
/// [`Store::open_default`]).
pub fn list_from(store: &Store) -> AppResult<Vec<JournalEntry>> {
    let mut stmt = store
        .conn()
        .prepare(
            "SELECT id, action, target, reversible, undo_status, created_at
             FROM journal
             ORDER BY created_at DESC, id DESC
             LIMIT ?1",
        )
        .map_err(|_| read_err())?;

    let rows = stmt
        .query_map(rusqlite::params![LIST_LIMIT], |r| {
            Ok(JournalEntry {
                id: r.get(0)?,
                action: r.get(1)?,
                target: r.get(2)?,
                reversible: r.get(3)?,
                undo_status: r.get(4)?,
                created_at: r.get(5)?,
            })
        })
        .map_err(|_| read_err())?;

    rows.collect::<Result<Vec<_>, _>>().map_err(|_| read_err())
}

/// Enregistre une action interne de tri dans le journal (REQ-022 volet M1).
///
/// `action` doit appartenir à [`ALLOWED_ACTIONS`] (sinon `AppError::Store`,
/// AC-041 — pas de texte libre). `target` est persistée telle que reçue par
/// l'appelant (voir garanties au niveau du module : jamais de contenu de
/// mail en clair). `reversible = false` et `undo_status = "none"` en M1
/// (aucune action Gmail à annuler) — M2 pour REQ-022 crit. 2.
pub fn record(store: &mut Store, action: &str, target: &str) -> AppResult<()> {
    if !ALLOWED_ACTIONS.contains(&action) {
        return Err(store_err(
            "Action de journal inconnue : ce type d'action interne n'est pas pris en charge.",
        ));
    }
    store
        .conn()
        .execute(
            "INSERT INTO journal (classification_id, action, target, reversible, undo_status, created_at)
             VALUES (NULL, ?1, ?2, 0, 'none', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
            rusqlite::params![action, target],
        )
        .map_err(|_| store_err("Impossible d'enregistrer l'action dans le journal."))?;
    Ok(())
}

/// Variante idempotente de [`record`] (Review LOT-V2-03e, M-01) : n'insère
/// la ligne que si aucune entrée `(action, target)` identique n'existe déjà.
///
/// Utilisée par `sync::run_sync_with` pour l'action `classer`, dont la cible
/// (identifiant opaque du mail) est unique par mail : deux passes `run_sync`
/// qui se recouperaient (« Actualiser » et la boucle de fond, garde
/// `already_classified` lue avant que l'une ou l'autre n'ait persisté — TOCTOU)
/// ne peuvent plus journaliser deux fois le même mail. L'existence et
/// l'insertion tiennent en **une seule instruction** SQLite
/// (`INSERT … SELECT … WHERE NOT EXISTS`), atomique même entre deux
/// connexions distinctes à la même base (verrou d'écriture SQLite) — pas de
/// fenêtre lecture-puis-écriture côté Rust. Même contrôle d'`action` que
/// [`record`] (AC-041). Renvoie `true` si une ligne a été insérée.
///
/// Limite : `logging::opaque_id` est stable au sein d'un même processus
/// (clé tirée au démarrage) — la déduplication couvre donc les recoupements
/// d'une même séance, exactement la fenêtre visée ; entre deux lancements,
/// c'est `already_classified` qui empêche toute rejournalisation.
pub fn record_once(store: &mut Store, action: &str, target: &str) -> AppResult<bool> {
    if !ALLOWED_ACTIONS.contains(&action) {
        return Err(store_err(
            "Action de journal inconnue : ce type d'action interne n'est pas pris en charge.",
        ));
    }
    let inserted = store
        .conn()
        .execute(
            "INSERT INTO journal (classification_id, action, target, reversible, undo_status, created_at)
             SELECT NULL, ?1, ?2, 0, 'none', strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE NOT EXISTS (SELECT 1 FROM journal WHERE action = ?1 AND target = ?2)",
            rusqlite::params![action, target],
        )
        .map_err(|_| store_err("Impossible d'enregistrer l'action dans le journal."))?;
    Ok(inserted > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::MemorySecretStore;
    use crate::logging;
    use crate::store::DB_FILE_NAME;

    fn open_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::TempDir::new().unwrap();
        let secrets = MemorySecretStore::new();
        let store = Store::open_with(&dir.path().join(DB_FILE_NAME), &secrets).unwrap();
        (dir, store)
    }

    /// AC-041 : `record` puis `list` renvoie l'entrée avec `created_at` RFC
    /// 3339 non vide et `target == la cible`.
    #[test]
    fn record_puis_list_renvoie_la_cible_et_un_horodatage_rfc3339() {
        let (_dir, mut store) = open_store();
        record(&mut store, "classer", "facture").unwrap();

        let entries = list_from(&store).unwrap();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(entry.action, "classer");
        assert_eq!(entry.target, "facture");
        assert!(!entry.reversible, "reversible doit être false en M1");
        assert_eq!(entry.undo_status, "none");
        assert!(!entry.created_at.is_empty());
        // RFC 3339 minimal : "AAAA-MM-JJTHH:MM:SSZ" (20 caractères, se termine par Z).
        assert!(entry.created_at.len() >= 20 && entry.created_at.ends_with('Z'));
    }

    #[test]
    fn list_renvoie_les_plus_recentes_d_abord() {
        let (_dir, mut store) = open_store();
        for (action, target) in [("classer", "a"), ("corriger", "b"), ("pause", "c")] {
            record(&mut store, action, target).unwrap();
        }

        let entries = list_from(&store).unwrap();
        let targets: Vec<&str> = entries.iter().map(|e| e.target.as_str()).collect();
        assert_eq!(targets, vec!["c", "b", "a"]);
    }

    /// Une cible contenant un identifiant de mail est stockée sous forme
    /// opaque : l'appelant passe `opaque_id(gmail_id)`, jamais l'id brut —
    /// le test vérifie que l'id Gmail brut n'apparaît pas dans la ligne.
    #[test]
    fn cible_identifiant_de_mail_est_opaque_jamais_l_id_brut() {
        let (_dir, mut store) = open_store();
        let raw_gmail_id = "18c2f0a1b2c3d4e5-IDENTIFIANT-GMAIL-BRUT";
        let opaque = logging::opaque_id(raw_gmail_id).to_string();

        record(&mut store, "classer", &opaque).unwrap();

        let entries = list_from(&store).unwrap();
        assert_eq!(entries[0].target, opaque);
        assert!(!entries[0].target.contains(raw_gmail_id));
        assert!(!entries[0].target.contains("IDENTIFIANT-GMAIL-BRUT"));
    }

    /// AC-041 : une action hors de l'ensemble fermé est refusée, pas de
    /// texte libre — et rien n'est persisté.
    #[test]
    fn action_hors_ensemble_ferme_refusee() {
        let (_dir, mut store) = open_store();

        let err = record(&mut store, "un texte libre quelconque", "x").unwrap_err();
        assert!(matches!(err, AppError::Store(_)));
        assert!(list_from(&store).unwrap().is_empty());
    }

    #[test]
    fn toutes_les_actions_de_l_ensemble_ferme_sont_acceptees() {
        let (_dir, mut store) = open_store();
        for action in ALLOWED_ACTIONS {
            record(&mut store, action, "cible").unwrap();
        }
        assert_eq!(list_from(&store).unwrap().len(), ALLOWED_ACTIONS.len());
    }

    #[test]
    fn list_bornee_a_500_entrees() {
        let (_dir, mut store) = open_store();
        for i in 0..(LIST_LIMIT + 5) {
            record(&mut store, "classer", &i.to_string()).unwrap();
        }
        assert_eq!(list_from(&store).unwrap().len(), LIST_LIMIT);
    }
    /// Review LOT-V2-03e, M-01 : `record_once` n'insère qu'une seule ligne
    /// pour une même `(action, target)`, mais une cible différente passe.
    #[test]
    fn record_once_ne_duplique_jamais_la_meme_action_sur_la_meme_cible() {
        let (_dir, mut store) = open_store();
        assert!(record_once(&mut store, "classer", "opaque-1").unwrap());
        assert!(!record_once(&mut store, "classer", "opaque-1").unwrap());
        assert!(record_once(&mut store, "classer", "opaque-2").unwrap());

        let entries = list_from(&store).unwrap();
        assert_eq!(entries.iter().filter(|e| e.target == "opaque-1").count(), 1);
        assert_eq!(entries.len(), 2);
    }

    /// Review LOT-V2-03e, M-01 : deux connexions distinctes à la même base
    /// (deux passes `run_sync` concurrentes) ne journalisent qu'une fois.
    #[test]
    fn record_once_deduplique_entre_deux_connexions_a_la_meme_base() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join(DB_FILE_NAME);
        let secrets = MemorySecretStore::new();
        let mut a = Store::open_with(&path, &secrets).unwrap();
        let mut b = Store::open_with(&path, &secrets).unwrap();

        assert!(record_once(&mut a, "classer", "opaque-x").unwrap());
        assert!(!record_once(&mut b, "classer", "opaque-x").unwrap());
        assert_eq!(list_from(&a).unwrap().len(), 1);
    }

    #[test]
    fn record_once_refuse_une_action_hors_ensemble_ferme() {
        let (_dir, mut store) = open_store();
        let err = record_once(&mut store, "texte libre", "x").unwrap_err();
        assert!(matches!(err, AppError::Store(_)));
        assert!(list_from(&store).unwrap().is_empty());
    }
}
