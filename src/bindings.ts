// FICHIER GÉNÉRÉ par ts-rs depuis src-tauri/src/ipc/types.rs et src-tauri/src/error.rs.
// NE PAS ÉDITER À LA MAIN. Régénérer : cd src-tauri && UPDATE_BINDINGS=1 cargo test bindings

/**
 * Famille d'erreur exposée au front (discriminant stable pour l'UI).
 */
export type AppErrorKind = "preflight" | "engine" | "download" | "config" | "oauth" | "gmail" | "inference" | "store" | "keychain" | "not_implemented";

/**
 * Forme sérialisée d'une `AppError`, telle que reçue par `invoke()` en cas d'échec.
 */
export type AppErrorPayload = { kind: AppErrorKind, 
/**
 * Message en français neutre, sans contenu de mail ni secret.
 */
message: string, };

/**
 * Pré-requis bloquant non satisfait.
 */
export type PreflightIssueCode = "arch" | "macos_version" | "ram" | "disk" | "file_vault";

/**
 * Détail d'un pré-requis bloquant (valeurs lisibles, affichables telles quelles).
 */
export type PreflightIssue = { code: PreflightIssueCode, 
/**
 * Valeur exigée, ex. « 16 Go ».
 */
required: string, 
/**
 * Valeur constatée, ex. « 8 Go ».
 */
actual: string, };

/**
 * Rapport de vérification système, produit avant tout téléchargement.
 */
export type PreflightReport = { arch_ok: boolean, macos_ok: boolean, ram_gb: number, ram_ok: boolean, free_disk_gb: number, disk_ok: boolean, filevault_ok: boolean, 
/**
 * Vide ⇔ l'installation peut démarrer.
 */
blocking: Array<PreflightIssue>, };

/**
 * Les six étapes idempotentes de l'installation, dans l'ordre d'exécution.
 */
export type InstallStep = "preflight" | "engine" | "model" | "alias" | "inference_test" | "gpu";

export type InstallStepStatus = "pending" | "running" | "done" | "failed";

/**
 * État courant de l'installation (étape en cours + avancement).
 */
export type InstallState = { step: InstallStep, status: InstallStepStatus, 
/**
 * Avancement de l'étape courante, 0–100.
 */
progress_pct: number, 
/**
 * Message utilisateur en français (sans contenu de mail).
 */
message: string, };

export type ConnectionStatus = "disconnected" | "connected" | "needs_reconnect";

/**
 * Compte connecté sur ce poste (un seul par Mac). Depuis la V2 (REQ-007/009
 * retirés), tout compte Gmail est accepté : plus de champ domaine.
 */
export type AccountInfo = { 
/**
 * `null` tant qu'aucun compte n'a été connecté.
 */
email: string | null, status: ConnectionStatus, };

/**
 * Énumération FERMÉE des catégories (REQ-014). Le modèle ne peut produire
 * que les six premières (schéma JSON passé à Ollama) ; les deux dernières
 * sont des replis décidés par l'orchestrateur, jamais par le modèle.
 */
export type EmailCategory = "urgent" | "a_repondre" | "facture" | "newsletter" | "info" | "autre" | "a_verifier" | "a_revoir";

/**
 * Résultat validé de la classification d'un mail.
 */
export type Classification = { category: EmailCategory, 
/**
 * Confiance du modèle, 0.0–1.0.
 */
confidence: number, 
/**
 * Résumé en texte brut, ≤ 200 caractères.
 */
summary: string, 
/**
 * Actions proposées (filtrées par la liste blanche de l'orchestrateur).
 */
actions: Array<string>, needs_reply: boolean, };

/**
 * Mail classé tel qu'affiché dans le tableau de bord (métadonnées seulement).
 */
export type ClassifiedEmail = { gmail_id: string, 
/**
 * Identifiant local du mail (`email_meta.id`), attendu par
 * `preview_draft`/`create_gmail_draft` (ajout additif, LOT-V2-09).
 */
email_meta_id: number, sender: string, subject: string, 
/**
 * Date de réception, RFC 3339.
 */
date: string, classification: Classification, };

/**
 * Résultat de la mini-simulation M0 (lecture seule).
 */
