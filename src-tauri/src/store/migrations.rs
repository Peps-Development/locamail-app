//! Migrations versionnées et idempotentes (LOT-04).
//!
//! La version courante est portée par `PRAGMA user_version`. Chaque migration
//! s'applique dans sa propre transaction et fait passer la base de `n-1` à `n`.
//! Réappliquer [`migrate`] sur une base à jour ne fait rien. Une base dont la
//! version dépasse [`LATEST_VERSION`] (app rétrogradée) est refusée.
//!
//! **Ajouter une migration** : ajouter une entrée en fin de [`MIGRATIONS`] ;
//! ne jamais modifier une migration déjà livrée.

use rusqlite::Connection;

use super::schema;
use crate::error::{AppError, AppResult};

/// Une migration : version cible + DDL.
pub struct Migration {
    pub version: i64,
    pub sql: fn() -> String,
}

/// Liste ordonnée des migrations (version = index + 1).
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: schema::schema_v1,
    },
    // LOT-06 F4 : table `app_setting` (réglages applicatifs, dont le réglage
    // télémétrie — voir `store::telemetry_setting`).
    Migration {
        version: 2,
        sql: schema::schema_v2,
    },
    // LOT-V2-00 (charnière V2) : retrait du tenant (REQ-007/009), ajout de
    // `style_profile`/`draft_record` (SPEC-V2 §7.3).
    Migration {
        version: 3,
        sql: schema::schema_v3,
    },
    // Review LOT-V2-21 (L-01) : index composite `journal(action, target)` —
    // `journal::record_once` et l'écriture transactionnelle de
    // `corrections::correct_sender_with`/`undo_with` filtrent toutes sur ce
    // couple de colonnes à chaque appel.
    Migration {
        version: 4,
        sql: schema::schema_v4,
    },
    // Review LOT-V2-21 (M-01, re-revue) : `correction.id` passe à
    // `INTEGER PRIMARY KEY AUTOINCREMENT` — ferme définitivement, au niveau
    // du schéma, la fenêtre de réattribution de rowid par SQLite qu'un
    // compteur de processus en mémoire ne fermait que pour la durée d'un
    // seul lancement de l'app.
    Migration {
        version: 5,
        sql: schema::schema_v5,
    },
];

/// Version du schéma attendue par cette build.
pub const LATEST_VERSION: i64 = MIGRATIONS.len() as i64;

fn store_err(msg: &str) -> AppError {
    AppError::Store(msg.to_owned())
}

/// Version actuelle du schéma de la base.
pub fn current_version(conn: &Connection) -> AppResult<i64> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| store_err("Impossible de lire la version de la base locale."))
}

