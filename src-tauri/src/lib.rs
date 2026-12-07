//! Orchestrateur Rust de LocaMail.
//!
//! LOT-01 — fichier FIGÉ (owner unique). Il déclare tous les modules domaine
//! du plan M0 et enregistre la surface IPC complète. Les lots features
//! remplissent leur propre module sans modifier ce fichier ni `ipc/`.
//!
//! Aucun serveur HTTP de pilotage (REQ-027, ADR-01/03) : la webview parle à
//! l'orchestrateur uniquement via `invoke` / événements Tauri.

pub mod error;
pub mod ipc;

// Modules domaine — propriétaire entre parenthèses.
pub mod classify; // LOT-16
pub mod controls; // LOT-23.4
pub mod corrections; // LOT-23.2
pub mod download; // LOT-08
pub mod draft; // LOT-V2-05
pub mod engine; // LOT-07
pub mod gdpr; // LOT-23.6
pub mod gmail_client; // LOT-17
pub mod install_ping; // LOT-V2-14
pub mod install_pipeline; // LOT-09
pub mod journal; // LOT-23.3
pub mod keychain; // LOT-04
pub mod logging; // LOT-06
pub mod mail_body; // LOT-V2-05
pub mod model_profile; // LOT-09
pub mod normalize; // LOT-15
pub mod oauth; // LOT-12 (+ oauth::client_config LOT-V2-02)
pub mod preflight; // LOT-03
pub mod privacy_link; // LOT-V2-16
pub mod rules; // LOT-23.5
pub mod simulation; // LOT-17
pub mod store; // LOT-04
pub mod style_profile; // LOT-V2-06
pub mod sync; // LOT-22.1
#[doc(hidden)]
pub mod testkit; // LOT-02
pub mod uninstall; // LOT-23.7
pub mod whitelist; // LOT-16
pub mod write_gate; // LOT-23.1

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // F3 (LOT-V2-00) : logs structurés dès le démarrage de l'orchestrateur.
    logging::init();
    tauri::Builder::default()
        .setup(|_app| {
            // LOT-23.6 : point d'accroche unique de la purge auto > 90 j
            // (stub ici) — seul ajout M1 à ce fichier hors déclarations de
            // modules et handler, pour que LOT-23.6 n'ait jamais à éditer
            // `lib.rs`.
            let _ = gdpr::run_startup_tasks();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ipc::run_preflight,
            ipc::start_install,
            ipc::get_install_state,
            ipc::export_logs,
            ipc::connect_gmail,
            ipc::disconnect_gmail,
            ipc::get_account,
            ipc::run_mini_simulation,
            ipc::get_classifications,
            ipc::get_telemetry_setting,
            ipc::set_telemetry_setting,
            ipc::run_sync,
            ipc::get_write_gate,
            ipc::confirm_simulation,
            ipc::unlock_writing,
            ipc::correct_classification,
            ipc::correct_sender_classification,
            ipc::undo_correction,
            ipc::get_journal,
            ipc::get_controls,
            ipc::set_pause,
            ipc::add_exclusion,
            ipc::remove_exclusion,
            ipc::get_rules,
            ipc::set_rule,
            ipc::delete_rule,
            ipc::export_data,
            ipc::purge_all_data,
            ipc::get_retention_days,
            ipc::set_retention_days,
            ipc::uninstall,
            ipc::get_full_message_body,
            ipc::start_style_analysis,
            ipc::get_style_analysis_state,
            ipc::preview_draft,
            ipc::create_gmail_draft,
            ipc::list_drafts,
            ipc::report_install_ping,
            ipc::open_privacy_policy,
        ])
        .build(tauri::generate_context!())
        .expect("erreur pendant l'exécution de l'application LocaMail")
        .run(|_app, event| {
            // Le moteur tourne dans son propre groupe de processus et l'état
            // statique n'est jamais libéré : sans arrêt explicite, Ollama
            // survivrait à la fermeture de l'app (orphelin, modèle en mémoire).
            if let tauri::RunEvent::Exit = event {
                tauri::async_runtime::block_on(engine::stop());
            }
        });
}
