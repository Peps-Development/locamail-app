//! DTO partagés Rust ↔ TypeScript (LOT-01 — fichier figé).
//!
//! Source de vérité unique : `src/bindings.ts` est GÉNÉRÉ depuis ces types
//! (`ts-rs`) par le test `ipc::bindings::bindings_ts_est_a_jour`. Ne jamais
//! éditer `bindings.ts` à la main ; après une modification ici, lancer
//! `UPDATE_BINDINGS=1 cargo test bindings` et committer les deux fichiers.
//!
//! Conventions : champs en `snake_case` (identiques côté TS), entiers ≤ 32 bits
//! (un `u64` deviendrait `bigint` côté TS), dates en chaînes RFC 3339.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ---------------------------------------------------------------------------
// Préflight (LOT-03)
// ---------------------------------------------------------------------------

/// Pré-requis bloquant non satisfait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PreflightIssueCode {
    /// Architecture autre que Apple Silicon (arm64).
    Arch,
    /// Version de macOS trop ancienne.
    MacosVersion,
    /// Mémoire vive insuffisante (< 16 Go).
    Ram,
    /// Espace disque libre insuffisant (< 15 Go).
    Disk,
    /// FileVault désactivé.
    FileVault,
}

/// Détail d'un pré-requis bloquant (valeurs lisibles, affichables telles quelles).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct PreflightIssue {
    pub code: PreflightIssueCode,
    /// Valeur exigée, ex. « 16 Go ».
    pub required: String,
    /// Valeur constatée, ex. « 8 Go ».
    pub actual: String,
}

/// Rapport de vérification système, produit avant tout téléchargement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct PreflightReport {
    pub arch_ok: bool,
    pub macos_ok: bool,
    pub ram_gb: u32,
    pub ram_ok: bool,
    pub free_disk_gb: f64,
    pub disk_ok: bool,
    pub filevault_ok: bool,
    /// Vide ⇔ l'installation peut démarrer.
    pub blocking: Vec<PreflightIssue>,
}

// ---------------------------------------------------------------------------
// Installation (LOT-09) — payload de l'événement `install://progress`
// ---------------------------------------------------------------------------

/// Les six étapes idempotentes de l'installation, dans l'ordre d'exécution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InstallStep {
    Preflight,
    Engine,
    Model,
    Alias,
    InferenceTest,
    Gpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InstallStepStatus {
    Pending,
    Running,
    Done,
    Failed,
}

/// État courant de l'installation (étape en cours + avancement).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct InstallState {
    pub step: InstallStep,
    pub status: InstallStepStatus,
    /// Avancement de l'étape courante, 0–100.
    pub progress_pct: u8,
    /// Message utilisateur en français (sans contenu de mail).
    pub message: String,
}

// ---------------------------------------------------------------------------
// Compte Gmail (LOT-12 / LOT-13, retrait de la garde de domaine en LOT-V2-00)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    Disconnected,
    Connected,
    /// Refresh token révoqué/expiré : reconnexion nécessaire.
    NeedsReconnect,
}

/// Compte connecté sur ce poste (un seul par Mac). Depuis la V2 (REQ-007/009
/// retirés), tout compte Gmail est accepté : plus de champ domaine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct AccountInfo {
    /// `null` tant qu'aucun compte n'a été connecté.
    pub email: Option<String>,
    pub status: ConnectionStatus,
}

// ---------------------------------------------------------------------------
// Analyse de style d'écriture (LOT-V2-00 — squelette, corps au LOT-V2-06)
// Payload de l'événement `style://progress`.
// ---------------------------------------------------------------------------

/// État de l'analyse de style (REQ-033/036). `Running` porte le même
/// avancement que l'événement `style://progress`, pour l'écran qui rouvre
/// l'app pendant une analyse en cours. `Failed` (LOT-V2-24c) : la dernière
/// analyse s'est arrêtée en erreur ; `message` est le message neutre de
/// l'erreur (jamais de contenu de mail), affiché avec un bouton « Réessayer ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "status")]
pub enum StyleAnalysisState {
    NotStarted,
    Running { done: u32, total: u32 },
    Done,
    Failed { message: String },
}

