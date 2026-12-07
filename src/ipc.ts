/**
 * Wrappers IPC typés (LOT-01 — fichier figé).
 *
 * Seul point d'entrée de la webview vers l'orchestrateur Rust (REQ-027 : jamais
 * de HTTP). Tous les types viennent de `./bindings` (générés par ts-rs) — aucun
 * type de DTO n'est redéclaré ici.
 *
 * En cas d'échec, chaque promesse est rejetée avec un `AppErrorPayload`
 * (`{ kind, message }`, message en français, sans contenu de mail).
 */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AccountInfo,
  AppErrorKind,
  AppErrorPayload,
  ClassifiedEmail,
  Controls,
  DraftPreview,
  DraftRecordInfo,
  EmailCategory,
  InstallState,
  JournalEntry,
  PreflightReport,
  SimulationProgress,
  SimulationResult,
  SortingRule,
  StyleAnalysisProgress,
  StyleAnalysisState,
  SyncOutcome,
  WriteGate,
} from "./bindings";

export type * from "./bindings";

/** Nom de l'événement de progression d'installation (payload `InstallState`). */
export const INSTALL_PROGRESS_EVENT = "install://progress";

// `satisfies Record<AppErrorKind, true>` : tsc échoue si un `kind` est ajouté côté Rust
// sans être reporté ici (garde-fou d'exhaustivité, pas de type redéclaré).
const APP_ERROR_KINDS = {
  preflight: true,
  engine: true,
  download: true,
  config: true,
  oauth: true,
  gmail: true,
  inference: true,
  store: true,
  keychain: true,
  not_implemented: true,
} as const satisfies Record<AppErrorKind, true>;

/** Vrai si `e` est une erreur applicative typée renvoyée par l'orchestrateur. */
export function isAppError(e: unknown): e is AppErrorPayload {
  if (typeof e !== "object" || e === null) return false;
  const { kind, message } = e as Record<string, unknown>;
  return (
    typeof message === "string" && typeof kind === "string" && Object.hasOwn(APP_ERROR_KINDS, kind)
  );
}

/** Message affichable pour n'importe quelle erreur IPC. */
export function errorMessage(e: unknown): string {
  if (isAppError(e)) return e.message;
  return "Une erreur inattendue est survenue. Réessayez ou exportez les logs.";
}

// --- Installation -----------------------------------------------------------

export const runPreflight = () => invoke<PreflightReport>("run_preflight");

export const startInstall = () => invoke<InstallState>("start_install");

export const getInstallState = () => invoke<InstallState>("get_install_state");

/** Renvoie le chemin absolu du fichier de logs expurgé. */
export const exportLogs = () => invoke<string>("export_logs");

/** S'abonne à `install://progress`. Appeler la fonction renvoyée pour se désabonner. */
export function onInstallProgress(cb: (state: InstallState) => void): Promise<UnlistenFn> {
  return listen<InstallState>(INSTALL_PROGRESS_EVENT, (event) => cb(event.payload));
}

// --- Compte Gmail -----------------------------------------------------------

export const connectGmail = () => invoke<AccountInfo>("connect_gmail");

export const disconnectGmail = () => invoke<null>("disconnect_gmail");

export const getAccount = () => invoke<AccountInfo>("get_account");

// --- Mini-simulation --------------------------------------------------------

export const runMiniSimulation = () => invoke<SimulationResult>("run_mini_simulation");

export const getClassifications = () => invoke<ClassifiedEmail[]>("get_classifications");

// --- Télémétrie -------------------------------------------------------------

export const getTelemetrySetting = () => invoke<boolean>("get_telemetry_setting");

export const setTelemetrySetting = (enabled: boolean) =>
  invoke<null>("set_telemetry_setting", { enabled });

/** Ping d'installation anonyme, opt-in (LOT-V2-14, REQ-040) : au plus une
 * fois par installation, décidé côté Rust (voir `install_ping.rs`) — jamais
 * en échec visible pour l'appelant. */
export const reportInstallPing = () => invoke<null>("report_install_ping");

/** Ouvre la politique de confidentialité publiée (LOT-V2-16, REQ-045). Sans
 * paramètre : l'adresse est une constante côté Rust (`privacy_link.rs`). */
export const openPrivacyPolicy = () => invoke<null>("open_privacy_policy");

// --- Synchronisation incrémentale (M1, LOT-22.1) -----------------------------

export const runSync = () => invoke<SyncOutcome>("run_sync");

// --- Verrou d'écriture (M1, LOT-23.1) ----------------------------------------

export const getWriteGate = () => invoke<WriteGate>("get_write_gate");

export const confirmSimulation = () => invoke<WriteGate>("confirm_simulation");

export const unlockWriting = () => invoke<WriteGate>("unlock_writing");

// --- Corrections → few-shot + taux (M1, LOT-23.2) ----------------------------

export const correctClassification = (gmail_id: string, new_category: EmailCategory) =>
  invoke<null>("correct_classification", { gmail_id, new_category });

