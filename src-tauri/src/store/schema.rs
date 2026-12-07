//! DDL des 8 entités de SPEC §7.3 (LOT-04).
//!
//! Minimisation (REQ-028/031) : **aucune colonne de contenu de mail brut**
//! (corps, HTML, extrait, contenu de pièce jointe). Ne sont persistés que les
//! métadonnées, la catégorie, un résumé ≤ 200 caractères, les actions et les
//! exemples de correction. Toute table porte un horodatage RFC 3339 (`*_at`)
//! servant au crochet de purge > 90 jours (REQ-031, implémenté en M1).
//!
//! Les secrets (`client_secret`, tokens, clé SQLCipher) ne sont **jamais**
//! stockés ici : ils vivent au Trousseau (`crate::keychain`).

/// Catégories autorisées en base (= `EmailCategory` sérialisée, REQ-014).
/// Un test vérifie l'alignement avec `crate::ipc::types::EmailCategory`.
pub const CATEGORIES: [&str; 8] = [
    "urgent",
    "a_repondre",
    "facture",
    "newsletter",
    "info",
    "autre",
    "a_verifier",
    "a_revoir",
];

/// Tables de l'application telles qu'elles existent une fois toutes les
/// migrations appliquées (parents d'abord ; `app_setting` créée par la
/// migration 2, `style_profile`/`draft_record` créées par la migration 3 —
/// `tenant_config` a disparu à la migration 3, V2 n'a plus de tenant).
pub const TABLES: [&str; 10] = [
    "account",
    "email_meta",
    "classification",
    "correction",
    "rule",
    "journal",
    "exclusion",
    "app_setting",
    "style_profile",
    "draft_record",
];

/// Longueur maximale du résumé persisté (SPEC §7.3).
pub const SUMMARY_MAX_CHARS: usize = 200;

/// Schéma v1 (appliqué par la migration 1).
pub const SCHEMA_V1: &str = r#"
CREATE TABLE tenant_config (
    id                  INTEGER PRIMARY KEY CHECK (id = 1),
    allowed_domain      TEXT    NOT NULL,
    client_id           TEXT    NOT NULL,
    model_profile       TEXT    NOT NULL,
    signature_verified  INTEGER NOT NULL CHECK (signature_verified IN (0, 1)),
    imported_at         TEXT    NOT NULL
);

CREATE TABLE account (
    id          INTEGER PRIMARY KEY,
    email       TEXT    NOT NULL UNIQUE,
    domain      TEXT    NOT NULL,
    status      TEXT    NOT NULL
                CHECK (status IN ('disconnected', 'connected', 'needs_reconnect', 'domain_rejected')),
    history_id  TEXT,
    created_at  TEXT    NOT NULL,
    updated_at  TEXT    NOT NULL
);

CREATE TABLE email_meta (
    id            INTEGER PRIMARY KEY,
    account_id    INTEGER NOT NULL REFERENCES account(id) ON DELETE CASCADE,
    gmail_id      TEXT    NOT NULL,
    sender        TEXT    NOT NULL,
    subject       TEXT    NOT NULL,
    received_at   TEXT    NOT NULL,
    size_bytes    INTEGER NOT NULL CHECK (size_bytes >= 0),
    -- JSON [{"name": "...", "mime": "..."}] : noms/types seulement, jamais le contenu.
    attachments   TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(attachments)),
    processed_at  TEXT    NOT NULL,
    UNIQUE (account_id, gmail_id)
);
CREATE INDEX idx_email_meta_gmail_id ON email_meta(gmail_id);
CREATE INDEX idx_email_meta_processed_at ON email_meta(processed_at);

CREATE TABLE classification (
    id             INTEGER PRIMARY KEY,
    email_meta_id  INTEGER NOT NULL UNIQUE REFERENCES email_meta(id) ON DELETE CASCADE,
    category       TEXT    NOT NULL CHECK (category IN (__CATEGORIES__)),
    confidence     REAL    NOT NULL CHECK (confidence >= 0.0 AND confidence <= 1.0),
    summary        TEXT    NOT NULL DEFAULT '' CHECK (length(summary) <= 200),
    -- JSON ["action", ...] : actions de la liste blanche uniquement (REQ-030).
    actions        TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(actions)),
    needs_reply    INTEGER NOT NULL CHECK (needs_reply IN (0, 1)),
    classified_at  TEXT    NOT NULL
);
CREATE INDEX idx_classification_category ON classification(category);

