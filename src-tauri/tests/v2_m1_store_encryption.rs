//! LOT-V2-10 (QA M1, AC-V2-037) — extension explicite de la garantie V1
//! (`tests/store.rs::cycle_de_vie_complet_de_la_base_chiffree`) aux deux
//! tables V2 : `style_profile` et `draft_record`.
//!
//! La garantie V1 (fichier SQLCipher entier illisible sans la clé du
//! Trousseau) est **structurelle** — `store::purge_all`/`Store::open_with`
//! ne distinguent jamais une table d'une autre, et le chiffrement s'applique
//! au fichier, pas ligne par ligne. Mais AC-V2-037 (ACCEPTANCE-V2.md) est
//! un critère littéral sur ces deux tables précises ; le test V1 existant ne
//! seedait que `account`, donc ne *prouvait* rien sur `style_profile`/
//! `draft_record` par lecture directe. Ce test seede du contenu
//! reconnaissable dans les deux tables (texte de brouillon, signature de
//! style) et prouve : (1) le fichier brut est illisible sans la clé — ni
//! `sqlite3` ouvert en clair, ni le contenu seedé trouvable dans les octets
//! bruts ; (2) une réouverture avec la bonne clé retrouve les deux lignes
//! intactes.

use locamail_lib::keychain::MemorySecretStore;
use locamail_lib::store::{Store, DB_FILE_NAME};
use rusqlite::Connection;

#[test]
fn ac_037_base_chiffree_illisible_et_fidele_pour_style_profile_et_draft_record() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join(DB_FILE_NAME);
    let secrets = MemorySecretStore::new();

    const DRAFT_TEXT: &str =
        "Bonjour, voici le brouillon confidentiel à ne jamais exposer en clair.";
    const SIGNATURE: &str = "Cordialement, Alice Dupont — secret de signature";

    {
        let s = Store::open_with(&path, &secrets).unwrap();
        s.conn()
            .execute_batch(&format!(
                "INSERT INTO account (id, email, status, created_at, updated_at)
                   VALUES (1, 'a@example.com', 'connected', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                 INSERT INTO email_meta (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
                   VALUES (1, 1, 'g1', 'x@y.fr', 'Objet de test', '2026-01-01T09:00:00Z', 10, '2026-01-01T10:00:00Z');
                 INSERT INTO style_profile (id, account_id, tone, signature, created_at, updated_at)
                   VALUES (1, 1, 'formel', '{SIGNATURE}', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                 INSERT INTO draft_record (id, email_meta_id, draft_text, status, created_at, updated_at)
                   VALUES (1, 1, '{DRAFT_TEXT}', 'created', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');"
            ))
            .expect("seed style_profile + draft_record");
    }

    // (1) Hors de l'app : fichier brut illisible, contenu seedé introuvable
    // dans les octets bruts (pas seulement "pas de magic SQLite").
    let raw = std::fs::read(&path).unwrap();
    assert!(
        !raw.starts_with(b"SQLite format 3\0"),
        "le fichier ne doit jamais être un SQLite non chiffré"
    );
    assert!(
        !raw.windows(DRAFT_TEXT.len())
            .any(|w| w == DRAFT_TEXT.as_bytes()),
        "le texte du brouillon ne doit jamais apparaître en clair dans le fichier"
    );
    assert!(
        !raw.windows(SIGNATURE.len())
            .any(|w| w == SIGNATURE.as_bytes()),
        "la signature du profil de style ne doit jamais apparaître en clair dans le fichier"
    );
    let plain = Connection::open(&path).unwrap();
    assert!(
        plain
            .query_row("SELECT count(*) FROM style_profile", [], |r| r
                .get::<_, i64>(0))
            .is_err(),
        "une connexion SQLite non chiffrée ne doit jamais pouvoir lire style_profile"
    );
    assert!(
        plain
            .query_row("SELECT count(*) FROM draft_record", [], |r| r
                .get::<_, i64>(0))
            .is_err(),
        "une connexion SQLite non chiffrée ne doit jamais pouvoir lire draft_record"
    );
    drop(plain);

    // (2) Réouverture avec la bonne clé (Trousseau simulé) : contenu intact.
    let reopened = Store::open_with(&path, &secrets).unwrap();
    let (tone, signature): (String, String) = reopened
        .conn()
        .query_row(
            "SELECT tone, signature FROM style_profile WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(tone, "formel");
    assert_eq!(signature, SIGNATURE);
    let draft_text: String = reopened
        .conn()
        .query_row(
            "SELECT draft_text FROM draft_record WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(draft_text, DRAFT_TEXT);
}
