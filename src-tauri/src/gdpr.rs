//! Droits RGPD : export, purge complète, rétention paramétrable (REQ-031) —
//! M1. Propriétaire : LOT-23.6.
//!
//! - [`export_data`] : sérialise les tables déjà minimisées (`email_meta`,
//!   `classification`, `correction`, `rule`, `journal`, `exclusion` — telles
//!   que stockées, LOT-04) vers un fichier JSON `0600` sous
//!   `data_dir()/gdpr/exports/`, chemin absolu renvoyé (droit d'accès /
//!   portabilité, AC crit. 1). `account` n'est volontairement
//!   **pas** exportée par cette commande : le lot ne couvre que « métadonnées,
//!   classifications, corrections, règles, journal, exclusions » (périmètre
//!   explicite de REQ-031) ; aucune de ces 6 tables ne porte de colonne secrète
//!   (schéma LOT-04 — les secrets vivent exclusivement au Trousseau,
//!   `crate::keychain`), donc rien à filtrer ligne à ligne.
//! - [`purge_all_data`] : droit à l'effacement (AC-056) — réutilise
//!   [`crate::store::purge_default`], déjà testé par LOT-04. Ne touche pas aux
//!   tokens OAuth (`disconnect_gmail` est un autre geste, hors périmètre ici).
//! - [`get_retention_days`] / [`set_retention_days`] : seuil persisté dans
//!   `app_setting` (clé `retention.days`), défaut
//!   [`crate::store::DEFAULT_RETENTION_DAYS`] (90 j).
//! - [`run_startup_tasks`] : accroché une fois par `lib.rs::run` (LOT-22.0,
//!   seul point d'accroche, jamais modifié ici) ; lit le seuil puis appelle
//!   [`crate::store::Store::purge_older_than`] (AC-057) — étendu LOT-V2-08
//!   (SPEC-V2 REQ-031) aux `draft_record` anciens (purgés par leur propre
//!   ancienneté, pas seulement via la cascade FK d'un `email_meta` purgé) ;
//!   `style_profile` n'est volontairement jamais purgé par rétention (ligne
//!   unique versionnée, pas une donnée historique datée). Best-effort : toute
//!   erreur est journalée (`tracing::warn!`, jamais le détail d'une `AppError`
//!   au-delà de son `kind` — REQ-029) et absorbée, jamais propagée à l'UI.
//!
//! # Seam d'injection (jamais le vrai Trousseau/dossier en test)
//! Comme [`crate::oauth`] (`connect_in`/`get_account_in` vs. les commandes IPC
//! `connect_gmail`/`get_account`), chaque opération a une
//! variante `_in`/`_impl` privée paramétrée par un chemin de base et un
//! `&dyn SecretStore` injectés. Les fonctions publiques (contrat IPC gelé par
//! LOT-22.0) composent ces variantes avec [`crate::store::db_path`] +
//! [`crate::store::system_secrets`] (Trousseau réel par défaut, avec repli
//! fichier permanent — LOT-V2-04b). Les tests de ce module n'appellent
//! **jamais** les fonctions publiques : ils exercent exclusivement les
//! variantes `_in`/`_impl` avec un répertoire temporaire et
//! [`crate::keychain::MemorySecretStore`] — aucune écriture dans
//! `~/Library/Application Support` ni dans le vrai Trousseau macOS pendant
//! `cargo test`.

use std::path::Path;

use rusqlite::types::ValueRef;
use serde_json::{Map, Value};

use crate::error::{AppError, AppResult};
use crate::keychain::SecretStore;
use crate::store::{self, Store};

/// Clé `app_setting.key` du seuil de rétention (REQ-031 crit. 2).
const RETENTION_SETTING_KEY: &str = "retention.days";

/// Tables exportées par [`export_data`] : métadonnées, classifications,
/// corrections, règles, journal, exclusions, et depuis la V2 profil de style
/// et brouillons (SPEC-V2 REQ-031). Ordre sans importance (lecture seule,
/// aucune contrainte FK à respecter).
const EXPORTED_TABLES: [&str; 8] = [
    "email_meta",
    "classification",
    "correction",
    "rule",
    "journal",
    "exclusion",
    "style_profile",
    "draft_record",
];

