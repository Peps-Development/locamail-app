//! Outil de recette (dev uniquement, jamais livré) : classe avec le code de
//! l'app (`classify::classify`) les mails extraits par `dump_mails`, contre un
//! moteur Ollama déjà démarré, et affiche catégorie, confiance et extractions.
//!
//! ```text
//! cargo run --example bench_classify -- /chemin/mails.json http://127.0.0.1:11434
//! ```

use locamail_lib::classify::{category_str, classify, ClassifierConfig};
use locamail_lib::engine::OllamaClient;
use serde_json::Value;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or("usage : bench_classify <mails.json> <url moteur>")?;
    let url = args
        .next()
        .ok_or("usage : bench_classify <mails.json> <url moteur>")?;
    let doc: Value = serde_json::from_slice(&std::fs::read(path)?)?;
    let client = OllamaClient::new(url)?;
    let cfg = ClassifierConfig::default();
    let started = std::time::Instant::now();
    for mail in doc["mails"].as_array().ok_or("mails absents")? {
        let id = mail["id"].as_str().unwrap_or_default();
        let block = mail["block"].as_str().unwrap_or_default();
        let subject: String = mail["subject"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(50)
            .collect();
        let o = classify(&client, &cfg, id, block).await?;
        let c = &o.classification;
        println!(
            "{:<11} {:.2} {subject} | {:?}",
            category_str(c.category),
            c.confidence,
            c.actions
        );
    }
    println!("durée {} s", started.elapsed().as_secs());
    Ok(())
}
