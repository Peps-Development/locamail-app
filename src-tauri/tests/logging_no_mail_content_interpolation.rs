//! F5 / SEC-001 / REQ-029 — garde-fou déterministe pour la seule garantie de
//! `src/logging.rs` qui repose encore sur une convention plutôt que sur un
//! mécanisme : « Ne jamais interpoler du contenu dans le **message** d'un
//! log » (voir le commentaire de tête de ce module). La [`RedactingLayer`]
//! expurge déjà les CHAMPS structurés par nom (`subject`, `body`, `from`…)
//! quelle que soit leur valeur, et passe le `message` formaté dans [`scrub`]
//! — un filet de secours qui ne masque que ce qui *ressemble* à un email ou
//! un jeton, pas du texte libre arbitraire (un nom d'expéditeur, un objet
//! sans caractère spécial…). Si un futur appel interpole directement une
//! variable de contenu mail dans le message plutôt que de la passer en champ
//! nommé (`?Redacted(...)` ou `%opaque_id(...)`), ce filet ne la rattrape
//! pas forcément. Ce test rejoue mécaniquement la convention documentée,
//! comme `tests/no_control_http_server.rs` le fait pour la surface réseau :
//! il relit tout `src/**/*.rs` et échoue si un appel
//! `tracing::{info,warn,error,debug,trace}!` (ou sans le préfixe
//! `tracing::`) interpole, dans son message, un identifiant dont le nom
//! évoque un contenu de mail.
//!
//! Revue manuelle complémentaire (F5, 2026-10-05) : tous les sites de log
//! actuels de `src/` ont été relus — aucune fuite trouvée (voir HANDOFF/commit).
//! Ce test est le filet qui empêche une régression future, pas une preuve
//! que la revue manuelle reste inutile pour un nouveau site de log.
//!
//! **Étendu LOT-V2-08** (SPEC-V2 REQ-029, AC-V2-039) : `SENSITIVE_IDENTS`
//! couvre désormais aussi le brouillon généré/aperçu éditable (`draft.rs`,
//! `DraftPreview.text`), le corps complet de mail lu à la demande
//! (`mail_body.rs`, REQ-050) et le contenu du profil de style dérivé
//! (`style_profile.rs` : ton, formules, signature, formalité) — mêmes
//! fragments que `src/logging.rs::SENSITIVE_PARTS` (volontairement
//! dupliqués, ce test vise le texte source indépendamment de
//! l'implémentation). Comme pour V1, zéro site de log actuel n'interpole
//! l'un de ces identifiants (`draft.rs`/`style_profile.rs`/`mail_body.rs` ne
//! contiennent eux-mêmes aucun appel `tracing::*!` — voir leur doc de
//! module) : cette extension est un filet anti-régression, pas un correctif.
//!
//! ## Deux formes d'interpolation Rust couvertes
//! 1. identifiant capturé (édition 2021) : `tracing::warn!("objet : {subject}")`
//! 2. positionnel : `tracing::warn!("objet : {}", subject)` (ou `msg.subject`,
//!    `&body`, `email.sender`…)
//!
//! ## Ce que ce test NE fait PAS
//! - Ce n'est pas un parseur Rust complet : analyse textuelle volontairement
//!   simple (balance parenthèses/chaînes, scission des arguments de haut
//!   niveau), à l'image des autres gardes-fous « revue de code exécutable »
//!   de ce dossier.
//! - Les commentaires (`//`, `///`, `//!`, `/* */`) sont retirés avant
//!   l'analyse : `src/logging.rs` documente volontairement le motif interdit
//!   en exemple (`warn!("… {}", subject)`) dans sa doc de tête — sans ce
//!   retrait, ce test se déclencherait sur sa propre documentation.
//! - Un identifiant positionnel enveloppé par un wrapper sûr reconnu
//!   (`Redacted(...)`, `Redacted::new(...)`, `opaque_id(...)`, `scrub(...)`,
//!   `scrub_emails(...)`) n'est jamais signalé.
//! - Faux positifs attendus et acceptés : un identifiant qui *ressemble* au
//!   motif sensible sans porter de contenu mail (ex. un `body` de réponse
//!   HTTP). À traiter via `ALLOWLIST` ci-dessous (entrée explicite et
//!   commentée), jamais en retirant un mot de `SENSITIVE_IDENTS`.

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("lecture {}: {e}", path.display()))
}

/// Tous les fichiers `.rs` sous `src/` (même convention que
/// `tests/no_control_http_server.rs::all_rust_files`).
fn all_rust_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&src_dir(), &mut out);
    out
}