CREATE TABLE correction (
    id                 INTEGER PRIMARY KEY,
    classification_id  INTEGER NOT NULL REFERENCES classification(id) ON DELETE CASCADE,
    old_category       TEXT    NOT NULL CHECK (old_category IN (__CATEGORIES__)),
    new_category       TEXT    NOT NULL CHECK (new_category IN (__CATEGORIES__)),
    few_shot_example   TEXT    NOT NULL,
    created_at         TEXT    NOT NULL
);
CREATE INDEX idx_correction_classification ON correction(classification_id);

CREATE TABLE rule (
    id                INTEGER PRIMARY KEY,
    tenant_config_id  INTEGER NOT NULL REFERENCES tenant_config(id) ON DELETE CASCADE,
    category          TEXT    NOT NULL CHECK (category IN (__CATEGORIES__)),
    rule_text         TEXT    NOT NULL,
    created_at        TEXT    NOT NULL,
    updated_at        TEXT    NOT NULL
);
CREATE INDEX idx_rule_tenant ON rule(tenant_config_id);

CREATE TABLE journal (
    id                 INTEGER PRIMARY KEY,
    classification_id  INTEGER REFERENCES classification(id) ON DELETE CASCADE,
    action             TEXT    NOT NULL,
    target             TEXT    NOT NULL,
    reversible         INTEGER NOT NULL CHECK (reversible IN (0, 1)),
    undo_status        TEXT    NOT NULL DEFAULT 'none'
                       CHECK (undo_status IN ('none', 'pending', 'undone', 'failed')),
    created_at         TEXT    NOT NULL
);
CREATE INDEX idx_journal_classification ON journal(classification_id);
CREATE INDEX idx_journal_created_at ON journal(created_at);

CREATE TABLE exclusion (
    id          INTEGER PRIMARY KEY,
    account_id  INTEGER NOT NULL REFERENCES account(id) ON DELETE CASCADE,
    kind        TEXT    NOT NULL CHECK (kind IN ('sender', 'label', 'folder')),
    value       TEXT    NOT NULL,
    created_at  TEXT    NOT NULL,
    UNIQUE (account_id, kind, value)
);
CREATE INDEX idx_exclusion_account ON exclusion(account_id);
"#;

/// DDL v1 avec la liste des catégories substituée.
pub fn schema_v1() -> String {
    let list = CATEGORIES
        .iter()
        .map(|c| format!("'{c}'"))
        .collect::<Vec<_>>()
        .join(", ");
    SCHEMA_V1.replace("__CATEGORIES__", &list)
}

/// Schéma v2 (migration 2, LOT-06 F4) : table générique clé/valeur pour les
/// réglages applicatifs qui doivent vivre dans la base chiffrée plutôt que
/// dans `preferences.json` en clair (ex. réglage télémétrie, REQ-029 — un
/// opt-in n'est pas un secret, mais autant le garder dans le même
/// coffre-fort que le reste plutôt que dans un fichier non chiffré). Une
/// ligne par clé ; `value` est la représentation texte (ex. "true"/"false"
/// pour un booléen) — le typage reste à la charge de l'appelant, comme
/// `preferences.json` avant lui.
pub const SCHEMA_V2: &str = r#"
CREATE TABLE app_setting (
    key         TEXT    PRIMARY KEY,
    value       TEXT    NOT NULL,
    created_at  TEXT    NOT NULL,
    updated_at  TEXT    NOT NULL
);
"#;

/// DDL v2 (migration incrémentale : pas de substitution nécessaire, mais une
/// fonction pour rester symétrique avec [`schema_v1`] et l'API attendue par
/// `migrations::Migration::sql`).
pub fn schema_v2() -> String {
    SCHEMA_V2.to_string()
}

/// Schéma v3 (migration 3, LOT-V2-00 — charnière V2) : retrait du tenant
/// (REQ-007/009, plus de config tenant ni de garde de domaine), ajout des
/// entités dérivées du style d'écriture et des brouillons générés (SPEC-V2
/// §7.3). SQLite ne sachant pas faire un `DROP COLUMN`/retrait de FK propre
/// sur une table contrainte, `account` et `rule` sont reconstruites selon le
/// motif CREATE-new / INSERT-SELECT / DROP / RENAME, en préservant les
/// lignes existantes.
pub const SCHEMA_V3: &str = r#"
CREATE TABLE account_v3 (
    id          INTEGER PRIMARY KEY,
    email       TEXT    NOT NULL UNIQUE,
    status      TEXT    NOT NULL
                CHECK (status IN ('disconnected', 'connected', 'needs_reconnect')),
    history_id  TEXT,
    created_at  TEXT    NOT NULL,
    updated_at  TEXT    NOT NULL
);
INSERT INTO account_v3 (id, email, status, history_id, created_at, updated_at)
    SELECT id, email,
           CASE WHEN status = 'domain_rejected' THEN 'disconnected' ELSE status END,
           history_id, created_at, updated_at
    FROM account;
