//! Corrections de classification → exemples few-shot (REQ-019 volet M1) +
//! taux de correction 7 jours (REQ-026). Propriétaire : LOT-23.2.
//!
//! `correct_classification` retrouve la `classification` d'un mail déjà
//! classé (via `email_meta.gmail_id`), persiste une ligne `correction`
//! (ancienne/nouvelle catégorie + exemple few-shot) dans la **même
//! transaction** que la mise à jour de la `classification` courante, puis
//! consigne l'action au journal (`crate::journal::record`, action interne de
//! tri — jamais une écriture Gmail). `new_category` doit être une catégorie
//! **modèle** (6 valeurs) : les replis `a_verifier`/`a_revoir` sont refusés
//! avant tout accès base.
//!
//! L'exemple few-shot est le bloc délimité produit par
//! [`crate::normalize::NormalizedEmail::to_prompt_block`], reconstruit à
//! partir des **métadonnées déjà persistées** (`email_meta.subject`,
//! `.sender`, `.attachments`) — aucun corps de mail n'est jamais stocké
//! (REQ-028), donc le bloc ne porte jamais de corps réel, seulement
//! l'en-tête. `load_few_shot` relit les corrections les plus récentes et les
//! renvoie du plus ancien au plus récent (ordre attendu par
//! `classify::ClassifierConfig.few_shot`), prêtes à être injectées dans le
//! prompt par `sync::run_sync` (LOT-22.1, qui câble cette fonction — elle
//! n'est appelée par personne d'autre dans ce lot).
//!
//! Le taux de correction par catégorie (REQ-026, `get_correction_rate`) a
//! été retiré en LOT-V2-24 (décision utilisateur 2026-10-24) : jamais
//! demandé, son indicateur n'apparaît plus nulle part.
//!
//! Lecture seule Gmail stricte maintenue : aucune route d'écriture Gmail
//! n'est appelée ici. La mise à jour du libellé Gmail correspondant à une
//! correction (AC-038) reste M2.
//!
//! [`correct_sender`] et [`undo`] (LOT-V2-21, REQ-019 amendé) complètent le
//! même mécanisme pour le tableau de bord redesigné :
//! - [`correct_sender`] (« Toujours pour cet expéditeur », AC-V2-095) écrit
//!   **exactement** la même ligne `correction` que [`correct_classification`]
//!   (même table, même [`load_few_shot`]) — aucun magasin de « règles
//!   d'expéditeur » séparé : le bloc few-shot porte l'expéditeur dans son
//!   en-tête (`Expéditeur : …`, voir `NormalizedEmail::to_prompt_block`), ce
//!   qui le rend pertinent pour tout futur mail du même expéditeur sans
//!   structure dédiée. Idempotent : si une ligne `correction` existe déjà
//!   pour ce mail vers `new_category` (la règle a déjà été appliquée **par
//!   cette fonction**), c'est un no-op — aucune ligne supplémentaire, aucun
//!   exemple few-shot dupliqué (Review LOT-V2-21, H-01 : l'idempotence se
//!   base sur l'**existence d'une correction**, jamais sur l'état courant de
//!   `classification.category` — un mail déjà classé dans `new_category` par
//!   l'IA seule, sans aucune correction préalable, crée bien la règle au
//!   premier appel).
//! - [`undo`] (« Annuler », AC-V2-095) retrouve la dernière `correction` du
//!   mail (qu'elle vienne de [`correct_classification`] ou de
//!   [`correct_sender`]), restaure `old_category` sur la `classification`, et
//!   **retire la ligne** — donc l'exemple few-shot qu'elle portait, pour ne
//!   pas polluer l'apprentissage avec une correction annulée. Rappels
//!   successifs : chaque appel défait un déplacement de plus (l'historique le
//!   plus récent restant) ; un appel sans correction restante renvoie une
//!   erreur typée « rien à annuler », jamais une double annulation de la même
//!   ligne.
//!
//! Dans les deux cas, la mutation (insertion/suppression de `correction` +
//! mise à jour de `classification`) et l'écriture de l'entrée de journal
//! correspondante sont commises dans la **même transaction** (Review
//! LOT-V2-21, M-02) : soit les deux persistent, soit aucune des deux — un
//! retry après un échec transitoire ne peut jamais laisser une mutation
//! committée sans son entrée de journal, ni provoquer une double annulation
//! côté `undo`. La cible de journal de `correct_sender`/`undo` porte l'id de
//! la ligne `correction` concernée (Review LOT-V2-21, M-01) : une
//! ré-application légitime de la même règle après un `undo` (qui ne supprime
//! jamais les lignes de journal, append-only) obtient donc toujours une
//! cible fraîche, jamais masquée par une entrée antérieure — garanti **y
//! compris après un redémarrage de l'application**, grâce à
//! `correction.id INTEGER PRIMARY KEY AUTOINCREMENT` (migration 5,
//! `store::schema::schema_v5`) : SQLite persiste dans `sqlite_sequence` le
//! plus haut rowid jamais utilisé par la table, donc un `id` n'est **jamais**
//! réattribué, même quand `undo` vide complètement la table pour un mail
//! (re-revue du 2026-10-22 : un premier correctif à base de compteur de
//! processus en mémoire ne fermait cette fenêtre que pour la durée d'un seul
//! lancement de l'app ; `AUTOINCREMENT` la ferme au niveau du schéma, sans
//! aucun état applicatif à maintenir).
//!
//! Aucune des deux fonctions n'écrit jamais dans Gmail (100 % local).

use rusqlite::{params, Transaction};
use serde_json::Value;

use crate::classify::{self, FewShotExample};
use crate::error::{AppError, AppResult};
use crate::ipc::types::EmailCategory;
use crate::journal;
use crate::logging;
use crate::normalize::{Attachment, NormalizedEmail};
use crate::store::Store;