fn gdpr_err(msg: &str) -> AppError {
    AppError::Store(msg.to_owned())
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| gdpr_err("Erreur interne lors du traitement des données RGPD."))?
}

// ---------------------------------------------------------------------------
// Export (REQ-031 crit. 1 — droit d'accès / portabilité)
// ---------------------------------------------------------------------------

/// Convertit une valeur SQLite en JSON. Aucune colonne `BLOB` n'existe dans
/// les 6 tables exportées (schéma LOT-04) : le cas `Blob` ne survient jamais
/// en pratique, traité par défense en profondeur plutôt que par `unreachable!`.
fn sql_value_to_json(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => Value::from(i),
        ValueRef::Real(f) => Value::from(f),
        ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Value::String(format!("<blob {} octets>", b.len())),
    }
}

/// Lit toutes les lignes de `table` (nom pris dans la liste interne fixe
/// [`EXPORTED_TABLES`], jamais une entrée utilisateur — pas d'injection SQL).
fn table_to_json(store: &Store, table: &str) -> AppResult<Value> {
    let err = || gdpr_err("Impossible de lire les données locales pour l'export.");
    let mut stmt = store
        .conn()
        .prepare(&format!("SELECT * FROM {table}"))
        .map_err(|_| err())?;
    let columns: Vec<String> = stmt.column_names().into_iter().map(str::to_owned).collect();
    let rows = stmt
        .query_map([], |row| {
            let mut obj = Map::new();
            for (i, col) in columns.iter().enumerate() {
                obj.insert(col.clone(), sql_value_to_json(row.get_ref(i)?));
            }
            Ok(Value::Object(obj))
        })
        .map_err(|_| err())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map(Value::Array)
        .map_err(|_| err())
}

fn restrict_permissions(path: &Path) -> AppResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|_| gdpr_err("Impossible de protéger le fichier d'export."))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn unix_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Variante injectable de [`export_data`] : écrit l'export sous `export_dir`
/// (créé si absent), permissions `0600`, renvoie le chemin absolu.
fn export_data_in(
    db_path: &Path,
    secrets: &dyn SecretStore,
    export_dir: &Path,
) -> AppResult<String> {
    let store = Store::open_with(db_path, secrets)?;
    let exported_at: String = store
        .conn()
        .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ','now')", [], |r| {
            r.get(0)
        })
        .map_err(|_| gdpr_err("Impossible d'horodater l'export."))?;

    let mut doc = Map::new();
    doc.insert("exported_at".to_owned(), Value::String(exported_at));
    for table in EXPORTED_TABLES {
        doc.insert(table.to_owned(), table_to_json(&store, table)?);
    }

    std::fs::create_dir_all(export_dir)
        .map_err(|_| gdpr_err("Impossible de créer le dossier d'export."))?;
    let path = export_dir.join(format!("locamail-export-{}.json", unix_millis()));
    let json = serde_json::to_vec_pretty(&Value::Object(doc))
        .map_err(|_| gdpr_err("Impossible de sérialiser l'export."))?;
    std::fs::write(&path, &json)
        .map_err(|_| gdpr_err("Impossible d'écrire le fichier d'export."))?;
    restrict_permissions(&path)?;
    let absolute = std::fs::canonicalize(&path)
        .map_err(|_| gdpr_err("Impossible de résoudre le chemin de l'export."))?;
    Ok(absolute.to_string_lossy().into_owned())
}

/// Exporte les données locales de l'utilisateur dans un fichier ; renvoie son
/// chemin absolu (REQ-031 crit. 1, droit d'accès/portabilité).
pub async fn export_data() -> AppResult<String> {
    blocking(|| {
        let dir = store::data_dir()?.join("gdpr").join("exports");
        export_data_in(&store::db_path()?, &store::system_secrets()?, &dir)
    })
    .await
}

// ---------------------------------------------------------------------------
// Purge complète (REQ-031 crit. 1 — droit à l'effacement, AC-056)
// ---------------------------------------------------------------------------