/** « Toujours pour cet expéditeur » (REQ-019 amendé). Squelette sûr jusqu'à LOT-V2-21. */
export const correctSenderClassification = (gmail_id: string, new_category: EmailCategory) =>
  invoke<null>("correct_sender_classification", { gmail_id, new_category });

/** « Annuler » un déplacement (REQ-019 amendé). Squelette sûr jusqu'à LOT-V2-21. */
export const undoCorrection = (gmail_id: string) => invoke<null>("undo_correction", { gmail_id });

// --- Journal des actions internes (M1, LOT-23.3) -----------------------------

export const getJournal = () => invoke<JournalEntry[]>("get_journal");

// --- Contrôles de tri : pause + exclusions (M1, LOT-23.4) --------------------

export const getControls = () => invoke<Controls>("get_controls");

export const setPause = (paused: boolean) => invoke<null>("set_pause", { paused });

export const addExclusion = (kind: string, value: string) =>
  invoke<null>("add_exclusion", { kind, value });

export const removeExclusion = (id: number) => invoke<null>("remove_exclusion", { id });

// --- Règles de tri en langage naturel (M1, LOT-23.5) -------------------------

export const getRules = () => invoke<SortingRule[]>("get_rules");

export const setRule = (category: EmailCategory, rule_text: string) =>
  invoke<SortingRule>("set_rule", { category, rule_text });

export const deleteRule = (category: EmailCategory) => invoke<null>("delete_rule", { category });

// --- RGPD : export / purge / rétention (M1, LOT-23.6) ------------------------

/** Renvoie le chemin absolu de l'export produit. */
export const exportData = () => invoke<string>("export_data");

export const purgeAllData = () => invoke<null>("purge_all_data");

export const getRetentionDays = () => invoke<number>("get_retention_days");

export const setRetentionDays = (days: number) => invoke<null>("set_retention_days", { days });

// --- Désinstallation (M1, LOT-23.7) ------------------------------------------

export const uninstall = () => invoke<null>("uninstall");

// --- Lecture du mail complet à la demande (charnière LOT-V2-20 ; REQ-050) ---
//
// Squelette sûr jusqu'à LOT-V2-05 : toujours indisponible, aucun appel réseau.
// Une fois rempli, le corps renvoyé reste tenu en mémoire côté webview
// uniquement (jamais persisté, SPEC-V2 §7.3).

export const getFullMessageBody = (gmail_id: string) =>
  invoke<string>("get_full_message_body", { gmail_id });

// --- Progression de la mini-simulation (M1, LOT-22.0) ------------------------

/** Nom de l'événement de progression de simulation (payload `SimulationProgress`). */
export const SIMULATION_PROGRESS_EVENT = "simulation://progress";

/** S'abonne à `simulation://progress`. Appeler la fonction renvoyée pour se désabonner. */
export function onSimulationProgress(
  cb: (progress: SimulationProgress) => void,
): Promise<UnlistenFn> {
  return listen<SimulationProgress>(SIMULATION_PROGRESS_EVENT, (event) => cb(event.payload));
}

// --- Analyse de style + brouillons (charnière LOT-V2-00/20) -----------------
//
// `startStyleAnalysis`/`getStyleAnalysisState` délèguent à `style_profile`
// (implémentation réelle, LOT-V2-06) ; `previewDraft`/`createGmailDraft`
// (brouillon en deux temps, REQ-037 amendé) délèguent à `draft` (implémentation
// réelle, LOT-V2-07 — `createGmailDraft` reste le seul chemin vers
// `drafts.create`) ; `listDrafts` interroge la base locale.

export const startStyleAnalysis = () => invoke<StyleAnalysisState>("start_style_analysis");

export const getStyleAnalysisState = () => invoke<StyleAnalysisState>("get_style_analysis_state");

/** Temps 1 — aperçu éditable (aussi utilisé pour « Régénérer »). Aucune écriture Gmail. */
export const previewDraft = (email_meta_id: number) =>
  invoke<DraftPreview>("preview_draft", { email_meta_id });

/** Temps 2 — crée le brouillon Gmail à partir du texte relu/édité. Seule écriture Gmail. */
export const createGmailDraft = (email_meta_id: number, body: string) =>
  invoke<DraftRecordInfo>("create_gmail_draft", { email_meta_id, body });

export const listDrafts = () => invoke<DraftRecordInfo[]>("list_drafts");

/** Nom de l'événement de progression de l'analyse de style (payload `StyleAnalysisProgress`). */
export const STYLE_PROGRESS_EVENT = "style://progress";

/** S'abonne à `style://progress`. Appeler la fonction renvoyée pour se désabonner. */
export function onStyleProgress(
  cb: (progress: StyleAnalysisProgress) => void,
): Promise<UnlistenFn> {
  return listen<StyleAnalysisProgress>(STYLE_PROGRESS_EVENT, (event) => cb(event.payload));
}
