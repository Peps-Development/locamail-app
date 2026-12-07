//! Base locale chiffrée SQLCipher (REQ-028). Propriétaire : LOT-04.
//!
//! - La clé (256 bits aléatoires) vit au Trousseau (`crate::keychain`) par
//!   défaut, jamais écrite en clair sur disque ; elle est passée à SQLCipher
//!   en clé brute (`PRAGMA key = "x'…'"`). [`system_secrets`] résout le
//!   backend de production — Trousseau avec repli **permanent** sur un
//!   stockage fichier protégé dès la première panne non-absente
//!   (LOT-V2-04b, voir `crate::keychain::FallbackSecretStore`).
//! - Ouverture d'une base **neuve** : échoue explicitement (`AppError::Store`)
//!   si la clé fournie est fausse ou si la bibliothèque n'est pas SQLCipher.
//!   Ouverture d'une base **existante** dont la clé est introuvable (Trousseau
//!   cassé, ou jamais écrite) : jamais de suppression silencieuse — la base
//!   est mise en quarantaine (renommée `*.unreadable-<horodatage>`) et une
//!   base neuve avec une nouvelle clé est ouverte à sa place (LOT-V2-04b,
//!   recovery — voir [`Store::open_with`]).
//! - Schéma §7.3 dans [`schema`], migrations versionnées dans [`migrations`].
//! - Purge complète (désinstallation / droit à l'effacement) : [`purge_all`]
//!   — supprime aussi le stockage fichier de repli et son marqueur de
//!   bascule s'ils existent (LOT-V2-04b).
//!   Crochet de purge > 90 jours : [`Store::purge_older_than`] (REQ-031, M1 ;
//!   étendu LOT-V2-08 aux `draft_record` anciens — jamais `style_profile`,
//!   ligne unique versionnée).

pub mod migrations;
pub mod schema;
pub mod telemetry_setting;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::keychain::{self, DbKey, SecretStore};

/// Identifiant d'application (répertoire de données macOS).
pub const APP_IDENTIFIER: &str = "fr.locamail.app";

/// Nom du fichier de base dans le répertoire de données.
pub const DB_FILE_NAME: &str = "locamail.db";

/// Rétention par défaut avant purge automatique (REQ-031, paramétrable).
pub const DEFAULT_RETENTION_DAYS: u32 = 90;

/// Délai d'attente SQLite avant `SQLITE_BUSY` (millisecondes — Review M1,
/// M-03) : la boucle de sync périodique et les commandes IPC d'écriture
/// ouvrent chacune leur propre connexion SQLCipher ; sans `busy_timeout`,
/// une connexion qui trouve la base verrouillée par l'autre échoue
/// immédiatement au lieu d'attendre que la transaction en cours se termine.
pub const BUSY_TIMEOUT_MS: u32 = 5_000;

fn store_err(msg: &str) -> AppError {
    AppError::Store(msg.to_owned())
}

/// Sous-dossier du stockage fichier protégé (repli Trousseau → fichier,
/// LOT-V2-04b) sous [`data_dir`]. Contient aussi le marqueur de bascule
/// (`crate::keychain::FALLBACK_MARKER_FILE_NAME`).
const FALLBACK_SECRETS_DIR_NAME: &str = "secrets";

/// Nom du fichier de verrou exclusif (H3, revue LOT-V2-04b) posé dans le
/// dossier de la base pendant [`Store::open_with`].
const OPEN_LOCK_FILE_NAME: &str = "store.lock";

/// Verrou in-process sérialisant tout [`Store::open_with`] (H3, revue
/// LOT-V2-04b) : chaque commande IPC ouvre sa propre connexion `Store`
/// éphémère (voir module doc) ; sans ce verrou, deux appels concurrents qui
/// trouvent tous les deux la base existante illisible pourraient tous les
/// deux tenter de la mettre en quarantaine (un seul y arrive, l'autre
/// échouerait sur un renommage impossible) ou l'un pourrait ouvrir la base
/// neuve de l'autre avant que sa clé ne soit entièrement enregistrée.
static OPEN_LOCK: Mutex<()> = Mutex::new(());

/// Verrou exclusif sur disque (`store.lock`, dans le dossier de la base),
/// actif pour la durée de vie du garde retourné. Complète [`OPEN_LOCK`]
/// (in-process) pour le cas, improbable mais possible, de deux processus de
/// l'app ouvrant la même base en même temps. Libéré automatiquement (verrou
/// consultatif du système) à la fermeture du descripteur de fichier — pas de
/// déverrouillage explicite nécessaire.
struct OpenFileLock {
    #[allow(dead_code)]
    file: std::fs::File,
}

