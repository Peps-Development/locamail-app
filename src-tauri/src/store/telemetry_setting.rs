//! Persistance du réglage télémétrie dans la base chiffrée SQLCipher plutôt
//! que dans `preferences.json` en clair (LOT-06 F4 — brancher
//! [`crate::logging::TelemetrySettingStore`] sur le store chiffré LOT-04,
//! comme l'annonçait le commentaire historique de `logging.rs`).
//!
//! # Conception
//!
//! Table générique `app_setting` (migration 2, [`super::schema::schema_v2`]) :
//! une ligne par clé, valeur texte (`"true"`/`"false"` pour ce booléen).
//! Générique à dessein : un futur réglage applicatif (pas un secret — ceux-là
//! restent au Trousseau, [`crate::keychain`]) peut réutiliser la même table
//! sans nouvelle migration.
//!
//! Aucune connexion persistante : chaque appel ouvre une connexion SQLCipher
//! éphémère via [`Store::open_with`], exactement comme le reste du projet
//! (`simulation.rs`, `gdpr.rs` n'ont pas de `Store` partagé). Coût
//! négligeable : un réglage lu/écrit rarement (démarrage, bascule explicite
//! dans les préférences), jamais sur un chemin chaud. Effet de bord accepté :
//! si cette fonction est exercée avant toute autre (base chiffrée pas encore
//! créée), elle déclenche la création de la base et d'une clé Trousseau au
//! même titre que n'importe quel autre premier accès à [`Store`] — ce n'est
//! pas un nouveau cas, juste un point d'entrée supplémentaire au mécanisme
//! déjà décrit par [`Store::open_with`].
//!
//! # Migration depuis `preferences.json`
//! [`SqlCipherTelemetrySettingStore::load`] lit en priorité la base chiffrée.
//! Si la clé `telemetry_enabled` n'y existe pas encore **et** qu'une valeur
//! existe dans l'ancien `preferences.json` (poste mis à jour depuis une
//! version antérieure à F4), elle est reprise une seule fois et réécrite
//! dans la base chiffrée — `preferences.json` n'est alors plus jamais
//! consulté (la présence de la ligne dans `app_setting` fait foi). Un poste
//! neuf (aucune des deux sources) renvoie toujours `Ok(None)`, comme avant.

use std::io;
use std::path::PathBuf;

use rusqlite::OptionalExtension;

use crate::error::{AppError, AppResult};
use crate::keychain::SecretStore;
use crate::logging::{PrefsFileStore, TelemetrySettingStore};

use super::Store;

/// Clé `app_setting.key` du réglage télémétrie.
const SETTING_KEY: &str = "telemetry_enabled";

fn setting_err(msg: &str) -> AppError {
    // Message neutre et fixe (jamais le texte brut de l'erreur SQL
    // sous-jacente) : même convention que `store::store_err` (REQ-029 — le
    // message d'erreur ne doit jamais pouvoir véhiculer de contenu).
    AppError::Store(msg.to_owned())
}

fn io_err(e: AppError) -> io::Error {
    // Sûr : `AppError::to_string()` est toujours le message neutre déjà
    // assaini (voir `error.rs`), jamais le détail interne.
    io::Error::other(e.to_string())
}

fn bool_str(enabled: bool) -> &'static str {
    if enabled {
        "true"
    } else {
        "false"
    }
}

/// `None` pour toute valeur autre que `"true"`/`"false"` (ligne corrompue ou
/// écrite par une future version) : traité comme « jamais réglé », même
/// philosophie fail-safe que `PrefsFileStore` face à un JSON corrompu.
fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Implémentation [`TelemetrySettingStore`] adossée à la base chiffrée
/// SQLCipher (table `app_setting`), avec reprise unique de l'ancien
/// `preferences.json` si présent.
pub struct SqlCipherTelemetrySettingStore {
    db_path: PathBuf,
    secrets: Box<dyn SecretStore>,
    /// Ancien magasin (fichier non chiffré) : consulté une seule fois en
    /// secours de migration, jamais réécrit par ce store.
    legacy: PrefsFileStore,
}