/// Applique les migrations manquantes. Renvoie la version finale.
///
/// `PRAGMA foreign_keys` est désactivée avant toute transaction de migration
/// puis restaurée à sa valeur d'origine une fois toutes les migrations
/// manquantes appliquées. Nécessaire pour le motif CREATE-new / INSERT-SELECT
/// / DROP / RENAME utilisé par certaines migrations (ex. `schema_v3`) pour
/// reconstruire `account`/`rule` : SQLite déclenche un `DELETE` implicite
/// (et donc les actions `ON DELETE CASCADE` des tables filles, par ex.
/// `email_meta`) sur un `DROP TABLE` tant que `foreign_keys` est activée —
/// voir la doc SQLite sur `ALTER TABLE` (§7, « Making Other Kinds Of Table
/// Schema Changes »). Et comme `PRAGMA foreign_keys` est un no-op à
/// l'intérieur d'une transaction déjà ouverte, le bascule doit se faire ici,
/// avant `conn.transaction()`, jamais dans le SQL de la migration elle-même.
pub fn migrate(conn: &mut Connection) -> AppResult<i64> {
    let start = current_version(conn)?;
    if start > LATEST_VERSION {
        return Err(store_err(
            "La base locale a été créée par une version plus récente de l'application.",
        ));
    }

    let fk_was_on: bool = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .map_err(|_| store_err("Impossible de lire l'état des clés étrangères."))?;
    if fk_was_on {
        conn.pragma_update(None, "foreign_keys", false)
            .map_err(|_| store_err("Impossible de préparer la mise à jour de la base locale."))?;
    }

    let mut version = start;
    for m in MIGRATIONS.iter().filter(|m| m.version > start) {
        let tx = conn
            .transaction()
            .map_err(|_| store_err("Impossible de démarrer la mise à jour de la base locale."))?;
        tx.execute_batch(&(m.sql)())
            .map_err(|_| store_err("La mise à jour du schéma de la base locale a échoué."))?;
        tx.pragma_update(None, "user_version", m.version)
            .map_err(|_| store_err("La mise à jour du schéma de la base locale a échoué."))?;
        tx.commit()
            .map_err(|_| store_err("La mise à jour du schéma de la base locale a échoué."))?;
        version = m.version;
    }

    if fk_was_on {
        conn.pragma_update(None, "foreign_keys", true)
            .map_err(|_| store_err("Impossible de restaurer l'état des clés étrangères."))?;
    }

    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_contigues() {
        for (i, m) in MIGRATIONS.iter().enumerate() {
            assert_eq!(m.version, i as i64 + 1);
        }
    }

    #[test]
    fn migration_idempotente_et_version_future_refusee() {
        let mut conn = Connection::open_in_memory().unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), LATEST_VERSION);
        assert_eq!(migrate(&mut conn).unwrap(), LATEST_VERSION);
        conn.pragma_update(None, "user_version", LATEST_VERSION + 1)
            .unwrap();
        assert!(matches!(migrate(&mut conn), Err(AppError::Store(_))));
    }

    /// LOT-V2-00 : la migration 3 doit préserver les données d'une base V1
    /// déjà peuplée (pas seulement une base vide) — `account`/`rule`
    /// reconstruites, `tenant_config` disparue, `account.domain` disparue,
    /// `style_profile`/`draft_record` présentes et vides.
    #[test]
    fn migration_v3_sur_base_v1_peuplee_preserve_les_donnees() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(&schema::schema_v1()).unwrap();
        conn.execute_batch(&schema::schema_v2()).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();

        conn.execute_batch(
            "INSERT INTO tenant_config (id, allowed_domain, client_id, model_profile, signature_verified, imported_at)
                 VALUES (1, 'client-dev.example.com', 'client-id-abc', 'mac16', 1, '2026-01-01T00:00:00Z');
             INSERT INTO account (id, email, domain, status, history_id, created_at, updated_at)
                 VALUES (1, 'alice@client-dev.example.com', 'client-dev.example.com', 'domain_rejected', '42',
                         '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO rule (id, tenant_config_id, category, rule_text, created_at, updated_at)
                 VALUES (1, 1, 'urgent', 'Marque urgent si échéance < 48h', '2026-01-02T00:00:00Z', '2026-01-02T00:00:00Z');
             INSERT INTO email_meta (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
                 VALUES (1, 1, 'gm-1', 'a@b.fr', 'Objet', '2026-01-03T00:00:00Z', 100, '2026-01-03T00:05:00Z');
             INSERT INTO classification (id, email_meta_id, category, confidence, summary, actions, needs_reply, classified_at)
                 VALUES (1, 1, 'urgent', 0.9, 'Résumé', '[]', 1, '2026-01-03T00:06:00Z');",
        )
        .unwrap();

        assert_eq!(migrate(&mut conn).unwrap(), LATEST_VERSION);

        // `account` préservé, `domain_rejected` remappé, colonne `domain` disparue.
        let (email, status): (String, String) = conn
            .query_row("SELECT email, status FROM account WHERE id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(email, "alice@client-dev.example.com");
        assert_eq!(status, "disconnected");
        let account_cols: Vec<String> = conn
            .prepare("PRAGMA table_info(account)")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .map(|c| c.unwrap())
            .collect();
        assert!(!account_cols.contains(&"domain".to_string()));

        // `rule` préservée, repointée sur `account`.
        let (account_id, rule_text): (i64, String) = conn
            .query_row(
                "SELECT account_id, rule_text FROM rule WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(account_id, 1);
        assert_eq!(rule_text, "Marque urgent si échéance < 48h");

        // `classification`/`email_meta` intacts (tables non reconstruites).
        let count: i64 = conn
            .query_row("SELECT count(*) FROM classification", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        // `tenant_config` disparue, nouvelles tables présentes et vides.
        let tenant_table_exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='tenant_config'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tenant_table_exists, 0);
        for table in ["style_profile", "draft_record"] {
            let count: i64 = conn
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(
                count, 0,
                "{table} doit exister et être vide après migration"
            );
        }
    }

    /// Review LOT-V2-21 (M-01, re-revue du 2026-10-22) : la migration 5 doit
    /// préserver les lignes `correction` existantes (même `id`) **et**
    /// garantir que ce même `id` n'est plus jamais réattribué par SQLite
    /// après suppression — exactement la garantie qui manquait au compteur
    /// de processus en mémoire du premier correctif (perdu à chaque
    /// redémarrage de l'app, reproduit par la re-revue).
    #[test]
    fn migration_v5_preserve_les_corrections_existantes_et_empeche_la_reattribution_de_rowid() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(&schema::schema_v1()).unwrap();
        conn.execute_batch(&schema::schema_v2()).unwrap();
        conn.execute_batch(&schema::schema_v3()).unwrap();
        conn.execute_batch(&schema::schema_v4()).unwrap();
        conn.pragma_update(None, "user_version", 4).unwrap();

        conn.execute_batch(
            "INSERT INTO account (id, email, status, created_at, updated_at)
                 VALUES (1, 'a@b.fr', 'connected', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO email_meta (id, account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
                 VALUES (1, 1, 'g1', 'bob@client.fr', 'Objet', '2026-01-01T09:00:00Z', 100, '2026-01-01T09:05:00Z');
             INSERT INTO classification (id, email_meta_id, category, confidence, summary, actions, needs_reply, classified_at)
                 VALUES (1, 1, 'urgent', 0.9, '', '[]', 0, '2026-01-01T09:06:00Z');
             INSERT INTO correction (id, classification_id, old_category, new_category, few_shot_example, created_at)
                 VALUES (7, 1, 'facture', 'urgent', 'bloc', '2026-01-01T09:06:01Z');",
        )
        .unwrap();

        assert_eq!(migrate(&mut conn).unwrap(), LATEST_VERSION);

        // La ligne préexistante garde son `id` (7) : la reconstruction
        // CREATE-new / INSERT-SELECT / DROP / RENAME ne réassigne rien.
        let new_category: String = conn
            .query_row(
                "SELECT new_category FROM correction WHERE id = 7",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(new_category, "urgent");

        // Preuve directe de la garantie recherchée : supprimer la ligne de
        // plus haut rowid puis réinsérer ne doit JAMAIS réattribuer ce même
        // rowid — exactement le scénario reproduit par la re-revue (undo
        // puis ré-application après redémarrage) qui faisait disparaître une
        // entrée de journal avec l'ancien compteur en mémoire.
        conn.execute("DELETE FROM correction WHERE id = 7", [])
            .unwrap();
        conn.execute(
            "INSERT INTO correction (classification_id, old_category, new_category, few_shot_example, created_at)
                 VALUES (1, 'urgent', 'facture', 'bloc2', '2026-01-01T09:07:00Z')",
            [],
        )
        .unwrap();
        let reinserted_id: i64 = conn
            .query_row(
                "SELECT id FROM correction WHERE new_category = 'facture'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_ne!(
            reinserted_id, 7,
            "AUTOINCREMENT doit empêcher la réattribution du rowid supprimé"
        );
        assert!(
            reinserted_id > 7,
            "le nouvel id doit être strictement supérieur au plus haut jamais utilisé"
        );

        // Index recréé, requête par `classification_id` toujours
        // fonctionnelle après la reconstruction de table.
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM correction WHERE classification_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }
}
