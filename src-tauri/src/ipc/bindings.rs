//! Garde-fou anti-dérive Rust → TypeScript (LOT-01).
//!
//! Volontairement SANS `#[ts(export)]` : les tests auto-générés par ts-rs
//! réécrivent les fichiers à chaque `cargo test`, ce qui masquerait une dérive
//! non committée. Ici, `src/bindings.ts` est comparé octet par octet au rendu
//! de `TS::decl()` ; le test échoue s'il diffère, sauf avec `UPDATE_BINDINGS=1`
//! qui le régénère.
//!
//! Exhaustivité : `render()` est une liste manuelle. Le test
//! `render_couvre_tous_les_types_ts` compte les `#[derive(.., TS)]` de
//! `ipc/types.rs` + `error.rs` et exige autant d'appels `decl::<T>()`.
//! Limite : comptage textuel (derive sur une seule ligne, types hors de ces
//! deux fichiers non couverts) — suffisant pour le contrat figé du LOT-01.

use ts_rs::{Config, TS};

use super::types::*;
use crate::error::{AppErrorKind, AppErrorPayload};

const BINDINGS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts");

const HEADER: &str = "\
// FICHIER GÉNÉRÉ par ts-rs depuis src-tauri/src/ipc/types.rs et src-tauri/src/error.rs.
// NE PAS ÉDITER À LA MAIN. Régénérer : cd src-tauri && UPDATE_BINDINGS=1 cargo test bindings
";

fn decl<T: TS>(cfg: &Config, out: &mut String) {
    out.push('\n');
    if let Some(docs) = T::docs() {
        out.push_str(&docs);
    }
    out.push_str("export ");
    out.push_str(&T::decl(cfg));
    out.push('\n');
}

/// Rendu complet et déterministe de `src/bindings.ts`.
pub fn render() -> String {
    let cfg = Config::new();
    let mut out = String::from(HEADER);
    // Erreurs
    decl::<AppErrorKind>(&cfg, &mut out);
    decl::<AppErrorPayload>(&cfg, &mut out);
    // Préflight
    decl::<PreflightIssueCode>(&cfg, &mut out);
    decl::<PreflightIssue>(&cfg, &mut out);
    decl::<PreflightReport>(&cfg, &mut out);
    // Installation
    decl::<InstallStep>(&cfg, &mut out);
    decl::<InstallStepStatus>(&cfg, &mut out);
    decl::<InstallState>(&cfg, &mut out);
    // Compte
    decl::<ConnectionStatus>(&cfg, &mut out);
    decl::<AccountInfo>(&cfg, &mut out);
    // Classification
    decl::<EmailCategory>(&cfg, &mut out);
    decl::<Classification>(&cfg, &mut out);
    decl::<ClassifiedEmail>(&cfg, &mut out);
    decl::<SimulationResult>(&cfg, &mut out);
    // M1 (LOT-22.0)
    decl::<SimulationProgress>(&cfg, &mut out);
    decl::<SyncOutcome>(&cfg, &mut out);
    decl::<WriteGate>(&cfg, &mut out);
    decl::<JournalEntry>(&cfg, &mut out);
    decl::<ExclusionItem>(&cfg, &mut out);
    decl::<Controls>(&cfg, &mut out);
    decl::<SortingRule>(&cfg, &mut out);
    decl::<RetentionSetting>(&cfg, &mut out);
    // LOT-V2-00 (charnière V2 : analyse de style + brouillons)
    decl::<StyleAnalysisState>(&cfg, &mut out);
    decl::<StyleAnalysisProgress>(&cfg, &mut out);
    decl::<DraftStatus>(&cfg, &mut out);
    decl::<DraftRecordInfo>(&cfg, &mut out);
    // LOT-V2-20 (charnière UX : brouillon en deux temps, REQ-037 amendé)
    decl::<DraftPreview>(&cfg, &mut out);
    out
}

#[test]
fn bindings_ts_est_a_jour() {
    let attendu = render();
    if std::env::var_os("UPDATE_BINDINGS").is_some_and(|v| v == "1") {
        std::fs::write(BINDINGS_PATH, &attendu).expect("écriture de src/bindings.ts");
        return;
    }
    let actuel = std::fs::read_to_string(BINDINGS_PATH).unwrap_or_default();
    assert!(
        actuel == attendu,
        "src/bindings.ts ne correspond plus aux types Rust (ipc/types.rs, error.rs).\n\
         Régénérer avec : cd src-tauri && UPDATE_BINDINGS=1 cargo test bindings\n\
         puis committer src/bindings.ts.\n\n--- attendu ---\n{attendu}"
    );
}

/// Review LOT-00/01 (L1) : tout type `#[derive(.., TS)]` du contrat doit être
/// rendu dans `bindings.ts` (sinon la dérive ne se verrait qu'au premier import TS).
#[test]
fn render_couvre_tous_les_types_ts() {
    let lire = |rel: &str| {
        std::fs::read_to_string(format!("{}/{rel}", env!("CARGO_MANIFEST_DIR")))
            .unwrap_or_else(|e| panic!("lecture de {rel} : {e}"))
    };
    let derives_ts = |src: &str| {
        src.lines()
            .filter_map(|l| l.trim().strip_prefix("#[derive("))
            .filter(|l| {
                l.trim_end_matches(")]")
                    .split(',')
                    .any(|t| t.trim() == "TS")
            })
            .count()
    };
    let attendus = derives_ts(&lire("src/ipc/types.rs")) + derives_ts(&lire("src/error.rs"));
    let rendus = lire("src/ipc/bindings.rs")
        .lines()
        .filter(|l| l.trim_start().starts_with("decl::<"))
        .count();
    assert_eq!(
        rendus, attendus,
        "render() appelle decl::<T>() {rendus} fois mais {attendus} types dérivent TS \
         (ipc/types.rs + error.rs) : ajouter les decl::<T>() manquants"
    );
}