fn acquire_open_file_lock(dir: &Path) -> AppResult<OpenFileLock> {
    let err = || store_err("Impossible de verrouiller l'ouverture de la base locale.");
    create_private_dir(dir)?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(OPEN_LOCK_FILE_NAME))
        .map_err(|_| err())?;
    file.lock().map_err(|_| err())?;
    Ok(OpenFileLock { file })
}

/// [`SecretStore`] de production (REQ-008) : Trousseau macOS par défaut, avec
/// repli **permanent** sur un stockage fichier protégé
/// (`data_dir()/secrets/`) dès la première erreur Trousseau autre que « item
/// absent » (refus, annulation, échec d'authentification — Trousseau cassé
/// en boucle, LOT-V2-04b). Voir `crate::keychain::FallbackSecretStore`.
pub fn system_secrets() -> AppResult<keychain::FallbackSecretStore> {
    Ok(keychain::FallbackSecretStore::system(
        data_dir()?.join(FALLBACK_SECRETS_DIR_NAME),
    ))
}

/// Répertoire de données de l'application :
/// `~/Library/Application Support/fr.locamail.app`.
/// En test (`cfg(test)` ou feature `testkit`), `LOCAMAIL_TEST_DATA_DIR` le remplace.
pub fn data_dir() -> AppResult<PathBuf> {
    #[cfg(any(test, feature = "testkit"))]
    if let Some(dir) = std::env::var_os(crate::testkit::DATA_DIR_ENV_VAR) {
        return Ok(PathBuf::from(dir));
    }
    let home = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .ok_or_else(|| store_err("Répertoire utilisateur introuvable."))?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join(APP_IDENTIFIER))
}

/// Chemin de la base de production.
pub fn db_path() -> AppResult<PathBuf> {
    Ok(data_dir()?.join(DB_FILE_NAME))
}

/// Fichiers annexes de SQLite (journal, WAL) à supprimer avec la base.
fn sidecar_paths(path: &Path) -> Vec<PathBuf> {
    ["-journal", "-wal", "-shm"]
        .iter()
        .map(|suffix| {
            let mut s = path.as_os_str().to_owned();
            s.push(suffix);
            PathBuf::from(s)
        })
        .collect()
}

/// Base locale ouverte et déchiffrée.
pub struct Store {
    conn: Connection,
    path: PathBuf,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store").field("path", &self.path).finish()
    }
}