/// Variante injectable de [`purge_all_data`], utilisée **uniquement** par les
/// tests de ce module : même primitive que [`crate::store::purge_default`]
/// (`store::purge_all`), avec chemin/Trousseau injectés plutôt que les
/// valeurs système, pour ne jamais toucher le vrai Trousseau pendant
/// `cargo test`. N'existe qu'en build de test (`#[cfg(test)]`) : jamais
/// compilée en production, donc jamais un second chemin d'appel réel de la
/// purge (seul [`purge_all_data`] l'est).
#[cfg(test)]
fn purge_all_data_in(db_path: &Path, secrets: &dyn SecretStore) -> AppResult<()> {
    store::purge_all(db_path, secrets)
}

/// Purge l'intégralité des données locales (droit à l'effacement, REQ-031
/// crit. 1). Idempotente (hérité de [`crate::store::purge_default`]) ; ne
/// touche pas aux tokens OAuth (c'est `disconnect_gmail`).
pub async fn purge_all_data() -> AppResult<()> {
    blocking(store::purge_default).await
}

// ---------------------------------------------------------------------------
// Rétention paramétrable (REQ-031 crit. 2, AC-057)
// ---------------------------------------------------------------------------

fn get_retention_days_in(db_path: &Path, secrets: &dyn SecretStore) -> AppResult<u32> {
    let store = Store::open_with(db_path, secrets)?;
    let existing: Option<String> = store
        .read_setting(RETENTION_SETTING_KEY)
        .map_err(|_| gdpr_err("Impossible de lire le réglage de rétention."))?;
    // Valeur absente (installation neuve) ou corrompue (ligne illisible comme
    // un entier) : repli sur le défaut, même philosophie fail-safe que
    // `store::telemetry_setting::parse_bool`.
    Ok(existing
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(store::DEFAULT_RETENTION_DAYS))
}

fn set_retention_days_in(db_path: &Path, secrets: &dyn SecretStore, days: u32) -> AppResult<()> {
    let store = Store::open_with(db_path, secrets)?;
    store
        .upsert_setting(RETENTION_SETTING_KEY, &days.to_string())
        .map_err(|_| gdpr_err("Impossible d'enregistrer le réglage de rétention."))
}

/// Nombre de jours de rétention avant purge automatique (REQ-031 crit. 2).
/// Défaut [`store::DEFAULT_RETENTION_DAYS`] (90) tant qu'aucune valeur n'a
/// été réglée.
pub async fn get_retention_days() -> AppResult<u32> {
    blocking(|| get_retention_days_in(&store::db_path()?, &store::system_secrets()?)).await
}

/// Paramètre la rétention avant purge automatique.
pub async fn set_retention_days(days: u32) -> AppResult<()> {
    blocking(move || set_retention_days_in(&store::db_path()?, &store::system_secrets()?, days))
        .await
}

// ---------------------------------------------------------------------------
// Purge automatique au démarrage (REQ-031 crit. 2, AC-057)
// ---------------------------------------------------------------------------

/// Variante injectable de la tâche de démarrage : lit le seuil puis purge.
/// Utilisée par les tests ; la variante réelle ([`run_startup_tasks`])
/// compose cette fonction avec le chemin/Trousseau de production.
fn run_startup_tasks_in(db_path: &Path, secrets: &dyn SecretStore) -> AppResult<()> {
    let days = get_retention_days_in(db_path, secrets)?;
    let mut store = Store::open_with(db_path, secrets)?;
    store.purge_older_than(days)?;
    Ok(())
}

