//! Surface IPC complète de LocaMail (LOT-01 — fichier figé).
//!
//! REQ-027 : la webview pilote l'orchestrateur EXCLUSIVEMENT via l'IPC Tauri
//! (`invoke` / événements). Aucun serveur HTTP de pilotage n'existe.
//!
//! Chaque commande est une délégation d'une ligne vers un module domaine
//! (`crate::preflight`, `crate::oauth`, …). Les lots features remplacent
//! uniquement le corps de LEUR module domaine, sans modifier ce fichier,
//! `lib.rs`, `types.rs`, `error.rs`, `src/bindings.ts` ni `src/ipc.ts`.
//! Les signatures des fonctions domaine sont donc elles aussi contractuelles.

pub mod types;

#[cfg(test)]
mod bindings;

use tauri::{AppHandle, Emitter};

use crate::error::AppResult;
use crate::{
    controls, corrections, draft, gdpr, install_ping, install_pipeline, journal, logging,
    mail_body, oauth, preflight, privacy_link, rules, simulation, style_profile, sync, uninstall,
    write_gate,
};
use types::{
    AccountInfo, ClassifiedEmail, Controls, DraftPreview, DraftRecordInfo, EmailCategory,
    InstallState, JournalEntry, PreflightReport, SimulationProgress, SimulationResult, SortingRule,
    StyleAnalysisState, SyncOutcome, WriteGate,
};

/// Événement émis à chaque transition d'étape / de pourcentage de l'installation.
/// Payload : [`InstallState`].
pub const INSTALL_PROGRESS_EVENT: &str = "install://progress";

/// Événement émis à chaque mail traité pendant une mini-simulation (F19).
/// Payload : [`SimulationProgress`].
pub const SIMULATION_PROGRESS_EVENT: &str = "simulation://progress";

/// Événement émis à chaque mail analysé pendant l'analyse de style (LOT-V2-00,
/// REQ-033/036 — sur le modèle de [`SIMULATION_PROGRESS_EVENT`]). Payload :
/// [`types::StyleAnalysisProgress`].
pub const STYLE_PROGRESS_EVENT: &str = "style://progress";

/// Noms des commandes enregistrées dans `lib.rs` (`generate_handler!`).
/// Sert au test anti-dérive qui vérifie que `src/ipc.ts` les expose toutes.
pub const COMMANDS: [&str; 39] = [
    "run_preflight",
    "start_install",
    "get_install_state",
    "export_logs",
    "connect_gmail",
    "disconnect_gmail",
    "get_account",
    "run_mini_simulation",
    "get_classifications",
    "get_telemetry_setting",
    "set_telemetry_setting",
    // --- M1 (LOT-22.0 : ré-extension puis re-gel de la surface IPC) ---
    "run_sync",
    "get_write_gate",
    "confirm_simulation",
    "unlock_writing",
    "correct_classification",
    "correct_sender_classification",
    "undo_correction",
    "get_journal",
    "get_controls",
    "set_pause",
    "add_exclusion",
    "remove_exclusion",
    "get_rules",
    "set_rule",
    "delete_rule",
    "export_data",
    "purge_all_data",
    "get_retention_days",
    "set_retention_days",
    "uninstall",
    // --- LOT-V2-20 (charnière UX : lecture complète, REQ-050) ---
    "get_full_message_body",
    // --- LOT-V2-00 (charnière V2 : analyse de style + brouillons) ---
    "start_style_analysis",
    "get_style_analysis_state",
    // --- LOT-V2-20 (charnière UX : brouillon en deux temps, REQ-037 amendé) ---
    "preview_draft",
    "create_gmail_draft",
    "list_drafts",
    // --- LOT-V2-14 (ping d'installation anonyme opt-in, REQ-040) ---
    "report_install_ping",
    // --- LOT-V2-16 (lien vers la politique de confidentialité, REQ-045) ---
    "open_privacy_policy",
];

fn emit_install_progress(app: &AppHandle, state: &InstallState) {
    // Un échec d'émission (fenêtre fermée) ne doit pas interrompre l'installation.
    let _ = app.emit(INSTALL_PROGRESS_EVENT, state);
}