impl Store {
    /// Ouvre (ou crée) la base `path` avec la clé `key`, vérifie que SQLCipher
    /// est actif et que la clé est la bonne, active les clés étrangères puis
    /// applique les migrations.
    pub fn open(path: &Path, key: &DbKey) -> AppResult<Self> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_private_dir(parent)?;
        }
        let mut conn =
            Connection::open(path).map_err(|_| store_err("Impossible d'ouvrir la base locale."))?;

        let pragma = Zeroizing::new(format!("PRAGMA key = \"x'{}'\";", key.to_hex().as_str()));
        conn.execute_batch(&pragma)
            .map_err(|_| store_err("Impossible d'appliquer la clé de la base locale."))?;

        let version = cipher_version_of(&conn)?;
        if version.is_empty() {
            return Err(store_err(
                "Le chiffrement de la base locale (SQLCipher) n'est pas disponible.",
            ));
        }
        // Première lecture : échoue (SQLITE_NOTADB) si la clé est fausse.
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
            r.get::<_, i64>(0)
        })
        .map_err(|_| {
            store_err(
                "La base locale ne peut pas être déchiffrée (clé invalide ou fichier corrompu).",
            )
        })?;

        conn.pragma_update(None, "foreign_keys", true)
            .map_err(|_| store_err("Impossible de configurer la base locale."))?;
        conn.pragma_update(None, "secure_delete", true)
            .map_err(|_| store_err("Impossible de configurer la base locale."))?;
        // Review M1, M-03 : laisse une connexion concurrente (boucle de sync
        // vs. commande IPC d'écriture) attendre la fin de la transaction en
        // cours au lieu d'échouer immédiatement par `SQLITE_BUSY`.
        conn.pragma_update(None, "busy_timeout", BUSY_TIMEOUT_MS)
            .map_err(|_| store_err("Impossible de configurer la base locale."))?;
        migrations::migrate(&mut conn)?;
        restrict_file_permissions(path)?;
        // Fichiers annexes SQLite (journal/WAL/SHM) présents : même 0600 que la
        // base (revue vague 4, finding 5).
        for sidecar in sidecar_paths(path).iter().filter(|p| p.exists()) {
            restrict_file_permissions(sidecar)?;
        }

        Ok(Self {
            conn,
            path: path.to_owned(),
        })
    }

    /// Ouvre `path` avec la clé de `secrets`. Si la base n'existe pas encore,
    /// la clé est générée et enregistrée (premier lancement). Si la base
    /// existe mais que la clé est introuvable (Trousseau cassé, bascule de
    /// repli sans copie encore écrite, ou clé jamais enregistrée), la base
    /// devenue illisible n'est **jamais supprimée** : elle est mise en
    /// quarantaine ([`quarantine_unreadable_db`]) et une base neuve, avec une
    /// nouvelle clé, est ouverte à sa place — l'utilisateur reconnecte Gmail
    /// (LOT-V2-04b, recovery).
    ///
    /// Sérialisé (H3, revue LOT-V2-04b) : chaque appel prend [`OPEN_LOCK`]
    /// (in-process) puis [`acquire_open_file_lock`] (sur disque) pour toute la
    /// durée de la fonction — deux appels concurrents sur la même base
    /// illisible ne peuvent donc jamais ni la mettre en quarantaine deux
    /// fois, ni ouvrir une base neuve à moitié écrite par un autre appel.
    pub fn open_with(path: &Path, secrets: &dyn SecretStore) -> AppResult<Self> {
        let _in_process_guard = OPEN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let _file_guard = match path.parent().filter(|p| !p.as_os_str().is_empty()) {
            Some(dir) => Some(acquire_open_file_lock(dir)?),
            None => None,
        };

        if path.exists() {
            if let Some(key) = keychain::get_db_key_in(secrets)? {
                return Self::open(path, &key);
            }
            quarantine_unreadable_db(path)?;
            tracing::warn!(
                target: "store",
                "base locale illisible (clé introuvable) : mise en quarantaine, nouvelle base créée"
            );
        }
        let key = keychain::get_or_create_db_key_in(secrets)?;
        Self::open(path, &key)
    }

    /// Base de production : [`db_path`] + [`system_secrets`] (Trousseau,
    /// avec repli fichier permanent — LOT-V2-04b).
    pub fn open_default() -> AppResult<Self> {
        Self::open_with(&db_path()?, &system_secrets()?)
    }

    /// Chemin du fichier de base.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Connexion SQLCipher déchiffrée (pour les lots consommateurs).
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Connexion mutable (transactions).
    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Valeur d'un réglage `app_setting` (`None` si la clé est absente).
    /// Erreur brute renvoyée telle quelle : chaque appelant la traduit en
    /// son propre message neutre (revue LOT-V2-24c, L-04 — SQL `app_setting`
    /// partagée plutôt que recopiée par module).
    pub fn read_setting(&self, key: &str) -> rusqlite::Result<Option<String>> {
        use rusqlite::OptionalExtension;
        self.conn
            .query_row("SELECT value FROM app_setting WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
    }

    /// Crée ou remplace un réglage `app_setting` (`updated_at` rafraîchi).
    pub fn upsert_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn
            .execute(
                "INSERT INTO app_setting (key, value, created_at, updated_at)
                 VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%SZ','now'), strftime('%Y-%m-%dT%H:%M:%SZ','now'))
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                rusqlite::params![key, value],
            )
            .map(|_| ())
    }

    /// Supprime un réglage `app_setting` (sans effet si la clé est absente).
    pub fn delete_setting(&self, key: &str) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM app_setting WHERE key = ?1", [key])
            .map(|_| ())
    }

    /// `PRAGMA cipher_version` (non vide ⇔ SQLCipher actif).
    pub fn cipher_version(&self) -> AppResult<String> {
        cipher_version_of(&self.conn)
    }

    /// Version du schéma (`PRAGMA user_version`).
    pub fn schema_version(&self) -> AppResult<i64> {
        migrations::current_version(&self.conn)
    }

    /// Crochet de purge (REQ-031, planifié en M1 ; étendu LOT-V2-08 SPEC-V2
    /// REQ-031) : supprime les mails traités et les entrées de journal plus
    /// anciens que `days` jours (cascade vers classification/correction/
    /// journal), **et** les `draft_record` plus anciens que `days` jours par
    /// leur propre `created_at` — pas seulement ceux déjà entraînés par la
    /// cascade FK d'un `email_meta` supprimé : un brouillon ancien rattaché à
    /// un mail *récent* (relancé depuis Gmail, par ex.) est purgé lui aussi.
    /// `style_profile` n'est **jamais** purgé par ce crochet : c'est une ligne
    /// unique versionnée (dérivée, réécrite à chaque analyse), pas une donnée
    /// historique datée au sens de la rétention. Renvoie le nombre de lignes
    /// racines supprimées (mails + journal + brouillons).
    pub fn purge_older_than(&mut self, days: u32) -> AppResult<usize> {
        let modifier = format!("-{days} days");
        let err = || store_err("La purge des données anciennes a échoué.");
        let tx = self.conn.transaction().map_err(|_| err())?;
        let mails = tx
            .execute(
                "DELETE FROM email_meta WHERE julianday(processed_at) < julianday('now', ?1)",
                [&modifier],
            )
            .map_err(|_| err())?;
        let journal = tx
            .execute(
                "DELETE FROM journal WHERE julianday(created_at) < julianday('now', ?1)",
                [&modifier],
            )
            .map_err(|_| err())?;
        let drafts = tx
            .execute(
                "DELETE FROM draft_record WHERE julianday(created_at) < julianday('now', ?1)",
                [&modifier],
            )
            .map_err(|_| err())?;
        tx.commit().map_err(|_| err())?;
        Ok(mails + journal + drafts)
    }
}

