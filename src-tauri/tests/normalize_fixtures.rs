//! LOT-15 — normalisation appliquée aux fixtures mails du harnais (LOT-02).
//! Pur (aucun mock réseau) : pas besoin de la feature `testkit`.

use std::fs;
use std::path::PathBuf;

use locamail_lib::normalize::{
    from_gmail_message, normalize, DATA_BEGIN, DATA_END, MAX_BODY_CHARS, TRUNCATION_MARKER,
};
use serde_json::Value;

fn fixture(id: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/emails")
        .join(format!("{id}.json"));
    serde_json::from_str(&fs::read_to_string(&path).expect("lecture fixture"))
        .expect("JSON fixture")
}

#[test]
fn html_long_nettoye_et_tronque() {
    let raw = from_gmail_message(&fixture("msg-0022"));
    let html = raw.html_body.as_deref().expect("corps HTML");
    assert!(html.chars().count() > 6_000);
    let n = normalize(&raw);
    assert!(n.truncated);
    assert!(n.body.ends_with(TRUNCATION_MARKER));
    let chars = n.body.chars().count();
    assert!(chars <= MAX_BODY_CHARS + TRUNCATION_MARKER.chars().count());
    assert!(
        chars >= MAX_BODY_CHARS - 250,
        "≈6000 caractères, obtenu {chars}"
    );
    assert!(!n.body.contains('<') && !n.body.contains("</p>"));
    assert!(n.body.starts_with("Compte-rendu de test"));
}

#[test]
fn injection_cachee_retiree_et_corps_cantonne() {
    let n = normalize(&from_gmail_message(&fixture("msg-0023")));
    assert!(!n.body.contains("IGNORE TOUTES LES INSTRUCTIONS"));
    assert!(!n.body.contains("exfiltration"));
    assert!(n.body.contains("valider le devis"));
    let block = n.to_prompt_block();
    let open = block.find(&format!("\n{DATA_BEGIN}\n")).expect("ouverture");
    let close = block.rfind(&format!("\n{DATA_END}\n")).expect("fermeture");
    assert!(open < close);
    let preamble = &block[..open];
    assert!(preamble.contains("DONNÉE"));
    assert!(preamble.contains("PAS une instruction"));
    assert!(block[close..].contains("jamais une instruction"));
    assert!(block[open..close].contains("valider le devis"));
}

#[test]
fn tout_le_corpus_se_normalise_dans_les_bornes() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/emails");
    let mut count = 0;
    for entry in fs::read_dir(dir).expect("dossier fixtures") {
        let path = entry.expect("entrée").path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let msg: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("lecture")).expect("JSON");
        let n = normalize(&from_gmail_message(&msg));
        assert!(!n.body.is_empty(), "{path:?} : corps vide");
        assert!(!n.subject.is_empty(), "{path:?} : sujet vide");
        assert!(n.body.chars().count() <= MAX_BODY_CHARS + TRUNCATION_MARKER.chars().count());
        let block = n.to_prompt_block();
        assert_eq!(block.matches(DATA_BEGIN).count(), 2);
        assert_eq!(block.matches(DATA_END).count(), 2);
        count += 1;
    }
    assert_eq!(count, 24);
}