/// V1 : un seul compte Gmail par poste, toujours `id = 1` (même invariant que
/// `crate::simulation::SINGLE_ACCOUNT_ID` — posé par `oauth::upsert_connected`,
/// LOT-12/13).
const SINGLE_ACCOUNT_ID: i64 = 1;

fn reserved_category_err() -> AppError {
    AppError::Inference(
        "Impossible de corriger vers « IA/À vérifier » ou « IA/À revoir » : ces catégories sont \
         attribuées par l'application, jamais choisies comme correction."
            .into(),
    )
}

fn not_found_err() -> AppError {
    AppError::Store("Mail introuvable ou pas encore classé.".into())
}

fn persist_err() -> AppError {
    AppError::Store("Impossible d'enregistrer la correction.".into())
}

fn read_err() -> AppError {
    AppError::Store("Impossible de lire les corrections enregistrées.".into())
}

/// Erreur typée « rien à annuler » (REQ-019 amendé, volet « Annuler ») :
/// aucune correction récente n'existe pour ce mail — l'historique est déjà
/// épuisé (ou n'a jamais existé).
fn nothing_to_undo_err() -> AppError {
    AppError::Store("Aucune correction récente à annuler pour ce mail.".into())
}

fn category_from_str(s: String) -> AppResult<EmailCategory> {
    serde_json::from_value(Value::String(s)).map_err(|_| read_err())
}