fn emit_simulation_progress(app: &AppHandle, progress: &SimulationProgress) {
    // Un échec d'émission (fenêtre fermée) ne doit pas interrompre la simulation.
    let _ = app.emit(SIMULATION_PROGRESS_EVENT, progress);
}

// --- Installation (LOT-03, LOT-09, LOT-06) ---------------------------------

/// Vérifie arch/macOS/RAM/disque/FileVault avant tout téléchargement.
#[tauri::command(rename_all = "snake_case")]
pub async fn run_preflight() -> AppResult<PreflightReport> {
    preflight::run_preflight().await
}

/// Déroule les 6 étapes idempotentes ; émet `install://progress`. Renvoie l'état final.
#[tauri::command(rename_all = "snake_case")]
pub async fn start_install(app: AppHandle) -> AppResult<InstallState> {
    install_pipeline::start_install(move |s| emit_install_progress(&app, &s)).await
}

/// État courant de l'installation (reprise d'affichage après relance de l'app).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_install_state() -> AppResult<InstallState> {
    install_pipeline::get_install_state().await
}

/// Exporte un fichier de logs déjà expurgé ; renvoie son chemin absolu.
#[tauri::command(rename_all = "snake_case")]
pub async fn export_logs() -> AppResult<String> {
    logging::export_logs().await
}

// --- Compte Gmail (LOT-12, client unique REQ-034 depuis LOT-V2-00) ---------

/// Lance OAuth Desktop PKCE (navigateur système + loopback). Tout compte
/// Google valide est accepté (REQ-009 retiré, plus de garde de domaine).
#[tauri::command(rename_all = "snake_case")]
pub async fn connect_gmail() -> AppResult<AccountInfo> {
    oauth::connect_gmail().await
}

/// Révoque/purge les tokens du Trousseau.
#[tauri::command(rename_all = "snake_case")]
pub async fn disconnect_gmail() -> AppResult<()> {
    oauth::disconnect_gmail().await
}

/// Compte courant (statut `disconnected` si aucun).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_account() -> AppResult<AccountInfo> {
    oauth::get_account().await
}

// --- Mini-simulation (LOT-17) -----------------------------------------------

/// Lit 20–50 mails (`gmail.readonly`), normalise, classe, persiste. Aucune écriture Gmail.
/// Émet [`SIMULATION_PROGRESS_EVENT`] à chaque mail traité (F19). Première
/// récupération réussie ⇒ déclenche l'analyse de style en tâche de fond
/// (REQ-033 ; `style_profile::maybe_enqueue_initial`, LOT-V2-06, ne relance
/// jamais une analyse déjà réclamée — voir
/// `tests/v2_m1_req033_style_enqueue_wiring.rs`, LOT-V2-10).
#[tauri::command(rename_all = "snake_case")]
pub async fn run_mini_simulation(app: AppHandle) -> AppResult<SimulationResult> {
    let app_for_progress = app.clone();
    let result =
        simulation::run_mini_simulation(move |p| emit_simulation_progress(&app_for_progress, &p))
            .await?;
    style_profile::maybe_enqueue_initial(app);
    Ok(result)
}

/// Classifications persistées de la dernière simulation.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_classifications() -> AppResult<Vec<ClassifiedEmail>> {
    simulation::get_classifications().await
}

// --- Télémétrie (LOT-06) ----------------------------------------------------

/// Réglage de télémétrie (désactivé par défaut — REQ-029).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_telemetry_setting() -> AppResult<bool> {
    logging::get_telemetry_setting().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_telemetry_setting(enabled: bool) -> AppResult<()> {
    logging::set_telemetry_setting(enabled).await
}

// ============================================================================
// M1 (LOT-22.0 : ré-extension puis re-gel de la surface IPC). Chaque commande
// délègue en une ligne vers son module domaine (squelette créé par ce lot,
// rempli par le lot propriétaire indiqué) — même contrat que les commandes M0
// ci-dessus. Lecture seule stricte maintenue : aucune de ces commandes n'ouvre
// de route d'écriture Gmail en M1 (voir la doc de module de chaque domaine).
// ============================================================================

// --- Synchronisation incrémentale (LOT-22.1 — REQ-012 / REQ-010) -----------