/// Fragments de nom évoquant un contenu de mail. Reprend le vocabulaire de
/// `logging::SENSITIVE_PARTS`/`SENSITIVE_EXACT` (volontairement dupliqué —
/// ce test vise le *texte source*, indépendamment de l'implémentation
/// qu'il garde honnête), restreint aux identifiants qui désignent du
/// contenu de mail à proprement parler (secrets/jetons/mots de passe sont
/// un autre risque, déjà couvert par la détection de jeton de `scrub`, et
/// hors du périmètre REQ-029 visé ici).
const SENSITIVE_IDENTS: &[&str] = &[
    "subject",
    "body",
    "snippet",
    "sender",
    "recipient",
    "summary",
    "content",
    "excerpt",
    "attachment",
    "html",
    // Étendu V2 (LOT-V2-08, SPEC-V2 REQ-029, AC-V2-039) : corps de
    // brouillon/aperçu éditable (`draft.rs`, `DraftPreview.text` — "text"
    // couvert ci-dessous par `SENSITIVE_WORDS`), corps complet de mail lu à
    // la demande (`mail_body.rs`, REQ-050 — "mail_body" déjà couvert par
    // substring sur "body" ; redondant ici pour la lisibilité) et contenu du
    // profil de style (`style_profile.rs` : ton, formules, signature,
    // formalité).
    "draft",
    "preview",
    "style",
    "tone",
    "signature",
    "greeting",
    "closing",
    "formality",
];
/// `from`/`to`/`text` seuls (sans préfixe/suffixe) : trop courts pour un
/// `.contains()` sans faux positifs massifs (`to` matche `token`,
/// `from` matche `fromage`...). Vérifiés à part, en mot entier.
const SENSITIVE_WORDS: &[&str] = &["from", "to", "text", "email"];

/// Exceptions explicites et justifiées : `(fichier relatif à `src/`, extrait
/// unique et suffisamment spécifique de la ligne incriminée)`. Vide
/// aujourd'hui : la revue F5 (2026-10-05) n'a trouvé aucun site de log
/// existant interpolant du contenu mail dans son message. Ajouter une
/// entrée ICI avec la raison en commentaire plutôt que d'élargir/retirer un
/// motif de `SENSITIVE_IDENTS`/`SENSITIVE_WORDS`.
const ALLOWLIST: &[(&str, &str)] = &[
    // Exemple (à copier/adapter) :
    // ("download.rs", "status = code"), // "to" matché par erreur dans un mot voisin, pas du contenu mail.
];

fn is_allowlisted(rel_path: &str, line_or_call: &str) -> bool {
    ALLOWLIST
        .iter()
        .any(|(f, needle)| *f == rel_path && line_or_call.contains(needle))
}

fn is_sensitive_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_IDENTS.iter().any(|p| lower.contains(p)) || SENSITIVE_WORDS.contains(&lower.as_str())
}

/// Retire `// …`, `/// …`, `//! …` et `/* … */` tout en respectant les
/// chaînes littérales (pour ne pas tronquer un `"http://"` par exemple).
/// Non-récursif pour les blocs imbriqués (absents de ce code source).
fn strip_comments(content: &str) -> String {
    let bytes = content.as_bytes();
    let mut out = String::with_capacity(content.len());
    let mut i = 0usize;
    let mut in_string = false;
    let mut escape = false;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            out.push(c as char);
            if escape {
                escape = false;
            } else if c == b'\\' {
                escape = true;
            } else if c == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }
        if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i < bytes.len() && !(bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/')) {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        out.push(c as char);
        i += 1;
    }
    out
}

