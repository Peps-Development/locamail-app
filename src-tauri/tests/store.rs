//! LOT-04 — cycle de vie de la base chiffrée vu depuis l'API publique :
//! premier lancement (clé générée au « Trousseau » injecté), écriture,
//! fermeture, fichier illisible hors de l'app, réouverture, purge RGPD.
//! Aucun accès au vrai Trousseau (MemorySecretStore).

use locamail_lib::error::AppError;
use locamail_lib::keychain::{self, MemorySecretStore, SecretStore, DB_KEY_ITEM};
use locamail_lib::store::{self, Store, DB_FILE_NAME};
use rusqlite::Connection;

#[test]
fn cycle_de_vie_complet_de_la_base_chiffree() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join(DB_FILE_NAME);
    let secrets = MemorySecretStore::new();

    // Premier lancement : clé créée au Trousseau, base créée et migrée.
    {
        let s = Store::open_with(&path, &secrets).unwrap();
        assert!(!s.cipher_version().unwrap().is_empty());
        s.conn()
            .execute(
                "INSERT INTO account (email, status, created_at, updated_at)
                 VALUES ('u@example.com', 'connected', '2026-09-25T10:00:00Z', '2026-09-25T10:00:00Z')",
                [],
            )
            .unwrap();
    }
    let key = keychain::get_db_key_in(&secrets)
        .unwrap()
        .expect("clé au Trousseau");

    // Hors de l'app : illisible sans clé, et la clé n'est pas sur disque.
    let raw = std::fs::read(&path).unwrap();
    assert!(!raw.starts_with(b"SQLite format 3\0"));
    assert!(!raw.windows(11).any(|w| w == b"u@example.com"));
    let hex = key.to_hex();
    assert!(!raw.windows(hex.len()).any(|w| w == hex.as_bytes()));
    let plain = Connection::open(&path).unwrap();
    assert!(plain
        .query_row("SELECT count(*) FROM account", [], |r| r.get::<_, i64>(0))
        .is_err());
    drop(plain);

    // Mauvaise clé : erreur typée Store.
    let wrong = keychain::DbKey::generate().unwrap();
    assert!(matches!(
        Store::open(&path, &wrong),
        Err(AppError::Store(_))
    ));

    // Réouverture avec la clé du Trousseau.
    {
        let s = Store::open_with(&path, &secrets).unwrap();
        let n: i64 = s
            .conn()
            .query_row("SELECT count(*) FROM account", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    // Purge RGPD / désinstallation : fichier et clé supprimés.
    store::purge_all(&path, &secrets).unwrap();
    assert!(!path.exists());
    assert!(secrets.get(DB_KEY_ITEM).unwrap().is_none());
}