/// Reconstruit la liste de pièces jointes depuis la colonne
/// `email_meta.attachments` (JSON `[{"name": "...", "mime": "..."}]`,
/// `crate::simulation::attachments_json`). Tolérant : toute entrée mal
/// formée est simplement ignorée (jamais un échec).
fn parse_attachments(json: &str) -> Vec<Attachment> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let filename = item.get("name")?.as_str()?.to_owned();
            let mime_type = item.get("mime")?.as_str()?.to_owned();
            Some(Attachment {
                filename,
                mime_type,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Contrat LOT-01/LOT-22.0 (appelé par `ipc`)
// ---------------------------------------------------------------------------

/// Corrige la catégorie d'un mail déjà classé : persiste la correction et
/// l'exemple few-shot associé (REQ-019 volet M1), met à jour la
/// classification courante, puis consigne l'action au journal. Refuse une
/// catégorie de repli avant tout accès base.
pub async fn correct_classification(
    gmail_id: String,
    new_category: EmailCategory,
) -> AppResult<()> {
    if !EmailCategory::MODEL_CATEGORIES.contains(&new_category) {
        return Err(reserved_category_err());
    }
    let mut store = Store::open_default()?;
    correct_classification_with(&mut store, &gmail_id, new_category)?;
    // Action interne de tri (classification corrigée), jamais une écriture
    // Gmail en M1 — voir la doc de module de `crate::journal`. `target` est
    // l'identifiant **opaque** du mail, jamais l'id Gmail brut (même
    // correctif que `crate::sync`, QA LOT-23.13).
    journal::record(
        &mut store,
        "corriger",
        &logging::opaque_id(&gmail_id).to_string(),
    )?;
    Ok(())
}

/// « Toujours pour cet expéditeur » (REQ-019 amendé, AC-V2-095) : enregistre
/// une correction d'expéditeur qui alimente le few-shot pour les futurs
/// mails du même expéditeur (même magasin que [`correct_classification`]).
/// Ne déclenche **aucune** écriture Gmail. Refuse une catégorie de repli
/// avant tout accès base (même garde que [`correct_classification`]).
/// Idempotent : ré-appliquer la même règle (une correction vers
/// `new_category` existe déjà pour ce mail) ne crée pas de doublon de
/// correction/few-shot et ne journalise rien de nouveau (Review LOT-V2-21,
/// H-01 — voir [`correct_sender_with`] pour le détail du critère
/// d'idempotence). La mutation et l'entrée de journal sont écrites et
/// commises ensemble (Review LOT-V2-21, M-02).
pub async fn correct_sender(gmail_id: String, new_category: EmailCategory) -> AppResult<()> {
    if !EmailCategory::MODEL_CATEGORIES.contains(&new_category) {
        return Err(reserved_category_err());
    }
    let mut store = Store::open_default()?;
    correct_sender_with(&mut store, &gmail_id, new_category)?;
    Ok(())
}

/// « Annuler » (REQ-019 amendé, AC-V2-095) : restaure la catégorie précédant
/// le dernier déplacement de `gmail_id` (qu'il vienne de
/// [`correct_classification`] ou de [`correct_sender`]) et retire l'exemple
/// few-shot ajouté par ce déplacement. Ne touche jamais Gmail. Si aucun
/// déplacement récent n'existe, renvoie une erreur typée « rien à annuler ».
/// La suppression de la `correction`, la restauration de la catégorie et
/// l'entrée de journal sont écrites et commises ensemble (Review LOT-V2-21,
/// M-02) — un retry après un échec transitoire retombe donc sur le même
/// état initial (prêt à réessayer la même annulation), jamais sur une
/// seconde annulation de la ligne précédente.
pub async fn undo(gmail_id: String) -> AppResult<()> {
    let mut store = Store::open_default()?;
    undo_with(&mut store, &gmail_id)?;
    Ok(())
}

/// Exemples few-shot issus des corrections récentes de l'utilisateur
/// (REQ-019 volet M1), du plus ancien au plus récent, au plus
/// [`classify::MAX_FEW_SHOT`].
pub fn load_few_shot(store: &Store) -> AppResult<Vec<FewShotExample>> {
    let mut stmt = store
        .conn()
        .prepare(
            "SELECT r.few_shot_example, r.new_category, c.summary, c.needs_reply
             FROM correction r
             JOIN classification c ON c.id = r.classification_id
             JOIN email_meta em ON em.id = c.email_meta_id
             WHERE em.account_id = ?1
             ORDER BY r.created_at DESC, r.id DESC
             LIMIT ?2",
        )
        .map_err(|_| read_err())?;

    let rows = stmt
        .query_map(
            params![SINGLE_ACCOUNT_ID, classify::MAX_FEW_SHOT as i64],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            },
        )
        .map_err(|_| read_err())?;

    let mut examples = Vec::new();
    for row in rows {
        let (email_block, category_raw, summary, needs_reply) = row.map_err(|_| read_err())?;
        examples.push(FewShotExample {
            email_block,
            category: category_from_str(category_raw)?,
            summary,
            needs_reply,
        });
    }
    // SQL renvoie les plus récentes d'abord (pour `LIMIT`) ; `ClassifierConfig
    // .few_shot` attend l'ordre chronologique croissant (du plus ancien au
    // plus récent, voir `classify::build_request`).
    examples.reverse();
    Ok(examples)
}

// ---------------------------------------------------------------------------
// Cœur testable (dépendances injectées — `store` déjà ouvert)
// ---------------------------------------------------------------------------

/// Ligne de `classification` (+ métadonnées `email_meta` associées)
/// retrouvée à partir d'un `gmail_id` — partagée par
/// [`correct_classification_with`] et [`correct_sender_with`] (même requête,
/// même invariant mono-compte `account_id = 1`).
struct ClassifiedLookup {
    classification_id: i64,
    old_category: String,
    subject: String,
    sender: String,
    attachments_json: String,
}

/// Retrouve la `classification` de `gmail_id` (compte unique V1/V2). Erreur
/// uniforme si le mail n'existe pas ou n'est pas encore classé.
fn lookup_classification_for_gmail_id(
    tx: &Transaction<'_>,
    gmail_id: &str,
) -> AppResult<ClassifiedLookup> {
    tx.query_row(
        "SELECT c.id, c.category, em.subject, em.sender, em.attachments
         FROM classification c
         JOIN email_meta em ON em.id = c.email_meta_id
         WHERE em.account_id = ?1 AND em.gmail_id = ?2",
        params![SINGLE_ACCOUNT_ID, gmail_id],
        |r| {
            Ok(ClassifiedLookup {
                classification_id: r.get(0)?,
                old_category: r.get(1)?,
                subject: r.get(2)?,
                sender: r.get(3)?,
                attachments_json: r.get(4)?,
            })
        },
    )
    .map_err(|_| not_found_err())
}

/// Insère la `correction` (ancienne/nouvelle catégorie + exemple few-shot) et
/// met à jour la `classification` courante — une seule transaction, jamais
/// l'un sans l'autre. Partagée par [`correct_classification_with`] et
/// [`correct_sender_with`] : AC-V2-027 (déplacement simple) et AC-V2-095
/// (« Toujours pour cet expéditeur ») alimentent **le même magasin**
/// d'exemples, voir doc de module. Renvoie l'`id` de la ligne `correction`
/// insérée (Review LOT-V2-21, M-01 : `correct_sender_with` en a besoin pour
/// composer une cible de journal qui varie à chaque application réelle).
fn insert_correction_and_update_category(
    tx: &Transaction<'_>,
    lookup: &ClassifiedLookup,
    new_category_str: &str,
) -> AppResult<i64> {
    // Bloc d'exemple reconstruit depuis les seules métadonnées persistées
    // (jamais de corps de mail stocké, REQ-028) — même forme que
    // `classify::FewShotExample.email_block`, directement réutilisable par
    // `load_few_shot`.
    let normalized = NormalizedEmail {
        subject: lookup.subject.clone(),
        from: lookup.sender.clone(),
        body: String::new(),
        truncated: false,
        attachments: parse_attachments(&lookup.attachments_json),
    };
    let few_shot_example = normalized.to_prompt_block();

    tx.execute(
        "INSERT INTO correction
             (classification_id, old_category, new_category, few_shot_example, created_at)
         VALUES (?1, ?2, ?3, ?4, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
        params![
            lookup.classification_id,
            lookup.old_category,
            new_category_str,
            few_shot_example
        ],
    )
    .map_err(|_| persist_err())?;
    let correction_id = tx.last_insert_rowid();

    tx.execute(
        "UPDATE classification SET category = ?1 WHERE id = ?2",
        params![new_category_str, lookup.classification_id],
    )
    .map_err(|_| persist_err())?;

    Ok(correction_id)
}

/// Variante de [`journal::record_once`] qui écrit **dans la transaction en
/// cours** plutôt que sur une instruction séparée (Review LOT-V2-21, M-02) :
/// même garantie d'idempotence (`INSERT … WHERE NOT EXISTS` sur
/// `(action, target)`), mais exécutée sur le `tx: Transaction` déjà ouvert
/// pour la mutation de [`correct_sender_with`]/[`undo_with`], afin que la
/// correction/annulation et son entrée de journal soient committées
/// ensemble — jamais l'une sans l'autre. `journal.rs` reste hors périmètre
/// de ce lot (`corrections.rs` uniquement, voir brief) : cette fonction
/// réutilise [`journal::ALLOWED_ACTIONS`] (déjà public) sans modifier le
/// module.
fn record_once_in_tx(tx: &Transaction<'_>, action: &str, target: &str) -> AppResult<bool> {
    if !journal::ALLOWED_ACTIONS.contains(&action) {
        return Err(persist_err());
    }
    let inserted = tx
        .execute(
            "INSERT INTO journal (classification_id, action, target, reversible, undo_status, created_at)
             SELECT NULL, ?1, ?2, 0, 'none', strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE NOT EXISTS (SELECT 1 FROM journal WHERE action = ?1 AND target = ?2)",
            params![action, target],
        )
        .map_err(|_| persist_err())?;
    Ok(inserted > 0)
}

/// Retrouve la `classification` de `gmail_id`, insère la `correction`
/// (ancienne catégorie, nouvelle catégorie, exemple few-shot) et met à jour la
/// `classification` courante — une seule transaction, jamais l'un sans
/// l'autre. Revalide `new_category` (catégorie modèle) : la contrainte CHECK
/// de `correction.new_category` accepte les 8 catégories (y compris les
/// replis, car `classification.category` peut légitimement valoir
/// `a_verifier`/`a_revoir` pour un mail non corrigé) — rien côté base
/// n'empêche d'y écrire un repli, donc cette fonction l'interdit elle-même,
/// même si `correct_classification` l'a déjà fait en amont (défense en
/// profondeur : seule cette fonction écrit réellement en base).
fn correct_classification_with(
    store: &mut Store,
    gmail_id: &str,
    new_category: EmailCategory,
) -> AppResult<()> {
    if !EmailCategory::MODEL_CATEGORIES.contains(&new_category) {
        return Err(reserved_category_err());
    }
    let new_category_str = classify::category_str(new_category);

    let tx = store.conn_mut().transaction().map_err(|_| persist_err())?;
    let lookup = lookup_classification_for_gmail_id(&tx, gmail_id)?;
    insert_correction_and_update_category(&tx, &lookup, new_category_str)?;
    tx.commit().map_err(|_| persist_err())
}

/// Cœur testable de [`correct_sender`] : renvoie `true` si une correction a
/// été écrite — mutation et entrée de journal commises ensemble, dans la
/// même transaction (Review LOT-V2-21, M-02) — `false` si une correction
/// vers `new_category` existe **déjà** pour ce mail : idempotence
/// (AC-V2-095), aucune écriture, ni `correction`, ni mise à jour de
/// `classification`, ni journal.
///
/// Review LOT-V2-21, H-01 : l'idempotence se base sur l'existence d'une
/// ligne `correction` (`classification_id`, `new_category`), jamais sur
/// l'état courant de `classification.category` — l'ancien critère traitait
/// silencieusement comme un no-op le cas où l'IA avait déjà bien classé le
/// mail sans aucune correction préalable, empêchant la règle d'expéditeur
/// d'être jamais créée pour ce mail.
fn correct_sender_with(
    store: &mut Store,
    gmail_id: &str,
    new_category: EmailCategory,
) -> AppResult<bool> {
    if !EmailCategory::MODEL_CATEGORIES.contains(&new_category) {
        return Err(reserved_category_err());
    }
    let new_category_str = classify::category_str(new_category);

    let tx = store.conn_mut().transaction().map_err(|_| persist_err())?;
    let lookup = lookup_classification_for_gmail_id(&tx, gmail_id)?;

    let already_corrected: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM correction WHERE classification_id = ?1 AND new_category = ?2)",
            params![lookup.classification_id, new_category_str],
            |r| r.get(0),
        )
        .map_err(|_| persist_err())?;
    if already_corrected {
        // La règle d'expéditeur vers cette catégorie a déjà été appliquée
        // (une ligne `correction` existe) : ré-appliquer est un no-op, pas un
        // doublon. Si `undo` a entre-temps retiré cette ligne, un nouvel
        // appel ne passera plus par cette branche (plus aucune ligne
        // correspondante) et sera correctement traité comme une nouvelle
        // application.
        return tx.commit().map_err(|_| persist_err()).map(|_| false);
    }

    let correction_id = insert_correction_and_update_category(&tx, &lookup, new_category_str)?;
    // Review LOT-V2-21, M-02 : journal écrit dans la MÊME transaction que la
    // mutation — soit les deux sont committées, soit aucune des deux. M-01 :
    // la cible porte l'`id` de la ligne `correction` insérée, jamais
    // seulement `{opaque}:{catégorie}` — une ré-application légitime après
    // un `undo` (nouvelle ligne, nouvel id — jamais réattribué, même après
    // un redémarrage de l'app, grâce à `correction.id AUTOINCREMENT`,
    // migration 5) obtient donc toujours une cible fraîche, jamais masquée
    // par une entrée de journal antérieure que `undo` ne supprime pas (le
    // journal est append-only).
    record_once_in_tx(
        &tx,
        "corriger",
        &format!(
            "{}:{new_category_str}:{correction_id}",
            logging::opaque_id(gmail_id)
        ),
    )?;
    tx.commit().map_err(|_| persist_err())?;
    Ok(true)
}