/// Lance une passe de synchronisation incrémentale (`history.list`). Émet
/// [`SIMULATION_PROGRESS_EVENT`] à chaque candidat traité (hotfix LOT-V2-03e,
/// constat utilisateur : le bouton « Actualiser » doit rester visible pendant
/// une passe incrémentale, pas seulement pendant une mini-simulation).
///
/// **Exception documentée à la règle « ce fichier ne change pas »** (voir
/// l'en-tête de module) : seule la signature de CETTE commande gagne un
/// paramètre `AppHandle`, déjà un motif existant dans ce même fichier
/// (`start_install`, `run_mini_simulation` ci-dessus). Aucun nouveau type ni
/// nouvel événement IPC — réutilise [`SimulationProgress`]/
/// [`SIMULATION_PROGRESS_EVENT`] tels quels. Côté webview, `invoke("run_sync")`
/// reste appelé sans argument (`AppHandle` est injecté par Tauri, jamais par
/// l'appelant JS) : `src/ipc.ts` et `src/bindings.ts` restent inchangés, donc
/// le contrat observable par la webview n'a pas changé. Détail complet :
/// `outputs/lots-v2/LOT-V2-03e/HANDOFF.md`.
#[tauri::command(rename_all = "snake_case")]
pub async fn run_sync(app: AppHandle) -> AppResult<SyncOutcome> {
    let app_for_progress = app.clone();
    sync::run_sync_with_progress(move |p| emit_simulation_progress(&app_for_progress, &p)).await
}

// --- Verrou d'écriture / simulation obligatoire (LOT-23.1 — REQ-018) -------

/// État courant du verrou d'écriture.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_write_gate() -> AppResult<WriteGate> {
    write_gate::get_write_gate().await
}

/// Comptabilise une simulation 50 mails validée par l'utilisateur.
#[tauri::command(rename_all = "snake_case")]
pub async fn confirm_simulation() -> AppResult<WriteGate> {
    write_gate::confirm_simulation().await
}

/// Enregistre l'intention explicite de l'utilisateur de lever le verrou.
/// N'autorise aucune écriture Gmail en M1 (REQ-011, M2).
#[tauri::command(rename_all = "snake_case")]
pub async fn unlock_writing() -> AppResult<WriteGate> {
    write_gate::unlock_writing().await
}

// --- Corrections → few-shot + taux (LOT-23.2 — REQ-019 volet M1, REQ-026) --

/// Corrige la catégorie d'un mail déjà classé (alimente les exemples few-shot).
#[tauri::command(rename_all = "snake_case")]
pub async fn correct_classification(
    gmail_id: String,
    new_category: EmailCategory,
) -> AppResult<()> {
    corrections::correct_classification(gmail_id, new_category).await
}

// --- Correction par expéditeur + annulation (LOT-V2-20 → LOT-V2-21 — REQ-019 amendé) -

/// « Toujours pour cet expéditeur » : enregistre une correction d'expéditeur
/// qui alimente le few-shot pour les futurs mails du même expéditeur.
/// Squelette sûr (LOT-V2-20) : toujours indisponible jusqu'à LOT-V2-21.
#[tauri::command(rename_all = "snake_case")]
pub async fn correct_sender_classification(
    gmail_id: String,
    new_category: EmailCategory,
) -> AppResult<()> {
    corrections::correct_sender(gmail_id, new_category).await
}

/// « Annuler » : restaure la catégorie précédente d'un mail déplacé et retire
/// l'exemple few-shot ajouté par ce déplacement. Squelette sûr (LOT-V2-20) :
/// toujours indisponible jusqu'à LOT-V2-21.
#[tauri::command(rename_all = "snake_case")]
pub async fn undo_correction(gmail_id: String) -> AppResult<()> {
    corrections::undo(gmail_id).await
}

// --- Journal des actions internes (LOT-23.3 — REQ-022 volet M1) ------------

/// Journal des actions internes de tri (jamais une écriture Gmail en M1).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_journal() -> AppResult<Vec<JournalEntry>> {
    journal::list().await
}

// --- Pause globale + liste d'exclusion (LOT-23.4 — REQ-023) ----------------

/// État des contrôles de tri (pause globale + liste d'exclusion).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_controls() -> AppResult<Controls> {
    controls::get_controls().await
}