fn cipher_version_of(conn: &Connection) -> AppResult<String> {
    use rusqlite::OptionalExtension;
    conn.query_row("PRAGMA cipher_version", [], |r| r.get::<_, String>(0))
        .optional()
        .map(Option::unwrap_or_default)
        .map_err(|_| store_err("Impossible de vérifier le chiffrement de la base locale."))
}

fn create_private_dir(dir: &Path) -> AppResult<()> {
    let err = || store_err("Impossible de créer le répertoire de données.");
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        use std::os::unix::fs::PermissionsExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|_| err())?;
        // `mode` ne s'applique qu'à la création : un dossier préexistant trop
        // ouvert (restauration, umask) est ramené à 0700 (revue vague 4,
        // finding 5). Best-effort si le dossier ne nous appartient pas.
        if let Ok(meta) = std::fs::metadata(dir) {
            if meta.permissions().mode() & 0o077 != 0 {
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir).map_err(|_| err())
    }
}

fn restrict_file_permissions(path: &Path) -> AppResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|_| store_err("Impossible de protéger le fichier de la base locale."))?;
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

/// Met de côté une base devenue illisible (clé introuvable) plutôt que de la
/// supprimer (LOT-V2-04b, recovery) : renomme le fichier de base et ses
/// annexes SQLite en `<nom>.unreadable-<horodatage UTC en millisecondes>`.
/// Best-effort sur les annexes (absentes = no-op) ; un échec du renommage du
/// fichier principal est remonté — on ne doit jamais ouvrir une base neuve au
/// même chemin qu'une base illisible encore présente.
fn quarantine_unreadable_db(path: &Path) -> AppResult<()> {
    let err = || store_err("Impossible de mettre de côté la base locale illisible.");
    let suffix = format!("unreadable-{}", unix_millis());
    let quarantined_name = |p: &Path| -> PathBuf {
        let mut s = p.as_os_str().to_owned();
        s.push(".");
        s.push(&suffix);
        PathBuf::from(s)
    };
    std::fs::rename(path, quarantined_name(path)).map_err(|_| err())?;
    for sidecar in sidecar_paths(path).iter().filter(|p| p.exists()) {
        let _ = std::fs::rename(sidecar, quarantined_name(sidecar));
    }
    Ok(())
}

/// Supprime les bases mises en quarantaine par [`quarantine_unreadable_db`]
/// ainsi que leurs annexes SQLite (H2, revue LOT-V2-04b) : sans ceci, une
/// base devenue illisible après panne Trousseau survivrait indéfiniment à
/// côté de la base neuve recréée à la même place, malgré une demande
/// explicite de suppression complète des données locales (désinstallation,
/// RGPD). Idempotente (dossier absent ou sans quarantaine = no-op).
fn purge_quarantined_dbs(path: &Path) -> AppResult<()> {
    let err = || store_err("Impossible de supprimer les bases mises en quarantaine.");
    let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Ok(());
    };
    let prefixes: Vec<String> = std::iter::once(path.to_owned())
        .chain(sidecar_paths(path))
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_owned))
        .map(|name| format!("{name}.unreadable-"))
        .collect();

    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(err()),
    };
    for entry in entries {
        let entry = entry.map_err(|_| err())?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !prefixes.iter().any(|p| name.starts_with(p.as_str())) {
            continue;
        }
        match std::fs::remove_file(entry.path()) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(err()),
        }
    }
    Ok(())
}

/// Supprime le dossier du stockage fichier de repli (`secrets/`, LOT-V2-04b)
/// s'il existe — items + marqueur de bascule en un seul geste. Idempotent, ne
/// touche jamais le Trousseau (aucune invite possible).
fn purge_fallback_dir(data_dir: &Path) -> AppResult<()> {
    match std::fs::remove_dir_all(data_dir.join(FALLBACK_SECRETS_DIR_NAME)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(store_err(
            "Impossible de supprimer le stockage fichier protégé des secrets.",
        )),
    }
}