/// Tâches exécutées une fois au démarrage de l'application (purge auto > seuil
/// de rétention, REQ-031 crit. 2). Best-effort non bloquant : toute erreur est
/// journalée (`kind` uniquement — jamais le message brut, REQ-029) et
/// absorbée, jamais propagée à l'UI (toujours `Ok(())`).
pub fn run_startup_tasks() -> AppResult<()> {
    if let Err(e) = run_startup_tasks_in(&store::db_path()?, &store::system_secrets()?) {
        tracing::warn!(
            target: "gdpr",
            kind = ?e.kind(),
            "purge automatique au démarrage ignorée (best-effort)"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::MemorySecretStore;
    use tempfile::TempDir;

    /// Jeu de données minimal couvrant les 6 tables exportées + la table
    /// parente requise par les FK (`account`) — cette dernière n'est
    /// volontairement jamais lue par `export_data_in` (hors périmètre
    /// REQ-031 de ce lot).
    fn seed(store: &Store) {
        store
            .conn()
            .execute_batch(
                "INSERT INTO account (id, email, status, created_at, updated_at)
                   VALUES (1, 'user@example.com', 'connected', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                 INSERT INTO email_meta (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
                   VALUES (1, 1, 'g1', 'x@example.com', 'Objet de test', '2026-01-01T09:00:00Z', 100, '2026-01-01T10:00:00Z');
                 INSERT INTO classification (id, email_meta_id, category, confidence, summary, needs_reply, classified_at)
                   VALUES (1, 1, 'facture', 0.9, 'Résumé de test', 0, '2026-01-01T10:00:00Z');
                 INSERT INTO correction (id, classification_id, old_category, new_category, few_shot_example, created_at)
                   VALUES (1, 1, 'facture', 'info', 'exemple few-shot de test', '2026-01-01T10:05:00Z');
                 INSERT INTO rule (id, account_id, category, rule_text, created_at, updated_at)
                   VALUES (1, 1, 'facture', 'si le sujet contient \"facture\"', '2026-01-01T10:00:00Z', '2026-01-01T10:00:00Z');
                 INSERT INTO journal (id, classification_id, action, target, reversible, created_at)
                   VALUES (1, 1, 'classify', 'facture', 1, '2026-01-01T10:00:00Z');
                 INSERT INTO exclusion (id, account_id, kind, value, created_at)
                   VALUES (1, 1, 'sender', 'spam@example.com', '2026-01-01T10:00:00Z');",
            )
            .unwrap();
    }

    fn setup() -> (TempDir, std::path::PathBuf, MemorySecretStore) {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("data").join(store::DB_FILE_NAME);
        (dir, db_path, MemorySecretStore::new())
    }

    /// Jeu de données V2 (LOT-V2-08, SPEC-V2 REQ-031 étendu) : un
    /// `style_profile` et un `draft_record`, rattachés au compte/mail déjà
    /// posés par [`seed`]. Séparé de `seed` (plutôt que fusionné) pour ne pas
    /// changer les attentes des tests V1 déjà en place (ex. tableaux vides
    /// attendus dans `export_ecrit_un_fichier_non_vide_0600_avec_chemin_absolu`).
    fn seed_style_and_draft(store: &Store) {
        store
            .conn()
            .execute_batch(
                "INSERT INTO style_profile (id, account_id, tone, signature, created_at, updated_at)
                   VALUES (1, 1, 'formel', 'Jean Martin', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                 INSERT INTO draft_record (id, email_meta_id, draft_text, status, created_at, updated_at)
                   VALUES (1, 1, 'Bonjour, voici le brouillon de test.', 'created', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');",
            )
            .unwrap();
    }

    // -- Export -------------------------------------------------------------

    #[test]
    fn export_ecrit_un_fichier_non_vide_0600_avec_chemin_absolu() {
        let (dir, db_path, secrets) = setup();
        seed(&Store::open_with(&db_path, &secrets).unwrap());
        let export_dir = dir.path().join("exports");

        let path = export_data_in(&db_path, &secrets, &export_dir).unwrap();
        let path = Path::new(&path);
        assert!(path.is_absolute());
        let bytes = std::fs::read(path).unwrap();
        assert!(!bytes.is_empty());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let parsed: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed["email_meta"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["classification"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["correction"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["rule"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["journal"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["exclusion"].as_array().unwrap().len(), 1);
        // V2 (REQ-031) : profil de style et brouillons exportés, vides ici.
        assert!(parsed["style_profile"].as_array().unwrap().is_empty());
        assert!(parsed["draft_record"].as_array().unwrap().is_empty());
        // `account` hors périmètre de l'export.
        assert!(parsed.get("account").is_none());
    }

    /// Scanne le contenu brut de l'export : aucun secret, aucun token, aucune
    /// clé SQLCipher — même si le schéma actuel ne porte structurellement
    /// aucune de ces colonnes, ce test protège contre une régression future.
    #[test]
    fn export_ne_contient_aucun_secret_ni_cle_sqlcipher() {
        let (dir, db_path, secrets) = setup();
        let store = Store::open_with(&db_path, &secrets).unwrap();
        seed(&store);
        // Clé SQLCipher réellement générée au premier accès (`open_with`) :
        // sa forme hexadécimale ne doit jamais apparaître dans l'export.
        let db_key = crate::keychain::get_db_key_in(&secrets).unwrap().unwrap();
        drop(store);
        let export_dir = dir.path().join("exports");

        let path = export_data_in(&db_path, &secrets, &export_dir).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lower = text.to_lowercase();

        assert!(!lower.contains(db_key.to_hex().as_str()));
        for forbidden in ["client_secret", "access_token", "refresh_token", "ya29."] {
            assert!(!lower.contains(forbidden), "fuite détectée : {forbidden}");
        }
    }

    #[test]
    fn deux_exports_produisent_deux_fichiers_distincts() {
        let (dir, db_path, secrets) = setup();
        seed(&Store::open_with(&db_path, &secrets).unwrap());
        let export_dir = dir.path().join("exports");

        let p1 = export_data_in(&db_path, &secrets, &export_dir).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let p2 = export_data_in(&db_path, &secrets, &export_dir).unwrap();
        assert_ne!(p1, p2);
        assert!(Path::new(&p1).exists());
        assert!(Path::new(&p2).exists());
    }

    // -- Purge complète (AC-056) --------------------------------------------

    #[test]
    fn purge_all_data_supprime_puis_reouverture_vide_idempotente() {
        let (_dir, db_path, secrets) = setup();
        seed(&Store::open_with(&db_path, &secrets).unwrap());
        assert!(db_path.exists());

        purge_all_data_in(&db_path, &secrets).unwrap();
        assert!(!db_path.exists());
        assert!(secrets.is_empty());

        // Seconde purge : idempotente, pas d'erreur.
        purge_all_data_in(&db_path, &secrets).unwrap();

        // Réouverture après purge = base neuve, vide.
        let reopened = Store::open_with(&db_path, &secrets).unwrap();
        let n: i64 = reopened
            .conn()
            .query_row("SELECT count(*) FROM email_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }

    /// LOT-V2-08 (AC-V2-043, REQ-031 étendu) : `purge_all_data` supprime
    /// aussi le profil de style et les enregistrements de brouillons, pas
    /// seulement les 6 tables V1 — idempotent, réouverture vide.
    #[test]
    fn purge_all_data_supprime_aussi_style_profile_et_draft_record() {
        let (_dir, db_path, secrets) = setup();
        {
            let store = Store::open_with(&db_path, &secrets).unwrap();
            seed(&store);
            seed_style_and_draft(&store);
        }

        purge_all_data_in(&db_path, &secrets).unwrap();
        assert!(!db_path.exists());

        // Seconde purge : idempotente, pas d'erreur.
        purge_all_data_in(&db_path, &secrets).unwrap();

        let reopened = Store::open_with(&db_path, &secrets).unwrap();
        let style_count: i64 = reopened
            .conn()
            .query_row("SELECT count(*) FROM style_profile", [], |r| r.get(0))
            .unwrap();
        let draft_count: i64 = reopened
            .conn()
            .query_row("SELECT count(*) FROM draft_record", [], |r| r.get(0))
            .unwrap();
        assert_eq!(style_count, 0, "le profil de style doit avoir disparu");
        assert_eq!(
            draft_count, 0,
            "les enregistrements de brouillon doivent avoir disparu"
        );
    }

    // -- Rétention paramétrable (AC-057) -------------------------------------

    #[test]
    fn retention_par_defaut_90_jours_sur_installation_neuve() {
        let (_dir, db_path, secrets) = setup();
        assert_eq!(
            get_retention_days_in(&db_path, &secrets).unwrap(),
            store::DEFAULT_RETENTION_DAYS
        );
    }

    #[test]
    fn set_retention_days_persiste_et_est_relu() {
        let (_dir, db_path, secrets) = setup();
        set_retention_days_in(&db_path, &secrets, 30).unwrap();
        assert_eq!(get_retention_days_in(&db_path, &secrets).unwrap(), 30);
        // Remplacement (ON CONFLICT) plutôt que doublon.
        set_retention_days_in(&db_path, &secrets, 45).unwrap();
        assert_eq!(get_retention_days_in(&db_path, &secrets).unwrap(), 45);
    }

    #[test]
    fn run_startup_tasks_respecte_le_seuil_parametre() {
        let (_dir, db_path, secrets) = setup();
        let store = Store::open_with(&db_path, &secrets).unwrap();
        seed(&store);
        // Un second mail pour couvrir les deux bornes temporelles (AC-057) :
        // id=1 (seedé ci-dessus) à 10 j, id=2 à 40 j.
        store
            .conn()
            .execute_batch(
                "INSERT INTO email_meta (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
                   VALUES (2, 1, 'g2', 'x@example.com', 'Vieux', '2020-01-01T00:00:00Z', 1,
                           strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-40 days'));",
            )
            .unwrap();
        store
            .conn()
            .execute(
                "UPDATE email_meta SET processed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-10 days') WHERE id = 1",
                [],
            )
            .unwrap();
        drop(store);

        set_retention_days_in(&db_path, &secrets, 30).unwrap();
        run_startup_tasks_in(&db_path, &secrets).unwrap();

        let reopened = Store::open_with(&db_path, &secrets).unwrap();
        let remaining: Vec<String> = reopened
            .conn()
            .prepare("SELECT gmail_id FROM email_meta ORDER BY gmail_id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            remaining,
            vec!["g1".to_owned()],
            "le mail à 40 j doit être purgé, celui à 10 j conservé"
        );
    }

    /// LOT-V2-08 (AC-V2-044, REQ-031 étendu) : un `draft_record` ancien est
    /// purgé par la tâche de démarrage même si son `email_meta` parent reste
    /// dans la fenêtre de rétention (pas seulement via la cascade FK d'un
    /// mail supprimé). `style_profile` n'est jamais purgé par la rétention,
    /// même avec un `created_at`/`last_run_at` très ancien (ligne unique
    /// versionnée, pas une donnée historique datée).
    #[test]
    fn run_startup_tasks_purge_les_draft_record_anciens_independamment_du_mail_parent() {
        let (_dir, db_path, secrets) = setup();
        let store = Store::open_with(&db_path, &secrets).unwrap();
        seed(&store);
        store
            .conn()
            .execute_batch(
                "INSERT INTO draft_record (id, email_meta_id, draft_text, status, created_at, updated_at)
                   VALUES (1, 1, 'Ancien brouillon jamais finalisé.', 'created',
                           strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-120 days'),
                           strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-120 days'));
                 INSERT INTO draft_record (id, email_meta_id, draft_text, status, created_at, updated_at)
                   VALUES (2, 1, 'Brouillon récent.', 'created',
                           strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-5 days'),
                           strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-5 days'));
                 INSERT INTO style_profile (id, account_id, created_at, updated_at, last_run_at)
                   VALUES (1, 1, strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-120 days'),
                           strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-120 days'),
                           strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-120 days'));",
            )
            .unwrap();
        // Le mail parent (id=1, seedé par `seed`) reste récent : isole
        // l'effet de la purge sur `draft_record` lui-même.
        store
            .conn()
            .execute(
                "UPDATE email_meta SET processed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = 1",
                [],
            )
            .unwrap();
        drop(store);

        set_retention_days_in(&db_path, &secrets, 90).unwrap();
        run_startup_tasks_in(&db_path, &secrets).unwrap();

        let reopened = Store::open_with(&db_path, &secrets).unwrap();
        let draft_ids: Vec<i64> = reopened
            .conn()
            .prepare("SELECT id FROM draft_record ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            draft_ids,
            vec![2],
            "le brouillon de -120 jours doit être purgé malgré un mail parent récent ; celui de -5 jours doit rester"
        );
        let style_count: i64 = reopened
            .conn()
            .query_row("SELECT count(*) FROM style_profile", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            style_count, 1,
            "style_profile (ligne unique versionnée) n'est jamais purgé par la rétention"
        );
    }

    #[test]
    fn run_startup_tasks_est_best_effort_jamais_bloquant() {
        // Base absente + Trousseau vide : `Store::open_with` la crée (premier
        // accès) ; la tâche ne doit jamais faire échouer le démarrage.
        let (_dir, db_path, secrets) = setup();
        run_startup_tasks_in(&db_path, &secrets).unwrap();
    }
}