/// Met en pause / reprend le tri automatique.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_pause(paused: bool) -> AppResult<()> {
    controls::set_pause(paused).await
}

/// Ajoute un expéditeur, libellé ou dossier à la liste d'exclusion.
#[tauri::command(rename_all = "snake_case")]
pub async fn add_exclusion(kind: String, value: String) -> AppResult<()> {
    controls::add_exclusion(kind, value).await
}

/// Retire une entrée de la liste d'exclusion.
#[tauri::command(rename_all = "snake_case")]
pub async fn remove_exclusion(id: u32) -> AppResult<()> {
    controls::remove_exclusion(id).await
}

// --- Règles de tri en langage naturel (LOT-23.5 — REQ-024) ------------------

/// Règles de tri en langage naturel, une par catégorie au plus.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_rules() -> AppResult<Vec<SortingRule>> {
    rules::get_rules().await
}

/// Crée ou remplace la règle d'une catégorie.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_rule(category: EmailCategory, rule_text: String) -> AppResult<SortingRule> {
    rules::set_rule(category, rule_text).await
}

/// Supprime la règle d'une catégorie.
#[tauri::command(rename_all = "snake_case")]
pub async fn delete_rule(category: EmailCategory) -> AppResult<()> {
    rules::delete_rule(category).await
}

// --- RGPD : export / purge / rétention (LOT-23.6 — REQ-031) -----------------

/// Exporte les données locales de l'utilisateur ; renvoie le chemin absolu.
#[tauri::command(rename_all = "snake_case")]
pub async fn export_data() -> AppResult<String> {
    gdpr::export_data().await
}

/// Purge l'intégralité des données locales (droit à l'effacement).
#[tauri::command(rename_all = "snake_case")]
pub async fn purge_all_data() -> AppResult<()> {
    gdpr::purge_all_data().await
}

/// Nombre de jours de rétention avant purge automatique.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_retention_days() -> AppResult<u32> {
    gdpr::get_retention_days().await
}

/// Paramètre la rétention avant purge automatique.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_retention_days(days: u32) -> AppResult<()> {
    gdpr::set_retention_days(days).await
}

// --- Désinstallation propre (LOT-23.7 — REQ-006, F13) -----------------------

/// Désinstalle proprement l'application (moteur, modèle, données locales).
#[tauri::command(rename_all = "snake_case")]
pub async fn uninstall() -> AppResult<()> {
    uninstall::run().await
}

// --- Lecture du mail complet à la demande (LOT-V2-20 → LOT-V2-05 — REQ-050) -

/// Récupère le corps complet du mail `gmail_id` depuis Gmail, rendu en texte
/// brut. Squelette sûr (LOT-V2-20) : corps tenu en mémoire uniquement, jamais
/// persisté (SPEC-V2 §7.3) ; toujours indisponible jusqu'à LOT-V2-05.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_full_message_body(gmail_id: String) -> AppResult<String> {
    mail_body::get_full_message_body(gmail_id).await
}

// --- Analyse de style + brouillons (REQ-033/036/037) ------------------------

/// Lance (ou relance) l'analyse de style en tâche de fond (implémentation
/// réelle, LOT-V2-06) — non bloquant, jamais attendu par l'appelant.
#[tauri::command(rename_all = "snake_case")]
pub async fn start_style_analysis() -> AppResult<StyleAnalysisState> {
    style_profile::start().await
}

/// État courant de l'analyse de style.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_style_analysis_state() -> AppResult<StyleAnalysisState> {
    style_profile::current_state().await
}

/// Temps 1 — aperçu éditable du brouillon pour le mail `email_meta_id`
/// (REQ-037 amendé, implémentation réelle LOT-V2-07). Sert aussi à
/// « Régénérer » (rappel de la même commande). **Aucune écriture Gmail** —
/// `create_gmail_draft` est le seul chemin vers `drafts.create`.
#[tauri::command(rename_all = "snake_case")]
pub async fn preview_draft(email_meta_id: u32) -> AppResult<DraftPreview> {
    draft::preview(email_meta_id).await
}

/// Temps 2 — crée le brouillon Gmail à partir du texte `body` (relu/édité par
/// l'utilisateur) via `drafts.create`, seule écriture autorisée
/// (implémentation réelle LOT-V2-07).
#[tauri::command(rename_all = "snake_case")]
pub async fn create_gmail_draft(email_meta_id: u32, body: String) -> AppResult<DraftRecordInfo> {
    draft::create_gmail_draft(email_meta_id, body).await
}