impl SqlCipherTelemetrySettingStore {
    /// Construit le store avec un chemin de base, un Trousseau et un chemin
    /// `preferences.json` legacy injectés (tests, ou un profil non-production).
    pub fn new(
        db_path: impl Into<PathBuf>,
        secrets: Box<dyn SecretStore>,
        legacy_prefs_path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            db_path: db_path.into(),
            secrets,
            legacy: PrefsFileStore::new(legacy_prefs_path),
        }
    }

    /// Store de production : base par défaut ([`super::db_path`]) +
    /// [`super::system_secrets`] (Trousseau, avec repli fichier permanent —
    /// LOT-V2-04b), migration depuis le `preferences.json` du même dossier de
    /// données applicatif ([`super::data_dir`]).
    pub fn open_default() -> AppResult<Self> {
        let legacy_prefs_path = super::data_dir()?.join("preferences.json");
        Ok(Self::new(
            super::db_path()?,
            Box::new(super::system_secrets()?),
            legacy_prefs_path,
        ))
    }

    fn write(&self, store: &Store, enabled: bool) -> io::Result<()> {
        store
            .conn()
            .execute(
                "INSERT INTO app_setting (key, value, created_at, updated_at)
                 VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%SZ','now'), strftime('%Y-%m-%dT%H:%M:%SZ','now'))
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value,
                     updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')",
                rusqlite::params![SETTING_KEY, bool_str(enabled)],
            )
            .map(|_| ())
            .map_err(|_| io_err(setting_err("Impossible d'enregistrer le réglage de télémétrie.")))
    }
}

impl TelemetrySettingStore for SqlCipherTelemetrySettingStore {
    fn load(&self) -> io::Result<Option<bool>> {
        let store = Store::open_with(&self.db_path, self.secrets.as_ref()).map_err(io_err)?;
        let existing: Option<String> = store
            .conn()
            .query_row(
                "SELECT value FROM app_setting WHERE key = ?1",
                [SETTING_KEY],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| io_err(setting_err("Impossible de lire le réglage de télémétrie.")))?;
        if let Some(value) = existing {
            return Ok(parse_bool(&value));
        }
        // Rien en base chiffrée : reprise unique depuis l'ancien fichier, si
        // une valeur y a été réglée avant la mise à jour vers F4.
        match self.legacy.load()? {
            Some(enabled) => {
                self.write(&store, enabled)?;
                Ok(Some(enabled))
            }
            None => Ok(None),
        }
    }

    fn save(&self, enabled: bool) -> io::Result<()> {
        let store = Store::open_with(&self.db_path, self.secrets.as_ref()).map_err(io_err)?;
        self.write(&store, enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::MemorySecretStore;
    use tempfile::TempDir;

    fn setup() -> (TempDir, SqlCipherTelemetrySettingStore) {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("data").join(super::super::DB_FILE_NAME);
        let legacy_path = dir.path().join("preferences.json");
        let store = SqlCipherTelemetrySettingStore::new(
            db_path,
            Box::new(MemorySecretStore::new()),
            legacy_path,
        );
        (dir, store)
    }

    #[test]
    fn installation_neuve_jamais_reglee() {
        let (_dir, store) = setup();
        assert_eq!(store.load().unwrap(), None);
    }

    /// Chaque appel de `save`/`load` ouvre sa propre connexion SQLCipher
    /// (voir la doc de tête du module) : ce test prouve donc déjà qu'une
    /// connexion fraîche relit ce qu'une connexion précédente a écrit —
    /// l'équivalent d'un redémarrage de l'app avec la même base et la même
    /// clé de Trousseau.
    #[test]
    fn ecrit_puis_relu_persiste_en_base_chiffree() {
        let (_dir, store) = setup();
        store.save(true).unwrap();
        assert_eq!(store.load().unwrap(), Some(true));
        store.save(false).unwrap();
        assert_eq!(store.load().unwrap(), Some(false));
    }

    #[test]
    fn migre_une_seule_fois_depuis_preferences_json() {
        let (dir, store) = setup();
        let legacy_path = dir.path().join("preferences.json");
        std::fs::write(&legacy_path, r#"{"telemetry_enabled": true}"#).unwrap();

        assert_eq!(store.load().unwrap(), Some(true));

        // La valeur est maintenant en base chiffrée : même en supprimant
        // l'ancien fichier, la lecture renvoie toujours la valeur migrée.
        std::fs::remove_file(&legacy_path).unwrap();
        assert_eq!(store.load().unwrap(), Some(true));
    }

    #[test]
    fn valeur_en_base_corrompue_vaut_jamais_regle() {
        let (dir, store) = setup();
        store.save(true).unwrap();
        // Accès direct au même Trousseau en mémoire (champ privé, visible
        // depuis ce sous-module) pour corrompre la ligne hors de l'API
        // applicative, sans dupliquer sa logique dans ce test.
        let db_path = dir.path().join("data").join(super::super::DB_FILE_NAME);
        let direct = Store::open_with(&db_path, store.secrets.as_ref()).unwrap();
        direct
            .conn()
            .execute(
                "UPDATE app_setting SET value = 'pas-un-bool' WHERE key = 'telemetry_enabled'",
                [],
            )
            .unwrap();
        drop(direct);
        assert_eq!(store.load().unwrap(), None);
    }
}