/// Avancement de l'analyse de style : `done` croît de 0 à `total` (`total`
/// ≤ 300, SPEC-V2 REQ-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StyleAnalysisProgress {
    pub done: u32,
    pub total: u32,
}

// ---------------------------------------------------------------------------
// Brouillons générés (LOT-V2-00 — squelette, corps au LOT-V2-05/07)
// ---------------------------------------------------------------------------

/// Statut local d'un brouillon généré (le brouillon lui-même vit dans Gmail).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DraftStatus {
    Created,
    EditedInGmail,
}

/// Enregistrement local d'un brouillon généré pour un mail (SPEC-V2 §7.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct DraftRecordInfo {
    pub id: u32,
    pub email_meta_id: u32,
    pub status: DraftStatus,
    /// `null` si aucun profil de style n'était disponible lors de la génération.
    pub style_profile_version: Option<u32>,
    pub created_at: String,
}

/// Aperçu éditable d'un brouillon, renvoyé par `preview_draft` (LOT-V2-20,
/// REQ-037 amendé — brouillon en deux temps). Texte brut, **aucune écriture
/// Gmail** à ce stade : la création réelle du brouillon (`drafts.create`)
/// n'arrive qu'au temps 2, via `create_gmail_draft` (LOT-V2-07).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct DraftPreview {
    /// Texte brut de l'aperçu (éditable côté UI avant « Générer le brouillon Gmail »).
    pub text: String,
    /// `null` si aucun profil de style n'était disponible lors de la génération.
    pub style_profile_version: Option<u32>,
}

// ---------------------------------------------------------------------------
// Classification (LOT-16 / LOT-17)
// ---------------------------------------------------------------------------

/// Énumération FERMÉE des catégories (REQ-014). Le modèle ne peut produire
/// que les six premières (schéma JSON passé à Ollama) ; les deux dernières
/// sont des replis décidés par l'orchestrateur, jamais par le modèle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum EmailCategory {
    Urgent,
    ARepondre,
    Facture,
    Newsletter,
    Info,
    Autre,
    /// Repli « IA/À vérifier » : confiance sous le seuil (0,6 par défaut — REQ-016).
    AVerifier,
    /// Repli « IA/À revoir » : sortie JSON invalide après un retry (REQ-015).
    ARevoir,
}

impl EmailCategory {
    /// Catégories que le modèle a le droit de produire (valeurs du schéma JSON).
    pub const MODEL_CATEGORIES: [EmailCategory; 6] = [
        EmailCategory::Urgent,
        EmailCategory::ARepondre,
        EmailCategory::Facture,
        EmailCategory::Newsletter,
        EmailCategory::Info,
        EmailCategory::Autre,
    ];
}

/// Résultat validé de la classification d'un mail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Classification {
    pub category: EmailCategory,
    /// Confiance du modèle, 0.0–1.0.
    pub confidence: f32,
    /// Résumé en texte brut, ≤ 200 caractères.
    pub summary: String,
    /// Actions proposées (filtrées par la liste blanche de l'orchestrateur).
    pub actions: Vec<String>,
    pub needs_reply: bool,
}

/// Mail classé tel qu'affiché dans le tableau de bord (métadonnées seulement).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ClassifiedEmail {
    pub gmail_id: String,
    /// Identifiant local du mail (`email_meta.id`), attendu par
    /// `preview_draft`/`create_gmail_draft` (ajout additif, LOT-V2-09).
    pub email_meta_id: u32,
    pub sender: String,
    pub subject: String,
    /// Date de réception, RFC 3339.
    pub date: String,
    pub classification: Classification,
}

/// Résultat de la mini-simulation M0 (lecture seule).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SimulationResult {
    pub count: u32,
    pub items: Vec<ClassifiedEmail>,
    /// Nombre d'écritures Gmail effectuées — toujours 0 en M0.
    pub gmail_writes: u32,
}

// ---------------------------------------------------------------------------
// Progression de simulation (LOT-22.0 — F19, décision utilisateur 2026-10-01)
// Payload de l'événement `simulation://progress`.
// ---------------------------------------------------------------------------