/// Brouillons déjà enregistrés localement (`draft_record`).
#[tauri::command(rename_all = "snake_case")]
pub async fn list_drafts() -> AppResult<Vec<DraftRecordInfo>> {
    draft::list().await
}

// --- Ping d'installation anonyme, opt-in (LOT-V2-14 — REQ-040) ------------

/// Au plus un ping par installation, seulement si l'opt-in télémétrie (V1)
/// est actif ET l'installation locale terminée ; jamais en échec visible
/// (voir `crate::install_ping` pour le détail des gardes).
#[tauri::command(rename_all = "snake_case")]
pub async fn report_install_ping() -> AppResult<()> {
    install_ping::report_install_ping().await
}

// --- Politique de confidentialité (LOT-V2-16 — REQ-045) -------------------

/// Ouvre la politique publiée dans le navigateur par défaut. Sans paramètre :
/// l'adresse est une constante côté Rust (voir `crate::privacy_link`).
#[tauri::command(rename_all = "snake_case")]
pub async fn open_privacy_policy() -> AppResult<()> {
    privacy_link::open_privacy_policy()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ipc_ts() -> String {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/ipc.ts");
        std::fs::read_to_string(path).expect("src/ipc.ts introuvable")
    }

    #[test]
    fn ipc_ts_expose_toutes_les_commandes() {
        let ts = ipc_ts();
        let manquantes: Vec<_> = COMMANDS
            .iter()
            .filter(|c| !ts.contains(&format!("\"{c}\"")))
            .collect();
        assert!(
            manquantes.is_empty(),
            "src/ipc.ts n'expose pas : {manquantes:?}"
        );
    }

    /// Review LOT-00/01 (M2) : `COMMANDS` doit refléter exactement la liste
    /// passée à `generate_handler!` dans `lib.rs` (même ordre) ET le nombre de
    /// `#[tauri::command]` déclarés dans ce fichier. Une commande enregistrée
    /// mais absente de `COMMANDS` (donc potentiellement de `src/ipc.ts`) échoue ici.
    #[test]
    fn commands_correspond_a_generate_handler() {
        let lib = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs"))
            .expect("src/lib.rs introuvable");
        let debut = lib
            .find("generate_handler![")
            .expect("generate_handler! absent de lib.rs");
        let reste = &lib[debut + "generate_handler![".len()..];
        let fin = reste.find(']').expect("generate_handler! non fermé");
        let enregistrees: Vec<&str> = reste[..fin]
            .split(',')
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(|c| c.strip_prefix("ipc::").unwrap_or(c))
            .collect();
        assert_eq!(
            enregistrees,
            COMMANDS.to_vec(),
            "ipc::COMMANDS diverge de generate_handler! (lib.rs)"
        );

        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ipc/mod.rs"))
                .expect("src/ipc/mod.rs introuvable");
        let declarees = source
            .lines()
            .filter(|l| l.trim().starts_with("#[tauri::command"))
            .count();
        assert_eq!(
            declarees,
            COMMANDS.len(),
            "nombre de #[tauri::command] dans ipc/mod.rs != COMMANDS.len()"
        );
    }

    #[test]
    fn ipc_ts_ecoute_l_evenement_progress() {
        assert!(ipc_ts().contains(&format!("\"{INSTALL_PROGRESS_EVENT}\"")));
    }

    /// LOT-22.0 (F19) : `src/ipc.ts` doit aussi s'abonner à l'événement de
    /// progression de la mini-simulation.
    #[test]
    fn ipc_ts_ecoute_l_evenement_simulation_progress() {
        assert!(ipc_ts().contains(&format!("\"{SIMULATION_PROGRESS_EVENT}\"")));
    }

    /// LOT-V2-00 : `src/ipc.ts` doit aussi s'abonner à l'événement de
    /// progression de l'analyse de style.
    #[test]
    fn ipc_ts_ecoute_l_evenement_style_progress() {
        assert!(ipc_ts().contains(&format!("\"{STYLE_PROGRESS_EVENT}\"")));
    }
}
