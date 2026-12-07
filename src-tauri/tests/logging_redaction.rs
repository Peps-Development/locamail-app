//! LOT-06 / REQ-029 crit. 1 : après un traitement simulé des mails fixtures
//! (LOT-02), ni le tampon de logs ni le fichier exporté ne contiennent de
//! sujet, corps, extrait, expéditeur/destinataire ou jeton.

#[allow(dead_code)]
#[path = "support/fixtures.rs"]
mod fixtures;

use std::sync::Arc;

use base64::Engine as _;
use locamail_lib::logging::{export_buffer_to, opaque_id, LogBuffer, Redacted, RedactingLayer};
use serde_json::Value;
use tracing_subscriber::layer::SubscriberExt;

struct Mail {
    id: String,
    subject: String,
    from: String,
    to: String,
    snippet: String,
    body: String,
}

fn header(mail: &Value, name: &str) -> String {
    mail["payload"]["headers"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|h| h["name"].as_str() == Some(name))
        .and_then(|h| h["value"].as_str())
        .unwrap_or_default()
        .to_string()
}

fn collect_bodies(part: &Value, out: &mut String) {
    if let Some(data) = part["body"]["data"].as_str() {
        let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        if let Ok(bytes) = engine.decode(data.trim_end_matches('=')) {
            out.push_str(&String::from_utf8_lossy(&bytes));
            out.push('\n');
        }
    }
    for p in part["parts"].as_array().into_iter().flatten() {
        collect_bodies(p, out);
    }
}

fn load_mails() -> Vec<Mail> {
    fixtures::load_email_fixtures()
        .iter()
        .map(|m| {
            let mut body = String::new();
            collect_bodies(&m["payload"], &mut body);
            Mail {
                id: m["id"].as_str().unwrap_or_default().to_string(),
                subject: header(m, "Subject"),
                from: header(m, "From"),
                to: header(m, "To"),
                snippet: m["snippet"].as_str().unwrap_or_default().to_string(),
                body,
            }
        })
        .collect()
}

/// Simule le traitement d'un mail tel qu'un lot aval le journaliserait,
/// y compris des usages maladroits (champs bruts nommés sensibles, texte libre
/// dans un champ neutre, adresse/jeton interpolés dans le message).
fn simulate_processing(mail: &Mail) {
    let id = opaque_id(&mail.id);
    tracing::info!(mail = %id, body_len = mail.body.len() as u64, "mail normalisé");
    tracing::debug!(mail = %id, subject = ?Redacted(&mail.subject), sender = ?Redacted(&mail.from),
        "classification demandée");
    // Usages maladroits : doivent quand même être expurgés.
    tracing::warn!(mail = %id, subject = %mail.subject, from = %mail.from, to = %mail.to,
        snippet = %mail.snippet, "réponse modèle invalide");
    tracing::warn!(mail = %id, detail = %mail.body, reason = %mail.subject, "texte libre en champ neutre");
    tracing::error!(mail = %id, "échec Gmail pour {} avec Bearer ya29.a0AfH6SMBxFAKEtoken0123456789abcdef", mail.from);
    tracing::info!(mail = %id, summary = ?Redacted("Le client demande une signature"), "résumé produit");
}

fn forbidden_fragments(mails: &[Mail]) -> Vec<String> {
    let mut out = Vec::new();
    for m in mails {
        for s in [&m.subject, &m.from, &m.to, &m.snippet] {
            if s.trim().len() >= 6 {
                out.push(s.trim().to_string());
            }
        }
        for line in m.body.lines() {
            if line.trim().len() >= 12 {
                out.push(line.trim().to_string());
            }
        }
    }
    out.push("ya29.a0AfH6SMBxFAKEtoken".into());
    out.push("Le client demande une signature".into());
    out
}

#[test]
fn logs_et_export_ne_contiennent_aucun_contenu_de_mail() {
    let mails = load_mails();
    assert!(mails.len() >= 10, "fixtures LOT-02 attendues");
    assert!(mails.iter().any(|m| !m.body.is_empty()), "corps décodés");

    let buffer = Arc::new(LogBuffer::new(10_000));
    let subscriber = tracing_subscriber::registry().with(RedactingLayer::new(Arc::clone(&buffer)));
    tracing::subscriber::with_default(subscriber, || {
        for m in &mails {
            simulate_processing(m);
        }
    });
    assert_eq!(buffer.len(), mails.len() * 6);

    let dir = tempfile::tempdir().unwrap();
    let path = export_buffer_to(dir.path(), &buffer).unwrap();
    assert!(path.is_absolute());
    let exported = std::fs::read_to_string(&path).unwrap();
    let in_memory = buffer.snapshot().join("\n");

    for fragment in forbidden_fragments(&mails) {
        assert!(
            !in_memory.contains(&fragment),
            "fuite en mémoire : {fragment:?}"
        );
        assert!(
            !exported.contains(&fragment),
            "fuite dans l'export : {fragment:?}"
        );
    }
    assert!(
        !exported.contains('@'),
        "aucune adresse e-mail dans l'export"
    );
    // Les métadonnées utiles au support restent présentes.
    assert!(exported.contains("mail=m-"));
    assert!(exported.contains("body_len="));
    assert!(exported.contains("[REDACTED]"));
}