/// Index de la parenthèse fermante correspondant à celle en `open_idx`
/// (qui DOIT être `(`), en respectant les chaînes littérales.
fn matching_paren(bytes: &[u8], open_idx: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut i = open_idx;
    let mut in_string = false;
    let mut escape = false;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            if escape {
                escape = false;
            } else if c == b'\\' {
                escape = true;
            } else if c == b'"' {
                in_string = false;
            }
        } else {
            match c {
                b'"' => in_string = true,
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// Corps (texte des arguments, parenthèses exclues) de chaque appel
/// `tracing::{info,warn,error,debug,trace}!(...)` (préfixe `tracing::`
/// optionnel — couvre un éventuel `use tracing::warn;`) trouvé dans
/// `content` (déjà débarrassé de ses commentaires).
fn log_macro_call_bodies(content: &str) -> Vec<String> {
    let re = Regex::new(r"(?:\btracing::)?\b(?:info|warn|error|debug|trace)!\s*\(").unwrap();
    let bytes = content.as_bytes();
    let mut out = Vec::new();
    for m in re.find_iter(content) {
        let open = m.end() - 1;
        if bytes.get(open) != Some(&b'(') {
            continue;
        }
        if let Some(close) = matching_paren(bytes, open) {
            out.push(content[open + 1..close].to_string());
        }
    }
    out
}

/// Tous les littéraux `"..."` présents dans `text`, où qu'ils apparaissent
/// (y compris imbriqués dans un appel de champ, ex. `field = format!("...")`)
/// — on veut détecter une interpolation sensible partout dans l'appel, pas
/// seulement dans ce qui serait strictement « le » message.
fn string_literals(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let start = i + 1;
            let mut j = start;
            let mut escape = false;
            while j < bytes.len() {
                let c = bytes[j];
                if escape {
                    escape = false;
                } else if c == b'\\' {
                    escape = true;
                } else if c == b'"' {
                    break;
                }
                j += 1;
            }
            out.push(&text[start..j.min(bytes.len())]);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// Scission des arguments de `text` au premier niveau (virgules hors
/// parenthèses/crochets/accolades et hors chaînes littérales).
fn top_level_segments(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape = false;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            if escape {
                escape = false;
            } else if c == b'\\' {
                escape = true;
            } else if c == b'"' {
                in_string = false;
            }
        } else {
            match c {
                b'"' => in_string = true,
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b',' if depth == 0 => {
                    out.push(text[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    let last = text[start..].trim();
    if !last.is_empty() {
        out.push(last);
    }
    out
}

/// Wrappers reconnus comme sûrs (jamais un leak, quel que soit le nom de
/// l'identifiant qu'ils enveloppent) : alignés sur `src/logging.rs`.
const SAFE_WRAPPERS: &[&str] = &[
    "Redacted(",
    "Redacted::new(",
    "opaque_id(",
    "scrub(",
    "scrub_emails(",
];

/// Dernier segment d'identifiant d'une expression positionnelle (`msg.subject`,
/// `&email.sender`, `foo.bar()`…), ou `None` si l'expression est un littéral,
/// un appel vide, ou enveloppée par un [`SAFE_WRAPPERS`].
fn tail_ident(expr: &str) -> Option<String> {
    let mut e = expr.trim();
    if e.starts_with('"') {
        return None; // littéral, pas un identifiant interpolé.
    }
    loop {
        let stripped = e
            .strip_prefix('&')
            .or_else(|| e.strip_prefix('*'))
            .or_else(|| e.strip_prefix('%'))
            .or_else(|| e.strip_prefix('?'));
        match stripped {
            Some(s) => e = s.trim_start(),
            None => break,
        }
    }
    if SAFE_WRAPPERS.iter().any(|w| e.starts_with(w)) {
        return None;
    }
    let before_call = e.split('(').next().unwrap_or(e);
    let last_seg = before_call.rsplit(['.', ':']).next().unwrap_or(before_call);
    let cleaned: String = last_seg
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Analyse un appel de log (corps déjà extrait) et renvoie une description
/// par interpolation sensible trouvée (vide si rien à signaler).
fn findings_in_call(body: &str) -> Vec<String> {
    let mut findings = Vec::new();

    // 1) Identifiant capturé (édition 2021) dans n'importe quel littéral de
    //    l'appel : `"... {subject} ..."`, `"... {msg.subject} ..."`.
    let capture_re = Regex::new(r"\{([A-Za-z_][A-Za-z0-9_.]*)(:[^{}]*)?\}").unwrap();
    for literal in string_literals(body) {
        for cap in capture_re.captures_iter(literal) {
            let path = &cap[1];
            let last = path.rsplit('.').next().unwrap_or(path);
            if is_sensitive_name(last) {
                findings.push(format!("identifiant capturé `{{{path}}}` dans un message"));
            }
        }
    }

    // 2) Positionnel : littéral contenant un `{}` nu, suivi d'arguments
    //    positionnels dont le dernier segment est sensible.
    let segments = top_level_segments(body);
    for (idx, seg) in segments.iter().enumerate() {
        let trimmed = seg.trim();
        let is_bare_literal =
            trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2;
        if is_bare_literal && trimmed.contains("{}") {
            for later in &segments[idx + 1..] {
                if let Some(name) = tail_ident(later) {
                    if is_sensitive_name(&name) {
                        findings.push(format!(
                            "argument positionnel `{later}` (`{name}`) interpolé dans un message"
                        ));
                    }
                }
            }
        }
    }

    findings
}

#[test]
fn aucun_log_ninterpole_de_contenu_mail_dans_son_message() {
    let mut offenders = Vec::new();
    for path in all_rust_files() {
        let raw = read(&path);
        let content = strip_comments(&raw);
        let rel = path
            .strip_prefix(src_dir())
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        for body in log_macro_call_bodies(&content) {
            for finding in findings_in_call(&body) {
                if is_allowlisted(&rel, &body) {
                    continue;
                }
                offenders.push(format!("{rel}: {finding} (appel: {body})"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "REQ-029 : appel(s) de log interpolant du contenu mail dans leur message \
         (champ nommé + Redacted/opaque_id attendu, jamais une interpolation directe) :\n{}",
        offenders.join("\n")
    );
}

#[cfg(test)]
mod meta_tests {
    //! Teste le détecteur lui-même : doit s'allumer sur le motif interdit
    //! documenté par `src/logging.rs` et rester silencieux sur le motif
    //! recommandé par ce même module.
    use super::*;

    #[test]
    fn detecte_interpolation_positionnelle() {
        let body = r#"mail = %opaque_id(mail_id), "sortie invalide pour {}", subject"#;
        assert!(!findings_in_call(body).is_empty());
    }

    #[test]
    fn detecte_interpolation_de_champ_imbrique() {
        let body = r#""échec Gmail pour {} avec Bearer ya29.x", mail.from"#;
        assert!(!findings_in_call(body).is_empty());
    }

    #[test]
    fn detecte_identifiant_capture_edition_2021() {
        let body = r#""objet : {subject}""#;
        assert!(!findings_in_call(body).is_empty());
    }

    #[test]
    fn silencieux_sur_le_motif_recommande() {
        let body = r#"mail = %opaque_id(&msg.id), subject = ?Redacted(&msg.subject), "classification échouée""#;
        assert!(findings_in_call(body).is_empty());
    }

    #[test]
    fn silencieux_sur_opaque_id_positionnel() {
        let body = r#""mail {} traité", opaque_id(&id)"#;
        assert!(findings_in_call(body).is_empty());
    }

    #[test]
    fn silencieux_sans_interpolation() {
        let body =
            r#"target: "install", step = ?step, kind = ?e.kind(), "étape d'installation en échec""#;
        assert!(findings_in_call(body).is_empty());
    }

    /// LOT-V2-08 (REQ-029 étendu, AC-V2-039) : contenu de brouillon /
    /// aperçu éditable.
    #[test]
    fn detecte_contenu_de_brouillon_et_apercu_v2() {
        for body in [
            r#""aperçu généré : {}", draft.draft_text"#,
            r#""aperçu de brouillon : {}", preview.text"#,
        ] {
            assert!(!findings_in_call(body).is_empty(), "non détecté : {body}");
        }
    }

    /// LOT-V2-08 (REQ-029 étendu, AC-V2-039) : contenu de profil de style
    /// (ton, formules de salutation/clôture, signature, formalité).
    #[test]
    fn detecte_contenu_de_profil_de_style_v2() {
        for body in [
            r#""ton détecté : {}", profile.tone"#,
            r#""signature détectée : {signature}""#,
            r#""salutation : {}", profile.greeting_examples"#,
            r#""formule de clôture : {}", profile.closing_examples"#,
            r#""formalité : {}", profile.formality"#,
        ] {
            assert!(!findings_in_call(body).is_empty(), "non détecté : {body}");
        }
    }

    /// LOT-V2-08 (REQ-029 étendu, AC-V2-039) : corps complet de mail lu à la
    /// demande (REQ-050).
    #[test]
    fn detecte_corps_complet_de_mail_lu_a_la_demande_v2() {
        let body = r#""corps complet : {}", mail_body"#;
        assert!(!findings_in_call(body).is_empty());
    }

    #[test]
    fn strip_comments_retire_lexemple_de_motif_interdit_de_la_doc() {
        let src =
            "//! Ne jamais interpoler du contenu dans le message (`warn!(\"… {}\", subject)`).\n\
                    tracing::info!(\"ok\");\n";
        let cleaned = strip_comments(src);
        assert!(!cleaned.contains("subject"));
        assert!(cleaned.contains("tracing::info!"));
    }
}