export type SimulationResult = { count: number, items: Array<ClassifiedEmail>, 
/**
 * Nombre d'écritures Gmail effectuées — toujours 0 en M0.
 */
gmail_writes: number, };

/**
 * Avancement d'une passe de simulation : `processed` croît de 0 à `total`
 * (`total` ≤ [`crate::simulation::MAX_MESSAGES`]).
 */
export type SimulationProgress = { processed: number, total: number, };

/**
 * Résultat d'une passe de synchronisation incrémentale.
 */
export type SyncOutcome = { new_count: number, history_id: string, 
/**
 * Vrai si l'historique Gmail avait expiré et qu'une resynchronisation
 * complète sur 30 jours a dû être déclenchée (REQ-012 crit. 2).
 */
resynced_30d: boolean, account_status: ConnectionStatus, };

/**
 * État du verrou d'écriture. `writing_unlocked` enregistre une **intention**
 * explicite de l'utilisateur ; en M1 cet état n'autorise aucune écriture
 * Gmail réelle (l'activation effective reste M2, REQ-011).
 */
export type WriteGate = { simulation_count: number, simulation_validated: boolean, writing_unlocked: boolean, };

/**
 * Entrée de journal : une action interne de tri (classification), jamais
 * une écriture Gmail en M1.
 */
export type JournalEntry = { id: number, action: string, target: string, reversible: boolean, undo_status: string, created_at: string, };

/**
 * Élément de la liste d'exclusion.
 */
export type ExclusionItem = { id: number, 
/**
 * `sender` | `label` | `folder`.
 */
kind: string, value: string, };

/**
 * État des contrôles de tri (pause globale + liste d'exclusion).
 */
export type Controls = { paused: boolean, exclusions: Array<ExclusionItem>, };

/**
 * Règle utilisateur en langage naturel pour une catégorie.
 */
export type SortingRule = { category: EmailCategory, rule_text: string, updated_at: string, };

/**
 * Nombre de jours de rétention avant purge automatique (paramétrable,
 * défaut [`crate::store::DEFAULT_RETENTION_DAYS`]).
 */
export type RetentionSetting = { days: number, };

/**
 * État de l'analyse de style (REQ-033/036). `Running` porte le même
 * avancement que l'événement `style://progress`, pour l'écran qui rouvre
 * l'app pendant une analyse en cours. `Failed` (LOT-V2-24c) : la dernière
 * analyse s'est arrêtée en erreur ; `message` est le message neutre de
 * l'erreur (jamais de contenu de mail), affiché avec un bouton « Réessayer ».
 */
export type StyleAnalysisState = { "status": "not_started" } | { "status": "running", done: number, total: number, } | { "status": "done" } | { "status": "failed", message: string, };

/**
 * Avancement de l'analyse de style : `done` croît de 0 à `total` (`total`
 * ≤ 300, SPEC-V2 REQ-033).
 */
export type StyleAnalysisProgress = { done: number, total: number, };

/**
 * Statut local d'un brouillon généré (le brouillon lui-même vit dans Gmail).
 */
export type DraftStatus = "created" | "edited_in_gmail";

/**
 * Enregistrement local d'un brouillon généré pour un mail (SPEC-V2 §7.3).
 */
export type DraftRecordInfo = { id: number, email_meta_id: number, status: DraftStatus, 
/**
 * `null` si aucun profil de style n'était disponible lors de la génération.
 */
style_profile_version: number | null, created_at: string, };

/**
 * Aperçu éditable d'un brouillon, renvoyé par `preview_draft` (LOT-V2-20,
 * REQ-037 amendé — brouillon en deux temps). Texte brut, **aucune écriture
 * Gmail** à ce stade : la création réelle du brouillon (`drafts.create`)
 * n'arrive qu'au temps 2, via `create_gmail_draft` (LOT-V2-07).
 */
export type DraftPreview = { 
/**
 * Texte brut de l'aperçu (éditable côté UI avant « Générer le brouillon Gmail »).
 */
text: string, 
/**
 * `null` si aucun profil de style n'était disponible lors de la génération.
 */
style_profile_version: number | null, };
