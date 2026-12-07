//! Outil de recette (dev uniquement, jamais livré) : relit en lecture seule
//! (`gmail.readonly`) les mails de la mini-simulation et écrit, dans le
//! fichier passé en argument, les blocs exacts envoyés au modèle + le prompt
//! système et le schéma. Sert à mesurer les variantes de classification
//! (F20 confiance, F21 extractions) hors de l'app.
//!
//! Le fichier produit contient du contenu de mail : à écrire hors du dépôt.
//!
//! ```text
//! LOCAMAIL_DEV_FILE_SECRETS=1 cargo run --example dump_mails -- /chemin/mails.json [N]
//! ```

use locamail_lib::classify::{output_schema, system_prompt, ClassifierConfig};
use locamail_lib::gmail_client::GmailClient;
use locamail_lib::normalize::{from_gmail_message, normalize};
use locamail_lib::oauth;
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("usage : dump_mails <fichier.json> [N]")?;
    let n: u32 = args.next().map(|s| s.parse()).transpose()?.unwrap_or(50);

    let token = oauth::access_token().await?;
    let gmail = GmailClient::production()?;
    let mut mails = Vec::new();
    for id in gmail.list_message_ids(&token, n).await? {
        let message = gmail.get_message(&token, &id).await?;
        let email = normalize(&from_gmail_message(&message));
        mails.push(json!({
            "id": id,
            "subject": email.subject,
            "from": email.from,
            "block": email.to_prompt_block(),
        }));
    }
    let doc = json!({
        "system": system_prompt(&ClassifierConfig::default()),
        "schema": output_schema(),
        "mails": mails,
    });
    std::fs::write(&out, serde_json::to_vec_pretty(&doc)?)?;
    eprintln!(
        "{} mails écrits",
        doc["mails"].as_array().map_or(0, Vec::len)
    );
    Ok(())
}
