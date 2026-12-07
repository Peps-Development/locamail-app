//! Lecture du corps complet d'un mail à la demande (REQ-050). Propriétaire :
//! LOT-V2-05.
//!
//! [`get_full_message_body`] récupère le message via Gmail
//! (`messages.get?format=full`, `gmail.readonly`) et renvoie son corps en
//! texte brut, **sans jamais le tronquer** — [`crate::gmail_client::
//! GmailClient::get_message_full`] porte le décodage HTML→texte, ce module
//! n'orchestre que la résolution du token et du client. Invariant de schéma
//! préservé (SPEC-V2 §7.3, RV-11) : ce module ne persiste JAMAIS le corps
//! d'un mail — aucune colonne `body`/`html`/`snippet`/`raw`/`content`/
//! `payload` n'existe ni n'est ajoutée par ce lot (`store/schema.rs`/
//! `store/migrations.rs` restent gelés, et ce module n'importe même pas
//! [`crate::store`]). Le corps complet reste une valeur de retour
//! transitoire tenue en mémoire uniquement — jamais un `INSERT`/`UPDATE`,
//! jamais un cache disque, jamais une trace en log (REQ-029 : ce module ne
//! contient aucun appel `tracing::*!`).
//!
//! Reconnexion (REQ-010, « comme V1 ») : [`crate::oauth::access_token`]
//! détecte déjà `invalid_grant` au refresh et renvoie une erreur de
//! reconnexion avant que ce module construise le moindre [`GmailClient`] —
//! le `?` de [`get_full_message_body`] propage cette erreur et **aucun**
//! appel Gmail n'est émis dans ce cas, exactement comme
//! `simulation::run_mini_simulation` / `sync::run_sync_with_progress`.

use crate::error::AppResult;
use crate::gmail_client::GmailClient;
use crate::oauth;

/// Récupère le corps complet du mail `gmail_id` depuis Gmail
/// (`gmail.readonly`) et le renvoie en texte brut, **jamais persisté**
/// (§7.3). Assemble les dépendances de production (token, client Gmail) puis
/// délègue à [`get_full_message_body_with`] (testable sans Trousseau ni
/// Gmail réels — même motif que `simulation::run_mini_simulation`).
///
/// Non testée directement ici (elle appellerait le Trousseau macOS réel via
/// `oauth::access_token`) : le comportement « `invalid_grant` → erreur de
/// reconnexion, aucun appel Gmail » est entièrement délégué à
/// `oauth::access_token`/`access_token_in`, déjà éprouvé de bout en bout par
/// `tests/oauth.rs` — exactement comme `simulation::run_mini_simulation` /
/// `sync::run_sync_with_progress` ne le re-testent pas non plus eux-mêmes.
pub async fn get_full_message_body(gmail_id: String) -> AppResult<String> {
    let token = oauth::access_token().await?;
    let gmail = GmailClient::from_env()?;
    get_full_message_body_with(&token, &gmail, &gmail_id).await
}

/// Cœur testable (dépendances déjà résolues — mock Gmail en test). N'a
/// aucune dépendance au store local : par construction, cette fonction ne
/// peut pas écrire en base, quel que soit son appelant.
async fn get_full_message_body_with(
    access_token: &str,
    gmail: &GmailClient,
    gmail_id: &str,
) -> AppResult<String> {
    let body = gmail.get_message_full(access_token, gmail_id).await?;
    Ok(body.text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;
    use crate::keychain::MemorySecretStore;
    use crate::normalize;
    use crate::store::{self, Store};
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    use std::collections::BTreeMap;
    use std::io::{Read, Write};

    /// Mock Gmail minimal, auto-contenu (même motif que
    /// `gmail_client::tests::start_single_response` — les tests unitaires de
    /// `src/` n'atteignent pas le harnais `tests/support/`).
    fn start_single_response(status: u16, body: serde_json::Value) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock mail_body");
        let addr = listener.local_addr().expect("adresse mock mail_body");
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let bytes = serde_json::to_vec(&body).unwrap_or_default();
                let head = format!(
                    "HTTP/1.1 {status} x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&bytes);
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        });
        format!("http://{addr}")
    }

    fn table_row_counts(store: &Store) -> BTreeMap<String, i64> {
        let conn = store.conn();
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .unwrap();
        let tables: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        tables
            .into_iter()
            .map(|t| {
                let count: i64 = conn
                    .query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0))
                    .unwrap();
                (t, count)
            })
            .collect()
    }

    fn fresh_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join(store::DB_FILE_NAME);
        let secrets = MemorySecretStore::new();
        let s = Store::open_with(&path, &secrets).unwrap();
        (dir, s)
    }

    #[tokio::test]
    async fn get_full_message_body_with_renvoie_le_corps_complet_sans_troncature_ni_ecriture_base()
    {
        // ≫ MAX_BODY_CHARS (6000) : prouve l'absence de troncature (REQ-050),
        // à la différence du pipeline de classification (`normalize::normalize`).
        let long = "Paragraphe de test très long. ".repeat(400);
        let html = format!("<html><body><p>{long}</p></body></html>");
        let encoded = URL_SAFE_NO_PAD.encode(html.as_bytes());
        let message = serde_json::json!({
            "id": "g1",
            "payload": {
                "mimeType": "text/html",
                "headers": [],
                "body": { "data": encoded }
            }
        });
        let url = start_single_response(200, message);
        let gmail = GmailClient::new(url).unwrap();

        let (_dir, store) = fresh_store();
        let before = table_row_counts(&store);

        let body = get_full_message_body_with("token", &gmail, "g1")
            .await
            .unwrap();

        assert!(
            body.chars().count() > normalize::MAX_BODY_CHARS,
            "le corps complet ne doit pas être tronqué à MAX_BODY_CHARS"
        );
        assert!(body.contains("Paragraphe de test"));

        let after = table_row_counts(&store);
        assert_eq!(
            before, after,
            "aucune table ne doit changer pendant la lecture du corps complet"
        );
    }

    #[tokio::test]
    async fn get_full_message_body_with_erreur_gmail_generique_sans_contenu() {
        let url = start_single_response(500, serde_json::json!({ "error": "boom" }));
        let gmail = GmailClient::new(url).unwrap();
        let err = get_full_message_body_with("token", &gmail, "g1")
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Gmail(_)));
    }

    /// REQ-050 crit. 2 / §7.3 : aucune table du schéma n'expose de colonne
    /// susceptible de persister un corps de mail — revue de code exécutable,
    /// à l'image des gardes statiques de `gmail_client.rs`.
    #[test]
    fn aucune_colonne_de_corps_dans_le_schema() {
        let (_dir, store) = fresh_store();
        let forbidden = ["body", "html", "snippet", "raw", "content", "payload"];
        let conn = store.conn();
        let mut tables_stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .unwrap();
        let tables: Vec<String> = tables_stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for table in tables {
            let mut info_stmt = conn
                .prepare(&format!("PRAGMA table_info({table})"))
                .unwrap();
            let cols: Vec<String> = info_stmt
                .query_map([], |r| r.get::<_, String>(1))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            for col in cols {
                let lower = col.to_ascii_lowercase();
                assert!(
                    !forbidden.iter().any(|f| lower.contains(f)),
                    "colonne suspecte {table}.{col} : pourrait persister un corps de mail"
                );
            }
        }
    }
}