/// Avancement d'une passe de simulation : `processed` croît de 0 à `total`
/// (`total` ≤ [`crate::simulation::MAX_MESSAGES`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SimulationProgress {
    pub processed: u32,
    pub total: u32,
}

// ---------------------------------------------------------------------------
// Synchronisation incrémentale (LOT-22.1 — REQ-012 / REQ-010)
// ---------------------------------------------------------------------------

/// Résultat d'une passe de synchronisation incrémentale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SyncOutcome {
    pub new_count: u32,
    pub history_id: String,
    /// Vrai si l'historique Gmail avait expiré et qu'une resynchronisation
    /// complète sur 30 jours a dû être déclenchée (REQ-012 crit. 2).
    pub resynced_30d: bool,
    pub account_status: ConnectionStatus,
}

// ---------------------------------------------------------------------------
// Verrou d'écriture / simulation obligatoire (LOT-23.1 — REQ-018)
// ---------------------------------------------------------------------------

/// État du verrou d'écriture. `writing_unlocked` enregistre une **intention**
/// explicite de l'utilisateur ; en M1 cet état n'autorise aucune écriture
/// Gmail réelle (l'activation effective reste M2, REQ-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WriteGate {
    pub simulation_count: u32,
    pub simulation_validated: bool,
    pub writing_unlocked: bool,
}

// ---------------------------------------------------------------------------
// Journal des actions internes de tri (LOT-23.3 — REQ-022 volet M1)
// ---------------------------------------------------------------------------

/// Entrée de journal : une action interne de tri (classification), jamais
/// une écriture Gmail en M1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct JournalEntry {
    pub id: u32,
    pub action: String,
    pub target: String,
    pub reversible: bool,
    pub undo_status: String,
    pub created_at: String,
}

// ---------------------------------------------------------------------------
// Pause globale + liste d'exclusion (LOT-23.4 — REQ-023)
// ---------------------------------------------------------------------------

/// Élément de la liste d'exclusion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ExclusionItem {
    pub id: u32,
    /// `sender` | `label` | `folder`.
    pub kind: String,
    pub value: String,
}

/// État des contrôles de tri (pause globale + liste d'exclusion).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Controls {
    pub paused: bool,
    pub exclusions: Vec<ExclusionItem>,
}

// ---------------------------------------------------------------------------
// Règles de tri en langage naturel (LOT-23.5 — REQ-024)
// ---------------------------------------------------------------------------

/// Règle utilisateur en langage naturel pour une catégorie.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SortingRule {
    pub category: EmailCategory,
    pub rule_text: String,
    pub updated_at: String,
}

// ---------------------------------------------------------------------------
// Rétention RGPD (LOT-23.6 — REQ-031)
// ---------------------------------------------------------------------------

/// Nombre de jours de rétention avant purge automatique (paramétrable,
/// défaut [`crate::store::DEFAULT_RETENTION_DAYS`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RetentionSetting {
    pub days: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_serialisees_comme_le_contrat_json() {
        let attendu = [
            (EmailCategory::Urgent, "urgent"),
            (EmailCategory::ARepondre, "a_repondre"),
            (EmailCategory::Facture, "facture"),
            (EmailCategory::Newsletter, "newsletter"),
            (EmailCategory::Info, "info"),
            (EmailCategory::Autre, "autre"),
            (EmailCategory::AVerifier, "a_verifier"),
            (EmailCategory::ARevoir, "a_revoir"),
        ];
        for (cat, s) in attendu {
            assert_eq!(serde_json::to_value(cat).unwrap(), s);
            let back: EmailCategory = serde_json::from_value(s.into()).unwrap();
            assert_eq!(back, cat);
        }
    }

    #[test]
    fn categorie_inconnue_rejetee() {
        assert!(serde_json::from_value::<EmailCategory>("promo".into()).is_err());
    }

    #[test]
    fn modele_ne_produit_pas_les_replis() {
        assert!(!EmailCategory::MODEL_CATEGORIES.contains(&EmailCategory::AVerifier));
        assert!(!EmailCategory::MODEL_CATEGORIES.contains(&EmailCategory::ARevoir));
    }
}