/// Purge complète (désinstallation / droit à l'effacement RGPD, REQ-031
/// crit. 1) : supprime le fichier de base et ses fichiers annexes, toute base
/// mise en quarantaine à ce chemin ([`purge_quarantined_dbs`], H2 revue
/// LOT-V2-04b), la clé du Trousseau (ou son équivalent fichier, et une
/// tentative best-effort sur le Trousseau réel même après bascule —
/// [`keychain::purge_db_key_in`], H1 — jamais de nouvelle invite), puis le
/// dossier de repli fichier et son marqueur s'ils existent (LOT-V2-04b).
/// Idempotente. La base doit être fermée (`Store` détruit).
pub fn purge_all(path: &Path, secrets: &dyn SecretStore) -> AppResult<()> {
    let mut files = vec![path.to_owned()];
    files.extend(sidecar_paths(path));
    for f in files {
        match std::fs::remove_file(&f) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(store_err("La suppression des données locales a échoué.")),
        }
    }
    purge_quarantined_dbs(path)?;
    keychain::purge_db_key_in(secrets)?;
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        purge_fallback_dir(dir)?;
    }
    Ok(())
}

/// Purge complète de la base de production ([`system_secrets`] : Trousseau,
/// ou stockage fichier si la bascule a eu lieu).
pub fn purge_default() -> AppResult<()> {
    purge_all(&db_path()?, &system_secrets()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::{MemorySecretStore, DB_KEY_ITEM};
    use tempfile::TempDir;

    const SENTINEL: &str = "SUJET-SENTINELLE-LOT04-7f3a";

    fn seed(store: &Store) {
        let c = store.conn();
        c.execute_batch(&format!(
            "INSERT INTO account (id, email, status, created_at, updated_at)
               VALUES (1, 'a@example.com', 'connected', '2026-09-25T10:00:00Z', '2026-09-25T10:00:00Z');
             INSERT INTO email_meta (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
               VALUES (1, 1, 'g1', 'x@y.fr', '{SENTINEL}', '2026-09-25T09:00:00Z', 1234, '2026-09-25T10:00:00Z');
             INSERT INTO classification (id, email_meta_id, category, confidence, summary, needs_reply, classified_at)
               VALUES (1, 1, 'facture', 0.9, 'Facture', 0, '2026-09-25T10:00:00Z');"
        ))
        .unwrap();
    }

    fn setup() -> (TempDir, PathBuf, MemorySecretStore) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("data").join(DB_FILE_NAME);
        (dir, path, MemorySecretStore::new())
    }

    #[test]
    fn fichier_illisible_sans_la_cle() {
        let (_d, path, secrets) = setup();
        {
            let s = Store::open_with(&path, &secrets).unwrap();
            seed(&s);
        }
        let raw = std::fs::read(&path).unwrap();
        assert!(!raw.starts_with(b"SQLite format 3\0"));
        assert!(!raw
            .windows(SENTINEL.len())
            .any(|w| w == SENTINEL.as_bytes()));

        let plain = Connection::open(&path).unwrap();
        assert!(plain
            .query_row("SELECT count(*) FROM sqlite_master", [], |r| r
                .get::<_, i64>(0))
            .is_err());
    }

    #[test]
    fn mauvaise_cle_refusee_avec_erreur_store() {
        let (_d, path, secrets) = setup();
        drop(Store::open_with(&path, &secrets).unwrap());
        let wrong = DbKey::generate().unwrap();
        assert!(matches!(
            Store::open(&path, &wrong),
            Err(AppError::Store(_))
        ));
    }

    /// LOT-V2-04b (recovery) : avant le hotfix, une base existante sans clé
    /// disponible (Trousseau cassé, ou — ici — une clé jamais écrite dans le
    /// `secrets` injecté) était un échec bloquant (`AppError::Store`). Le
    /// hotfix remplace ce blocage par une mise en quarantaine silencieuse de
    /// l'ancienne base (jamais supprimée) et l'ouverture d'une base neuve
    /// avec une nouvelle clé — l'utilisateur reconnecte simplement Gmail.
    #[test]
    fn base_existante_sans_cle_mise_en_quarantaine_puis_base_neuve() {
        let (_d, path, secrets) = setup();
        seed(&Store::open_with(&path, &secrets).unwrap());
        assert!(path.exists());

        let empty = MemorySecretStore::new();
        let reopened = Store::open_with(&path, &empty).unwrap();
        let n: i64 = reopened
            .conn()
            .query_row("SELECT count(*) FROM email_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "la base de remplacement doit être vide");
        assert!(
            !empty.is_empty(),
            "une nouvelle clé doit être créée pour la base de remplacement"
        );
        drop(reopened);

        // L'ancienne base (chiffrée avec la clé de `secrets`, illisible avec
        // `empty`) n'a pas été supprimée : elle existe sous un nom
        // `*.unreadable-<horodatage>`, dans le même dossier.
        let parent = path.parent().unwrap();
        let quarantined: Vec<_> = std::fs::read_dir(parent)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("unreadable-"))
            .collect();
        assert_eq!(
            quarantined.len(),
            1,
            "l'ancienne base doit être mise en quarantaine, pas supprimée"
        );

        // La clé d'origine (`secrets`) reste valide pour relire l'ancienne
        // base mise en quarantaine, preuve qu'elle n'a pas été altérée.
        let quarantined_path = parent.join(&quarantined[0]);
        let old = Store::open(
            &quarantined_path,
            &keychain::get_db_key_in(&secrets).unwrap().unwrap(),
        )
        .unwrap();
        let old_n: i64 = old
            .conn()
            .query_row("SELECT count(*) FROM email_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(old_n, 1, "les données de l'ancienne base sont préservées");
    }

    #[test]
    fn reouverture_avec_la_bonne_cle() {
        let (_d, path, secrets) = setup();
        seed(&Store::open_with(&path, &secrets).unwrap());
        let s = Store::open_with(&path, &secrets).unwrap();
        let subject: String = s
            .conn()
            .query_row(
                "SELECT subject FROM email_meta WHERE gmail_id='g1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(subject, SENTINEL);
    }

    #[test]
    fn cle_jamais_ecrite_sur_disque() {
        let (dir, path, secrets) = setup();
        seed(&Store::open_with(&path, &secrets).unwrap());
        let key = keychain::get_db_key_in(&secrets).unwrap().unwrap();
        let hex = key.to_hex();
        for entry in std::fs::read_dir(path.parent().unwrap()).unwrap() {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            for needle in [hex.as_bytes(), key.as_bytes().as_slice()] {
                assert!(!bytes.windows(needle.len()).any(|w| w == needle));
            }
        }
        assert!(secrets.get(DB_KEY_ITEM).unwrap().is_some());
        drop(dir);
    }

    #[test]
    fn sqlcipher_actif_et_schema_complet() {
        let (_d, path, secrets) = setup();
        let s = Store::open_with(&path, &secrets).unwrap();
        assert!(!s.cipher_version().unwrap().is_empty());
        assert_eq!(s.schema_version().unwrap(), migrations::LATEST_VERSION);
        let fk: i64 = s
            .conn()
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        for t in schema::TABLES {
            let n: i64 = s
                .conn()
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [t],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "table manquante : {t}");
        }
        for (idx, table, col) in [
            ("idx_email_meta_gmail_id", "email_meta", "gmail_id"),
            ("idx_classification_category", "classification", "category"),
        ] {
            let (tbl, info_col): (String, String) = s
                .conn()
                .query_row(
                    &format!("SELECT tbl_name, (SELECT name FROM pragma_index_info('{idx}')) FROM sqlite_master WHERE name='{idx}'"),
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!((tbl.as_str(), info_col.as_str()), (table, col));
        }
        // Clés étrangères déclarées sur chaque table enfant.
        for (child, parent) in [
            ("email_meta", "account"),
            ("classification", "email_meta"),
            ("correction", "classification"),
            ("rule", "account"),
            ("journal", "classification"),
            ("exclusion", "account"),
        ] {
            let n: i64 = s
                .conn()
                .query_row(
                    "SELECT count(*) FROM pragma_foreign_key_list(?1) WHERE \"table\" = ?2",
                    [child, parent],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "FK manquante : {child} → {parent}");
        }
    }

    #[test]
    fn contraintes_fk_resume_et_categorie() {
        let (_d, path, secrets) = setup();
        let s = Store::open_with(&path, &secrets).unwrap();
        seed(&s);
        let c = s.conn();
        // FK : email_meta vers un compte inexistant.
        assert!(c
            .execute(
                "INSERT INTO email_meta (account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
                 VALUES (99, 'g2', 's', 'o', 'd', 1, '2026-09-25T10:00:00Z')",
                [],
            )
            .is_err());
        // Résumé > 200 caractères refusé.
        let long = "é".repeat(schema::SUMMARY_MAX_CHARS + 1);
        assert!(c
            .execute(
                "UPDATE classification SET summary = ?1 WHERE id = 1",
                [&long]
            )
            .is_err());
        let ok = "é".repeat(schema::SUMMARY_MAX_CHARS);
        c.execute("UPDATE classification SET summary = ?1 WHERE id = 1", [&ok])
            .unwrap();
        // Catégorie hors EmailCategory refusée.
        assert!(c
            .execute(
                "UPDATE classification SET category = 'spam' WHERE id = 1",
                []
            )
            .is_err());
        // Cascade : supprimer le compte supprime mails et classifications.
        c.execute("DELETE FROM account WHERE id = 1", []).unwrap();
        let n: i64 = c
            .query_row("SELECT count(*) FROM classification", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn purge_des_donnees_anciennes() {
        let (_d, path, secrets) = setup();
        let mut s = Store::open_with(&path, &secrets).unwrap();
        seed(&s);
        s.conn()
            .execute_batch(
                "INSERT INTO email_meta (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
                   VALUES (2, 1, 'old', 's', 'o', '2020-01-01T00:00:00Z', 1, '2020-01-01T00:00:00Z');
                 INSERT INTO classification (email_meta_id, category, confidence, needs_reply, classified_at)
                   VALUES (2, 'info', 0.5, 0, '2020-01-01T00:00:00Z');",
            )
            .unwrap();
        s.conn()
            .execute(
                "UPDATE email_meta SET processed_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = 1",
                [],
            )
            .unwrap();
        assert_eq!(s.purge_older_than(DEFAULT_RETENTION_DAYS).unwrap(), 1);
        let ids: Vec<String> = s
            .conn()
            .prepare("SELECT gmail_id FROM email_meta")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(ids, vec!["g1".to_owned()]);
    }

    /// LOT-V2-08 (SPEC-V2 REQ-031, étendu) : un `draft_record` ancien est
    /// purgé par sa propre ancienneté (`created_at`), indépendamment de l'âge
    /// du `email_meta` auquel il se rattache — pas seulement via la cascade
    /// FK déclenchée par la suppression d'un mail ancien. `style_profile`
    /// (ligne unique versionnée, pas une donnée historique) n'est
    /// volontairement jamais purgé par ce crochet, même avec un
    /// `created_at`/`last_run_at` très ancien.
    #[test]
    fn purge_des_donnees_anciennes_couvre_les_brouillons_sans_toucher_au_profil_de_style() {
        let (_d, path, secrets) = setup();
        let mut s = Store::open_with(&path, &secrets).unwrap();
        seed(&s);
        s.conn()
            .execute_batch(
                "INSERT INTO draft_record (id, email_meta_id, draft_text, status, created_at, updated_at)
                   VALUES (1, 1, 'Ancien brouillon jamais finalisé.', 'created', '2020-01-01T00:00:00Z', '2020-01-01T00:00:00Z');
                 INSERT INTO draft_record (id, email_meta_id, draft_text, status, created_at, updated_at)
                   VALUES (2, 1, 'Brouillon récent.', 'created',
                           strftime('%Y-%m-%dT%H:%M:%SZ','now','-5 days'),
                           strftime('%Y-%m-%dT%H:%M:%SZ','now','-5 days'));
                 INSERT INTO style_profile (id, account_id, created_at, updated_at, last_run_at)
                   VALUES (1, 1, '2020-01-01T00:00:00Z', '2020-01-01T00:00:00Z', '2020-01-01T00:00:00Z');",
            )
            .unwrap();
        // Le mail parent (id=1, seedé ci-dessus) reste dans la fenêtre de
        // rétention : isole l'effet de la purge sur `draft_record` lui-même,
        // pas sur une cascade FK depuis un `email_meta` supprimé.
        s.conn()
            .execute(
                "UPDATE email_meta SET processed_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = 1",
                [],
            )
            .unwrap();

        s.purge_older_than(DEFAULT_RETENTION_DAYS).unwrap();

        let draft_ids: Vec<i64> = s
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
            "le brouillon de 2020 doit être purgé malgré un mail parent récent ; celui de -5 jours doit rester"
        );
        let style_count: i64 = s
            .conn()
            .query_row("SELECT count(*) FROM style_profile", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            style_count, 1,
            "style_profile ne doit jamais être purgé par la rétention (ligne unique versionnée)"
        );
    }

    #[test]
    fn purge_complete_supprime_fichier_et_cle() {
        let (_d, path, secrets) = setup();
        seed(&Store::open_with(&path, &secrets).unwrap());
        assert!(path.exists());
        purge_all(&path, &secrets).unwrap();
        assert!(!path.exists());
        assert!(secrets.is_empty());
        purge_all(&path, &secrets).unwrap(); // idempotente
                                             // Réinstallation : nouvelle base vide avec une nouvelle clé.
        let s = Store::open_with(&path, &secrets).unwrap();
        let n: i64 = s
            .conn()
            .query_row("SELECT count(*) FROM email_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }

    /// LOT-V2-04b : `purge_all` (désinstallation, RGPD) supprime aussi le
    /// stockage fichier de repli (`secrets/`, items + marqueur de bascule)
    /// s'il existe sur la machine — jamais via le Trousseau (aucune invite
    /// possible), directement sur le système de fichiers.
    #[test]
    fn purge_supprime_le_repertoire_de_repli_fichier_si_present() {
        let (_d, path, secrets) = setup();
        seed(&Store::open_with(&path, &secrets).unwrap());

        let fallback_dir = path.parent().unwrap().join(FALLBACK_SECRETS_DIR_NAME);
        std::fs::create_dir_all(&fallback_dir).unwrap();
        std::fs::write(
            fallback_dir.join(crate::keychain::FALLBACK_MARKER_FILE_NAME),
            b"keychain disabled",
        )
        .unwrap();
        std::fs::write(fallback_dir.join(DB_KEY_ITEM), b"0".repeat(64)).unwrap();
        assert!(fallback_dir.exists());

        purge_all(&path, &secrets).unwrap();

        assert!(
            !fallback_dir.exists(),
            "le dossier de repli fichier (marqueur + secrets) doit être purgé"
        );
        purge_all(&path, &secrets).unwrap(); // idempotente, le dossier est déjà absent
    }

    /// H2, revue LOT-V2-04b : `purge_all` supprime aussi les bases mises en
    /// quarantaine (recovery, [`quarantine_unreadable_db`]) et leurs annexes
    /// — sans quoi une base devenue illisible survivrait indéfiniment à côté
    /// de la base de remplacement malgré une purge complète explicite.
    #[test]
    fn purge_supprime_aussi_les_bases_en_quarantaine() {
        let (_d, path, secrets) = setup();
        seed(&Store::open_with(&path, &secrets).unwrap());
        assert!(path.exists());

        // Déclenche la mise en quarantaine (clé introuvable pour un autre
        // `secrets`) : l'ancienne base est renommée, une neuve est créée.
        let empty = MemorySecretStore::new();
        drop(Store::open_with(&path, &empty).unwrap());

        let parent = path.parent().unwrap();
        let quarantined_before: Vec<_> = std::fs::read_dir(parent)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("unreadable-"))
            .collect();
        assert_eq!(quarantined_before.len(), 1);
        // Annexe SQLite sur la base en quarantaine (simule un -wal resté
        // présent au moment du renommage).
        let quarantined_wal = parent.join(format!("{}-wal", quarantined_before[0]));
        std::fs::write(&quarantined_wal, b"wal").unwrap();

        purge_all(&path, &empty).unwrap();

        assert!(
            !path.exists(),
            "la base de remplacement doit être supprimée"
        );
        let remaining: Vec<_> = std::fs::read_dir(parent)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("unreadable-"))
            .collect();
        assert!(
            remaining.is_empty(),
            "la base en quarantaine et ses annexes doivent être purgées : {remaining:?}"
        );
        purge_all(&path, &empty).unwrap(); // idempotente
    }

    /// H3, revue LOT-V2-04b : plusieurs `Store::open_with` concurrents sur la
    /// même base devenue illisible ne doivent jamais la mettre en quarantaine
    /// plus d'une fois, ni échouer sur une course au renommage/à l'ouverture.
    #[test]
    fn ouvertures_concurrentes_sur_base_illisible_une_seule_quarantaine() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        const N: usize = 8;

        let (_d, path, secrets) = setup();
        seed(&Store::open_with(&path, &secrets).unwrap());
        assert!(path.exists());

        // Un seul `secrets` partagé par tous les threads : la clé introuvable
        // au départ, créée par le premier arrivé, doit être relue à
        // l'identique par tous les suivants (même base neuve, pas N bases
        // concurrentes).
        let new_secrets = Arc::new(MemorySecretStore::new());
        let barrier = Arc::new(Barrier::new(N));

        let handles: Vec<_> = (0..N)
            .map(|_| {
                let path = path.clone();
                let secrets = Arc::clone(&new_secrets);
                let barrier = Arc::clone(&barrier);
                thread::spawn(move || {
                    barrier.wait();
                    Store::open_with(&path, secrets.as_ref())
                })
            })
            .collect();

        let results: Vec<AppResult<Store>> =
            handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert!(
            results.iter().all(Result::is_ok),
            "aucune ouverture concurrente ne doit échouer"
        );

        assert!(path.exists(), "la base de remplacement doit exister");
        let parent = path.parent().unwrap();
        let quarantined: Vec<_> = std::fs::read_dir(parent)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("unreadable-"))
            .collect();
        assert_eq!(
            quarantined.len(),
            1,
            "une seule mise en quarantaine attendue malgré {N} ouvertures concurrentes : {quarantined:?}"
        );
        assert_eq!(
            new_secrets.len(),
            1,
            "une seule clé doit avoir été créée pour la base de remplacement"
        );
    }

    /// Review M1, M-03 : `busy_timeout` est positionné à l'ouverture, pour
    /// que deux connexions SQLCipher concurrentes (sync vs. commande IPC)
    /// attendent au lieu d'échouer immédiatement par `SQLITE_BUSY`.
    #[test]
    fn busy_timeout_positionne_a_l_ouverture() {
        let (_d, path, secrets) = setup();
        let s = Store::open_with(&path, &secrets).unwrap();
        let timeout: i64 = s
            .conn()
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(timeout, i64::from(BUSY_TIMEOUT_MS));
    }

    #[test]
    fn data_dir_par_defaut_sous_application_support() {
        if std::env::var_os(crate::testkit::DATA_DIR_ENV_VAR).is_none() {
            let p = data_dir().unwrap();
            assert!(p.ends_with("Library/Application Support/fr.locamail.app"));
            assert!(db_path().unwrap().ends_with(DB_FILE_NAME));
        }
    }
}