/// Cœur testable de [`undo`] : retrouve la dernière `correction` du mail
/// (classification jointe sur `gmail_id`, triée par `created_at`/`id`
/// décroissants), restaure `old_category` sur la `classification`, supprime
/// la ligne — donc l'exemple few-shot qu'elle portait — et écrit l'entrée de
/// journal correspondante, tout dans la **même transaction** (Review
/// LOT-V2-21, M-02) : soit la restauration et son entrée de journal sont
/// toutes les deux committées, soit aucune des deux ne l'est. Un retry après
/// un échec transitoire (ex. verrou SQLite) retombe donc sur le même état
/// initial — la correction la plus récente est toujours là, prête à être
/// annulée par le retry — au lieu de laisser l'appelant retenter et annuler
/// par erreur la correction *précédente*. Renvoie l'`id` de la ligne
/// annulée (pour une cible de journal précise). Aucune correction trouvée
/// (historique épuisé ou jamais existant) → [`nothing_to_undo_err`], sans
/// écriture.
fn undo_with(store: &mut Store, gmail_id: &str) -> AppResult<i64> {
    let tx = store.conn_mut().transaction().map_err(|_| persist_err())?;

    let (correction_id, old_category, classification_id): (i64, String, i64) = tx
        .query_row(
            "SELECT r.id, r.old_category, c.id
             FROM correction r
             JOIN classification c ON c.id = r.classification_id
             JOIN email_meta em ON em.id = c.email_meta_id
             WHERE em.account_id = ?1 AND em.gmail_id = ?2
             ORDER BY r.created_at DESC, r.id DESC
             LIMIT 1",
            params![SINGLE_ACCOUNT_ID, gmail_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| nothing_to_undo_err())?;

    let deleted = tx
        .execute(
            "DELETE FROM correction WHERE id = ?1",
            params![correction_id],
        )
        .map_err(|_| persist_err())?;
    if deleted == 0 {
        // Course avec un autre appel qui aurait déjà annulé cette même
        // ligne entre la lecture et l'écriture : rien à annuler (défense en
        // profondeur, la discipline mono-écrivain SQLite ne devrait pas
        // laisser passer ce cas en pratique).
        return Err(nothing_to_undo_err());
    }

    tx.execute(
        "UPDATE classification SET category = ?1 WHERE id = ?2",
        params![old_category, classification_id],
    )
    .map_err(|_| persist_err())?;

    // Review LOT-V2-21, M-02 : journal écrit dans la MÊME transaction que la
    // suppression/restauration. Cible composée par ligne de correction
    // annulée : chaque annulation défait une ligne distincte (jamais la même
    // deux fois, voir ci-dessus), donc toujours une cible fraîche —
    // `correction_id` seul suffit désormais : `correction.id` est
    // `AUTOINCREMENT` (migration 5), SQLite ne le réattribue plus jamais,
    // même si la table `correction` se vide entièrement entre deux
    // annulations successives et même après un redémarrage de l'app.
    record_once_in_tx(
        &tx,
        "corriger",
        &format!("{}:undo:{correction_id}", logging::opaque_id(gmail_id)),
    )?;

    tx.commit().map_err(|_| persist_err())?;
    Ok(correction_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::MemorySecretStore;
    use crate::normalize::{DATA_BEGIN, DATA_END};
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn setup() -> (TempDir, Store) {
        let dir = TempDir::new().unwrap();
        let path: PathBuf = dir.path().join("data").join("corrections.db");
        let secrets = MemorySecretStore::new();
        let store = Store::open_with(&path, &secrets).unwrap();
        (dir, store)
    }

    fn seed_classified(store: &Store, gmail_id: &str, classification_id: i64, classified_at: &str) {
        seed_classified_with_subject(
            store,
            gmail_id,
            classification_id,
            classified_at,
            "Votre facture",
        );
    }

    fn seed_classified_with_subject(
        store: &Store,
        gmail_id: &str,
        classification_id: i64,
        classified_at: &str,
        subject: &str,
    ) {
        store
            .conn()
            .execute_batch(&format!(
                "INSERT INTO account (id, email, status, created_at, updated_at)
                   VALUES (1, 'a@b.fr', 'connected', '2026-09-01T00:00:00Z', '2026-09-01T00:00:00Z')
                   ON CONFLICT(id) DO NOTHING;
                 INSERT INTO email_meta
                     (id, account_id, gmail_id, sender, subject, received_at, size_bytes, attachments, processed_at)
                   VALUES ({classification_id}, 1, '{gmail_id}', 'bob@client.fr', '{subject}',
                           '2026-09-01T09:00:00Z', 2048, '[{{\"name\": \"f.pdf\", \"mime\": \"application/pdf\"}}]',
                           '2026-09-01T09:05:00Z');
                 INSERT INTO classification
                     (id, email_meta_id, category, confidence, summary, actions, needs_reply, classified_at)
                   VALUES ({classification_id}, {classification_id}, 'facture', 0.9, 'Facture de test', '[]', 0,
                           '{classified_at}');"
            ))
            .unwrap();
    }

    #[tokio::test]
    async fn categorie_de_repli_refusee_sans_acces_base() {
        for repli in [EmailCategory::AVerifier, EmailCategory::ARevoir] {
            let err = correct_classification("inexistant".into(), repli)
                .await
                .unwrap_err();
            assert!(matches!(err, AppError::Inference(_)), "{err:?}");
        }
    }

    /// REQ-019 amendé (AC-V2-095) : même garde que `correct_classification`
    /// — refusée avant tout accès base, donc jamais `AppError::Store` même
    /// pour un `gmail_id` qui n'existe pas (`Store::open_default` n'est
    /// jamais appelé).
    #[tokio::test]
    async fn correct_sender_categorie_de_repli_refusee_sans_acces_base() {
        for repli in [EmailCategory::AVerifier, EmailCategory::ARevoir] {
            let err = correct_sender("inexistant".into(), repli)
                .await
                .unwrap_err();
            assert!(matches!(err, AppError::Inference(_)), "{err:?}");
        }
    }

    #[test]
    fn correction_persistee_et_classification_mise_a_jour() {
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z");

        correct_classification_with(&mut store, "g1", EmailCategory::Urgent).unwrap();

        let (old_category, new_category, few_shot_example): (String, String, String) = store
            .conn()
            .query_row(
                "SELECT old_category, new_category, few_shot_example FROM correction WHERE classification_id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(old_category, "facture");
        assert_eq!(new_category, "urgent");
        assert!(few_shot_example.contains(DATA_BEGIN));
        assert!(few_shot_example.contains(DATA_END));
        assert!(few_shot_example.contains("Votre facture"));

        let updated_category: String = store
            .conn()
            .query_row(
                "SELECT category FROM classification WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updated_category, "urgent");

        let examples = load_few_shot(&store).unwrap();
        assert_eq!(examples.len(), 1);
        assert_eq!(examples[0].category, EmailCategory::Urgent);
        assert_eq!(examples[0].summary, "Facture de test");
        assert!(!examples[0].needs_reply);
        assert!(examples[0].email_block.contains(DATA_BEGIN));
    }

    #[test]
    fn mail_introuvable_renvoie_une_erreur_claire() {
        let (_dir, mut store) = setup();
        let err =
            correct_classification_with(&mut store, "inconnu", EmailCategory::Urgent).unwrap_err();
        assert!(matches!(err, AppError::Store(_)));
    }

    #[test]
    fn few_shot_limite_et_ordre_chronologique_croissant() {
        let (_dir, mut store) = setup();
        for i in 1..=12i64 {
            seed_classified_with_subject(
                &store,
                &format!("g{i}"),
                i,
                "2026-10-04T10:00:00Z",
                &format!("Mail numero {i}"),
            );
            correct_classification_with(&mut store, &format!("g{i}"), EmailCategory::Urgent)
                .unwrap();
            // Force un ordre de création distinct (`created_at` à la seconde).
            store
                .conn()
                .execute(
                    "UPDATE correction SET created_at = ?1 WHERE classification_id = ?2",
                    params![format!("2026-10-04T10:00:{i:02}Z"), i],
                )
                .unwrap();
        }

        let examples = load_few_shot(&store).unwrap();
        // Seules les 10 plus récentes (g3..=g12) sont gardées.
        assert_eq!(examples.len(), classify::MAX_FEW_SHOT);
        // Du plus ancien (g3) au plus récent (g12) : `email_block` porte le
        // sujet de l'en-tête, qui encode l'ordre de création ici.
        assert!(examples[0].email_block.contains("Mail numero 3"));
        assert!(examples[9].email_block.contains("Mail numero 12"));
    }

    #[test]
    fn repli_refuse_aussi_par_le_coeur_synchrone() {
        // Défense en profondeur : même appelée directement (en contournant
        // `correct_classification`), cette fonction refuse un repli — la
        // contrainte CHECK de `correction.new_category` ne l'aurait pas fait
        // (elle accepte les 8 catégories, y compris les replis).
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z");
        let err =
            correct_classification_with(&mut store, "g1", EmailCategory::AVerifier).unwrap_err();
        assert!(matches!(err, AppError::Inference(_)), "{err:?}");
        // Aucune écriture n'a eu lieu : la classification reste inchangée.
        let category: String = store
            .conn()
            .query_row(
                "SELECT category FROM classification WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(category, "facture");
    }

    // -----------------------------------------------------------------------
    // LOT-V2-21 : « Toujours pour cet expéditeur » (`correct_sender_with`)
    // -----------------------------------------------------------------------

    /// AC-V2-095 / REQ-019 crit. 3 (volet « Toujours pour cet expéditeur ») :
    /// la correction est persistée et alimente le **même** magasin few-shot
    /// que `correct_classification` — l'exemple réinjecté porte
    /// l'expéditeur dans son en-tête, donc reste disponible pour tout futur
    /// mail de ce même expéditeur (`load_few_shot` ne filtre pas par mail).
    #[test]
    fn correct_sender_persiste_et_alimente_le_few_shot_de_l_expediteur() {
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z"); // sender bob@client.fr, category = facture

        let changed = correct_sender_with(&mut store, "g1", EmailCategory::Urgent).unwrap();
        assert!(changed);

        let updated_category: String = store
            .conn()
            .query_row(
                "SELECT category FROM classification WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updated_category, "urgent");

        // Le bloc few-shot réinjecté pour tout futur mail porte bien
        // l'expéditeur de ce mail — c'est ce qui rend la règle pertinente
        // pour les futurs mails du même expéditeur, sans magasin séparé.
        let examples = load_few_shot(&store).unwrap();
        assert_eq!(examples.len(), 1);
        assert_eq!(examples[0].category, EmailCategory::Urgent);
        assert!(examples[0].email_block.contains("bob@client.fr"));
        assert!(examples[0].email_block.contains(DATA_BEGIN));
        assert!(examples[0].email_block.contains(DATA_END));
    }

    /// REQ-019 (idempotence) : ré-appliquer la même règle d'expéditeur (même
    /// mail, même catégorie cible) deux fois ne crée pas de doublon de
    /// `correction` ni de second exemple few-shot.
    #[test]
    fn correct_sender_idempotent_sur_reapplication_de_la_meme_regle() {
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z"); // category = facture

        let first = correct_sender_with(&mut store, "g1", EmailCategory::Urgent).unwrap();
        assert!(first, "le premier appel doit écrire la correction");
        let second = correct_sender_with(&mut store, "g1", EmailCategory::Urgent).unwrap();
        assert!(!second, "le second appel (même règle) est un no-op");

        let correction_count: i64 = store
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM correction WHERE classification_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(correction_count, 1, "une seule règle, pas de doublon");
        assert_eq!(load_few_shot(&store).unwrap().len(), 1);
    }

    /// Review LOT-V2-21, H-01 : un mail déjà classé par l'IA dans la
    /// catégorie cible, **sans aucune correction préalable**, doit quand
    /// même créer la règle au premier appel — l'ancien critère d'idempotence
    /// (comparer `classification.category` courante à la cible) traitait ce
    /// cas comme un no-op silencieux, empêchant la règle d'expéditeur
    /// d'exister jamais pour ce mail.
    #[test]
    fn correct_sender_mail_deja_classe_par_l_ia_dans_la_categorie_cible_cree_quand_meme_la_regle() {
        let (_dir, mut store) = setup();
        // `seed_classified` classe déjà le mail en 'facture', sans aucune
        // ligne `correction` : exactement le scénario « l'IA a bien classé
        // ce mail, je veux renforcer ce comportement pour cet expéditeur ».
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z");

        let changed = correct_sender_with(&mut store, "g1", EmailCategory::Facture).unwrap();
        assert!(
            changed,
            "le premier appel sur un mail déjà bien classé par l'IA doit créer la règle, pas être un no-op"
        );

        let correction_count: i64 = store
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM correction WHERE classification_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(correction_count, 1, "la règle doit être persistée");

        let examples = load_few_shot(&store).unwrap();
        assert_eq!(examples.len(), 1, "l'exemple few-shot doit être injecté");
        assert_eq!(examples[0].category, EmailCategory::Facture);
    }

    /// Review LOT-V2-21, M-01 (collision **intra-session**) : après un
    /// `undo` qui retire la ligne `correction` créée par `correct_sender`,
    /// ré-appliquer légitimement la même règle, **dans le même processus**,
    /// doit laisser une **nouvelle** entrée de journal distincte — pas
    /// disparaître silencieusement derrière l'ancienne entrée (le journal
    /// est append-only, `undo` ne la supprime jamais). Voir aussi
    /// [`correct_sender_reapplique_apres_undo_et_redemarrage_laisse_une_nouvelle_entree_de_journal`]
    /// pour la variante **inter-lancements** (re-revue), qui a fait tomber le
    /// premier correctif de ce constat (compteur de processus, perdu à
    /// chaque redémarrage) — celui-ci teste que la base reste correcte
    /// même sans redémarrer, désormais grâce à `correction.id AUTOINCREMENT`
    /// (migration 5) plutôt qu'à un compteur en mémoire.
    #[test]
    fn correct_sender_reapplique_apres_undo_laisse_une_nouvelle_entree_de_journal() {
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z"); // facture

        assert!(correct_sender_with(&mut store, "g1", EmailCategory::Urgent).unwrap());
        undo_with(&mut store, "g1").unwrap();
        // Ré-application légitime de la même règle, après annulation : une
        // nouvelle ligne `correction` (id différent) doit être créée...
        assert!(
            correct_sender_with(&mut store, "g1", EmailCategory::Urgent).unwrap(),
            "la ré-application après un undo n'est pas un no-op"
        );

        // ... et les DEUX applications doivent apparaître au journal, sous
        // des cibles distinctes (`{opaque}:urgent:{id}` avec un `id`
        // différent à chaque fois) — avant le correctif, la seconde
        // disparaissait silencieusement derrière la première (cible
        // identique, jamais supprimée par `undo`).
        let entries = journal::list_from(&store).unwrap();
        let corriger_vers_urgent: Vec<&str> = entries
            .iter()
            .filter(|e| e.action == "corriger" && e.target.contains(":urgent:"))
            .map(|e| e.target.as_str())
            .collect();
        assert_eq!(
            corriger_vers_urgent.len(),
            2,
            "les deux applications vers 'urgent' doivent chacune laisser une entrée de journal distincte : {corriger_vers_urgent:?}"
        );
        assert_ne!(
            corriger_vers_urgent[0], corriger_vers_urgent[1],
            "les deux cibles doivent différer (id de correction distinct)"
        );
    }

    /// Review LOT-V2-21, M-01 (collision **inter-lancements**, re-revue du
    /// 2026-10-22) : même scénario que le test ci-dessus, mais avec un
    /// redémarrage simulé de l'application **entre** le `undo` et la
    /// ré-application — en fermant puis rouvrant le `Store` sur le **même
    /// fichier** (nouvelle connexion, nouvelle structure Rust, comme au
    /// lancement d'un nouveau processus ; `secrets` est réutilisé pour
    /// simuler un Trousseau macOS qui, lui, persiste réellement entre deux
    /// lancements — seul le `MemorySecretStore` de test ne persiste pas par
    /// construction).
    ///
    /// C'est exactement la reproduction de la re-revue : un premier
    /// correctif basé sur un compteur de processus en mémoire
    /// (`CORRECTION_APPLY_SEQ`) fermait la collision ci-dessus mais pas
    /// celle-ci (le compteur repartait à `0` au redémarrage, et SQLite
    /// réattribuait le rowid de la ligne `correction` supprimée par `undo` —
    /// `id INTEGER PRIMARY KEY` sans `AUTOINCREMENT`). Ce test échouerait
    /// avec l'ancien correctif et passe avec `correction.id AUTOINCREMENT`
    /// (migration 5) : la garantie vit dans le schéma, pas dans la mémoire
    /// du processus.
    #[test]
    fn correct_sender_reapplique_apres_undo_et_redemarrage_laisse_une_nouvelle_entree_de_journal() {
        let dir = TempDir::new().unwrap();
        let path: PathBuf = dir.path().join("data").join("corrections.db");
        let secrets = MemorySecretStore::new();

        // « Lancement 1. »
        let mut store = Store::open_with(&path, &secrets).unwrap();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z"); // facture
        assert!(correct_sender_with(&mut store, "g1", EmailCategory::Urgent).unwrap());
        undo_with(&mut store, "g1").unwrap();
        // « L'app se ferme » : tout état en mémoire (ex. un compteur de
        // processus) disparaîtrait ici.
        drop(store);

        // « Lancement 2. » Nouvelle connexion sur le même fichier.
        let mut store = Store::open_with(&path, &secrets).unwrap();
        assert!(
            correct_sender_with(&mut store, "g1", EmailCategory::Urgent).unwrap(),
            "la ré-application après un undo suivi d'un redémarrage n'est pas un no-op"
        );

        let entries = journal::list_from(&store).unwrap();
        let corriger_vers_urgent: Vec<&str> = entries
            .iter()
            .filter(|e| e.action == "corriger" && e.target.contains(":urgent:"))
            .map(|e| e.target.as_str())
            .collect();
        assert_eq!(
            corriger_vers_urgent.len(),
            2,
            "les deux applications vers 'urgent', séparées par un redémarrage, doivent chacune laisser une entrée de journal distincte : {corriger_vers_urgent:?}"
        );
        assert_ne!(
            corriger_vers_urgent[0], corriger_vers_urgent[1],
            "les deux cibles doivent différer même après un redémarrage (AUTOINCREMENT, jamais un compteur en mémoire)"
        );
    }

    /// Review LOT-V2-21, M-02 : la mutation (`correction` + `classification`)
    /// et l'entrée de journal sont écrites dans la MÊME transaction —
    /// preuve structurelle : si cette transaction n'est jamais committée
    /// (rollback, équivalent à un échec survenant après les deux écritures
    /// mais avant la validation finale), NI la mutation NI l'entrée de
    /// journal ne doivent persister. Avant le correctif, l'écriture de
    /// journal se faisait sur une instruction séparée après le commit de la
    /// mutation : un tel rollback aurait laissé la mutation seule persister.
    #[test]
    fn mutation_et_journal_sont_atomiques_rollback_ne_laisse_aucune_trace() {
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z"); // facture

        {
            let tx = store.conn_mut().transaction().unwrap();
            let lookup = lookup_classification_for_gmail_id(&tx, "g1").unwrap();
            let correction_id =
                insert_correction_and_update_category(&tx, &lookup, "urgent").unwrap();
            record_once_in_tx(&tx, "corriger", &format!("test:{correction_id}")).unwrap();
            // `tx` est droppée ici sans `commit()` : rollback explicite,
            // simulant un échec survenant juste avant la validation finale.
        }

        let correction_count: i64 = store
            .conn()
            .query_row("SELECT COUNT(*) FROM correction", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            correction_count, 0,
            "le rollback doit annuler la correction"
        );

        let category: String = store
            .conn()
            .query_row(
                "SELECT category FROM classification WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            category, "facture",
            "le rollback doit aussi annuler la mise à jour de catégorie"
        );

        let journal_count: i64 = store
            .conn()
            .query_row("SELECT COUNT(*) FROM journal", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            journal_count, 0,
            "le rollback doit annuler l'entrée de journal : elle vit dans la même transaction"
        );
    }

    /// `correct_sender_with` revalide `new_category` indépendamment de
    /// l'appelant (même défense en profondeur que `correct_classification_with`).
    #[test]
    fn correct_sender_repli_refuse_par_le_coeur_synchrone() {
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z");
        let err = correct_sender_with(&mut store, "g1", EmailCategory::AVerifier).unwrap_err();
        assert!(matches!(err, AppError::Inference(_)), "{err:?}");
    }

    /// Même erreur uniforme que `correct_classification_with` pour un mail
    /// inexistant ou pas encore classé.
    #[test]
    fn correct_sender_mail_introuvable_renvoie_une_erreur_claire() {
        let (_dir, mut store) = setup();
        let err = correct_sender_with(&mut store, "inconnu", EmailCategory::Facture).unwrap_err();
        assert!(matches!(err, AppError::Store(_)));
    }

    // -----------------------------------------------------------------------
    // LOT-V2-21 : « Annuler » (`undo_with`)
    // -----------------------------------------------------------------------

    /// AC-V2-095 / REQ-019 crit. 3 (volet « Annuler ») : la catégorie
    /// précédente est restaurée et l'exemple few-shot ajouté par le
    /// déplacement est retiré — pour ne pas polluer l'apprentissage avec une
    /// correction annulée.
    #[test]
    fn undo_restaure_la_categorie_et_retire_le_few_shot() {
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z"); // category = facture
        correct_classification_with(&mut store, "g1", EmailCategory::Urgent).unwrap();
        assert_eq!(load_few_shot(&store).unwrap().len(), 1);

        let undone_id = undo_with(&mut store, "g1").unwrap();
        assert!(undone_id > 0);

        let category: String = store
            .conn()
            .query_row(
                "SELECT category FROM classification WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(category, "facture", "catégorie précédente restaurée");

        let correction_count: i64 = store
            .conn()
            .query_row("SELECT COUNT(*) FROM correction", [], |r| r.get(0))
            .unwrap();
        assert_eq!(correction_count, 0, "la ligne de correction est retirée");
        assert!(
            load_few_shot(&store).unwrap().is_empty(),
            "le few-shot annulé ne doit plus être réinjecté"
        );
    }

    /// Aucun déplacement récent pour ce mail → erreur typée « rien à
    /// annuler », sans écriture.
    #[test]
    fn undo_sans_deplacement_renvoie_une_erreur_typee() {
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z");

        let err = undo_with(&mut store, "g1").unwrap_err();
        assert!(matches!(err, AppError::Store(_)));

        // Toujours la catégorie d'origine, aucune ligne touchée.
        let category: String = store
            .conn()
            .query_row(
                "SELECT category FROM classification WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(category, "facture");
    }

    /// Mail jamais classé (gmail_id inconnu) → même erreur typée, pas de
    /// panique.
    #[test]
    fn undo_mail_inconnu_renvoie_une_erreur_typee() {
        let (_dir, mut store) = setup();
        let err = undo_with(&mut store, "inconnu").unwrap_err();
        assert!(matches!(err, AppError::Store(_)));
    }

    /// Idempotence/robustesse des rappels successifs (invariant transverse
    /// du lot) : chaque appel défait un déplacement de plus, en remontant
    /// l'historique, jamais la même ligne deux fois ; une fois l'historique
    /// épuisé, l'erreur typée est renvoyée de façon stable (pas de panique,
    /// pas de corruption).
    #[test]
    fn undo_chaine_l_historique_puis_echoue_proprement_une_fois_epuise() {
        let (_dir, mut store) = setup();
        seed_classified(&store, "g1", 1, "2026-10-04T10:00:00Z"); // facture
        correct_classification_with(&mut store, "g1", EmailCategory::Urgent).unwrap();
        // Force un ordre de création distinct entre les deux corrections.
        store
            .conn()
            .execute(
                "UPDATE correction SET created_at = '2026-10-04T10:00:01Z' WHERE id = 1",
                [],
            )
            .unwrap();
        correct_sender_with(&mut store, "g1", EmailCategory::Newsletter).unwrap();
        store
            .conn()
            .execute(
                "UPDATE correction SET created_at = '2026-10-04T10:00:02Z' WHERE id = 2",
                [],
            )
            .unwrap();

        // 1er appel : défait urgent → newsletter, remonte à 'urgent'.
        let first_undone = undo_with(&mut store, "g1").unwrap();
        let category_after_first: String = store
            .conn()
            .query_row(
                "SELECT category FROM classification WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(category_after_first, "urgent");

        // 2e appel : défait facture → urgent, remonte à 'facture' (ligne
        // différente de la première, jamais la même deux fois).
        let second_undone = undo_with(&mut store, "g1").unwrap();
        assert_ne!(first_undone, second_undone);
        let category_after_second: String = store
            .conn()
            .query_row(
                "SELECT category FROM classification WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(category_after_second, "facture");

        // 3e appel : plus rien à annuler → erreur typée stable, pas de
        // panique, catégorie inchangée.
        let err = undo_with(&mut store, "g1").unwrap_err();
        assert!(matches!(err, AppError::Store(_)));
        let category_after_third: String = store
            .conn()
            .query_row(
                "SELECT category FROM classification WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(category_after_third, "facture");
    }
}