DROP TABLE account;
ALTER TABLE account_v3 RENAME TO account;

CREATE TABLE rule_v3 (
    id          INTEGER PRIMARY KEY,
    account_id  INTEGER NOT NULL REFERENCES account(id) ON DELETE CASCADE,
    category    TEXT    NOT NULL CHECK (category IN (__CATEGORIES__)),
    rule_text   TEXT    NOT NULL,
    created_at  TEXT    NOT NULL,
    updated_at  TEXT    NOT NULL
);
INSERT INTO rule_v3 (id, account_id, category, rule_text, created_at, updated_at)
    SELECT id, tenant_config_id, category, rule_text, created_at, updated_at FROM rule;
DROP TABLE rule;
ALTER TABLE rule_v3 RENAME TO rule;
CREATE INDEX idx_rule_account ON rule(account_id);

DROP TABLE tenant_config;

-- Dérivé seulement (ton, longueur, formules, signature, formalité) : jamais
-- le corps d'un mail envoyé (REQ-028/031, cf. `aucune_colonne_de_contenu_brut`).
CREATE TABLE style_profile (
    id                  INTEGER PRIMARY KEY CHECK (id = 1),
    account_id          INTEGER NOT NULL UNIQUE REFERENCES account(id) ON DELETE CASCADE,
    tone                TEXT    NOT NULL DEFAULT '',
    avg_length_chars     INTEGER NOT NULL DEFAULT 0,
    greeting_examples    TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(greeting_examples)),
    closing_examples     TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(closing_examples)),
    signature            TEXT    NOT NULL DEFAULT '',
    formality            TEXT    NOT NULL DEFAULT ''
                         CHECK (formality IN ('', 'tutoiement', 'vouvoiement')),
    version              INTEGER NOT NULL DEFAULT 0,
    last_run_at          TEXT,
    created_at           TEXT    NOT NULL,
    updated_at           TEXT    NOT NULL
);

-- Le brouillon vit dans Gmail (`drafts.create`) ; cet enregistrement n'est
-- que l'état local de l'app (statut, horodatage, version de style utilisée).
CREATE TABLE draft_record (
    id                     INTEGER PRIMARY KEY,
    email_meta_id          INTEGER NOT NULL REFERENCES email_meta(id) ON DELETE CASCADE,
    draft_text             TEXT    NOT NULL,
    status                 TEXT    NOT NULL CHECK (status IN ('created', 'edited_in_gmail')),
    style_profile_version  INTEGER,
    created_at             TEXT    NOT NULL,
    updated_at             TEXT    NOT NULL
);
CREATE INDEX idx_draft_record_email_meta ON draft_record(email_meta_id);
"#;

/// DDL v3 avec la liste des catégories substituée (même motif que
/// [`schema_v1`] pour la recréation de `rule`).
pub fn schema_v3() -> String {
    let list = CATEGORIES
        .iter()
        .map(|c| format!("'{c}'"))
        .collect::<Vec<_>>()
        .join(", ");
    SCHEMA_V3.replace("__CATEGORIES__", &list)
}

/// Schéma v4 (migration 4, Review LOT-V2-21 L-01) : index composite sur
/// `journal(action, target)`. `journal::record_once` et l'écriture de
/// journal transactionnelle de `corrections::correct_sender_with`/
/// `undo_with` filtrent toutes sur `WHERE action = ?1 AND target = ?2` à
/// chaque appel ; sans cet index la clause fait un scan complet de
/// `journal`. LOT-V2-21 ajoute `correct_sender`/`undo` comme deux nouveaux
/// appelants fréquents de ce chemin — négligeable aux volumes actuels
/// (app desktop mono-utilisateur), mais autant poser l'index avant que ça
/// ne le devienne.
pub const SCHEMA_V4: &str = r#"
CREATE INDEX idx_journal_action_target ON journal(action, target);
"#;

/// DDL v4 (migration incrémentale, pas de substitution nécessaire — même
/// motif que [`schema_v2`]).
pub fn schema_v4() -> String {
    SCHEMA_V4.to_string()
}

/// Schéma v5 (migration 5, Review LOT-V2-21 M-01 — re-revue du 2026-10-22) :
/// reconstruit `correction` avec `id INTEGER PRIMARY KEY AUTOINCREMENT`
/// (motif CREATE-new / INSERT-SELECT / DROP / RENAME déjà utilisé par
/// [`schema_v3`] pour `account`/`rule`).
///
/// Sans `AUTOINCREMENT`, SQLite réutilise le rowid de la ligne la plus haute
/// dès qu'elle est supprimée et que la table redevient vide — vérifié
/// empiriquement (CLI `sqlite3`) lors de la re-revue. Le premier correctif
/// M-01 avait fermé cette fenêtre avec un compteur de processus
/// (`CORRECTION_APPLY_SEQ`, `corrections.rs`), mais ce compteur repartait à
/// zéro à chaque redémarrage de l'app : une re-revue a reproduit la
/// collision de cible de journal après un cycle « corriger → annuler →
/// fermer l'app → rouvrir → ré-appliquer » (scénario ordinaire pour une app
/// desktop). `AUTOINCREMENT` ferme la fenêtre pour de bon, au niveau du
/// schéma, sans aucun état applicatif à maintenir : SQLite persiste dans
/// `sqlite_sequence` le plus haut rowid jamais utilisé par la table, y
/// compris pour les lignes migrées avec leur `id` explicite (vérifié
/// empiriquement : un `INSERT` avec `id` explicite plus grand que la
/// séquence courante la met à jour) — aucune ligne existante ne perd son
/// identifiant, et aucun identifiant futur ne sera jamais réattribué, même
/// après un redémarrage. Préférée à l'alternative (compteur persisté dans
/// `app_setting`) : celle-ci aurait nécessité une lecture-incrémentation-
/// écriture supplémentaire dans la même transaction à chaque correction/
/// annulation, pour contourner un problème que le moteur SQL résout déjà
/// nativement et sans aucune écriture additionnelle.
///
/// `correction.id` n'est référencé par aucune clé étrangère d'une autre
/// table (seule `correction.classification_id` référence `classification`,
/// dans l'autre sens) : la reconstruction ne touche aucune donnée hors de
/// cette table. `idx_correction_classification` est recréé à l'identique.
pub const SCHEMA_V5: &str = r#"
CREATE TABLE correction_v5 (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    classification_id  INTEGER NOT NULL REFERENCES classification(id) ON DELETE CASCADE,
    old_category       TEXT    NOT NULL CHECK (old_category IN (__CATEGORIES__)),
    new_category       TEXT    NOT NULL CHECK (new_category IN (__CATEGORIES__)),
    few_shot_example   TEXT    NOT NULL,
    created_at         TEXT    NOT NULL
);
INSERT INTO correction_v5 (id, classification_id, old_category, new_category, few_shot_example, created_at)
    SELECT id, classification_id, old_category, new_category, few_shot_example, created_at FROM correction;
DROP TABLE correction;
ALTER TABLE correction_v5 RENAME TO correction;
CREATE INDEX idx_correction_classification ON correction(classification_id);
"#;

/// DDL v5 avec la liste des catégories substituée (même motif que
/// [`schema_v1`]/[`schema_v3`] pour la recréation de table).
pub fn schema_v5() -> String {
    let list = CATEGORIES
        .iter()
        .map(|c| format!("'{c}'"))
        .collect::<Vec<_>>()
        .join(", ");
    SCHEMA_V5.replace("__CATEGORIES__", &list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::types::EmailCategory;

    #[test]
    fn categories_alignees_sur_email_category() {
        let all = [
            EmailCategory::Urgent,
            EmailCategory::ARepondre,
            EmailCategory::Facture,
            EmailCategory::Newsletter,
            EmailCategory::Info,
            EmailCategory::Autre,
            EmailCategory::AVerifier,
            EmailCategory::ARevoir,
        ];
        let serialized: Vec<String> = all
            .iter()
            .map(|c| {
                serde_json::to_value(c)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(serialized, CATEGORIES);
    }

    #[test]
    fn aucune_colonne_de_contenu_brut() {
        for ddl in [
            schema_v1(),
            schema_v2(),
            schema_v3(),
            schema_v4(),
            schema_v5(),
        ] {
            let ddl = ddl.to_lowercase();
            for forbidden in ["body", "html", "snippet", "raw", "content", "payload"] {
                assert!(!ddl.contains(forbidden), "colonne interdite : {forbidden}");
            }
            assert!(!ddl.contains("__categories__"));
        }
    }
}
