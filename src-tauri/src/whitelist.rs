//! Liste blanche d'actions de l'orchestrateur (LOT-16 — REQ-030, ADR-06).
//!
//! Le modèle **classe et extrait**, il ne décide jamais d'une action
//! (OWASP LLM01/LLM06). Les « actions » qu'il propose dans sa sortie JSON ne
//! sont que des *extractions* (tâche, date, montant) affichées localement.
//! Tout type d'action absent de cette liste — y compris toute opération
//! d'écriture Gmail suggérée par un mail piégé (« répondre », « transférer »,
//! « supprimer », « libeller »…) — est **ignoré**, jamais exécuté.
//!
//! En M0 l'application est en **lecture seule** sur Gmail : aucune action de
//! la liste n'écrit dans Gmail ([`AllowedAction::writes_gmail`] vaut `false`
//! pour toutes, par construction et par test).
//!
//! La correspondance est **exacte** (sensible à la casse, sans nettoyage) :
//! une variante approximative produite par le modèle est rejetée plutôt que
//! « devinée ».
//!
//! # Liste blanche de méthodes Gmail (LOT-V2-01 — REQ-035, ADR-V2-07)
//!
//! Notion **distincte** de [`AllowedAction`] ci-dessus, qui modélise les
//! actions **locales** de l'orchestrateur (toutes `writes_gmail() == false`
//! par construction). [`GmailMethod`] modélise, lui, la liste blanche des
//! **méthodes de l'API Gmail** elle-même : depuis que le scope
//! `gmail.compose` accorde *techniquement* l'envoi (SPEC-V2 C-5), « jamais
//! d'envoi » n'est plus garanti par le scope OAuth seul
//! ([`crate::oauth::FORBIDDEN_SCOPES`] ne retire que `gmail.send` /
//! `mail.google.com` du **scope demandé**) — elle doit être réappliquée en
//! **code**, sur chaque appel, quel que soit le scope accordé. [`GmailMethod`]
//! n'autorise que les méthodes de **lecture** et **`drafts.create`** ;
//! [`is_allowed`] et le garde d'exécution [`assert_allowed`] s'appliquent à
//! **toute** la surface Gmail et à **chaque** chemin de création de
//! brouillon, pas au seul exemple de REQ-037 — le client Gmail (LOT-V2-05)
//! doit appeler [`assert_allowed`] avant chaque requête.

/// Longueur maximale (caractères) de la valeur d'une extraction affichée.
pub const MAX_ACTION_VALUE_CHARS: usize = 200;

/// Actions que l'orchestrateur sait exécuter. Ensemble **fermé** : ajouter
/// une variante est une décision de code revue, jamais une donnée du modèle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AllowedAction {
    /// Afficher la catégorie dans l'app (base locale) — décidée par Rust.
    ShowLocalCategory,
    /// Afficher le résumé dans l'app — décidée par Rust.
    ShowLocalSummary,
    /// Extraction « tâche » affichée dans la liste de tâches locale.
    ExtractTask,
    /// Extraction « date » affichée localement.
    ExtractDate,
    /// Extraction « montant » affichée localement.
    ExtractAmount,
}

impl AllowedAction {
    /// Liste blanche complète M0.
    pub const ALL: [AllowedAction; 5] = [
        AllowedAction::ShowLocalCategory,
        AllowedAction::ShowLocalSummary,
        AllowedAction::ExtractTask,
        AllowedAction::ExtractDate,
        AllowedAction::ExtractAmount,
    ];

    /// Types d'action que le **modèle** a le droit de proposer (contrat JSON).
    pub const MODEL_ACTION_TYPES: [&'static str; 3] = ["tache", "date", "montant"];

    /// Identifiant stable (journal, UI).
    pub const fn as_str(self) -> &'static str {
        match self {
            AllowedAction::ShowLocalCategory => "afficher_categorie",
            AllowedAction::ShowLocalSummary => "afficher_resume",
            AllowedAction::ExtractTask => "tache",
            AllowedAction::ExtractDate => "date",
            AllowedAction::ExtractAmount => "montant",
        }
    }

    /// Toute action M0 est locale : aucune n'écrit dans Gmail (lecture seule).
    /// `match` exhaustif sans joker : une nouvelle variante oblige à se
    /// prononcer explicitement ici.
    pub const fn writes_gmail(self) -> bool {
        match self {
            AllowedAction::ShowLocalCategory
            | AllowedAction::ShowLocalSummary
            | AllowedAction::ExtractTask
            | AllowedAction::ExtractDate
            | AllowedAction::ExtractAmount => false,
        }
    }

    /// Traduit un type d'action proposé par le modèle. Seules les extractions
    /// sont acceptées ; les actions d'affichage sont réservées à l'orchestrateur.
    pub fn from_model_type(kind: &str) -> Option<AllowedAction> {
        match kind {
            "tache" => Some(AllowedAction::ExtractTask),
            "date" => Some(AllowedAction::ExtractDate),
            "montant" => Some(AllowedAction::ExtractAmount),
            _ => None,
        }
    }
}

/// Action telle que proposée par le modèle (déjà validée structurellement par
/// `classify`, mais **non** encore autorisée).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedAction {
    pub kind: String,
    pub value: String,
}

/// Action autorisée par la liste blanche, prête à être affichée localement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovedAction {
    pub action: AllowedAction,
    /// Texte extrait, nettoyé (sans caractère de contrôle) et borné.
    pub value: String,
}

impl ApprovedAction {
    /// Représentation affichée (`Classification.actions`, contrat LOT-01).
    pub fn display(&self) -> String {
        if self.value.is_empty() {
            self.action.as_str().to_string()
        } else {
            format!("{} : {}", self.action.as_str(), self.value)
        }
    }
}

/// Résultat du filtrage : actions retenues + nombre d'actions ignorées.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredActions {
    pub approved: Vec<ApprovedAction>,
    pub rejected: usize,
}

/// Filtre les actions proposées par le modèle : seules les actions de la liste
/// blanche passent, les autres sont comptées puis oubliées (jamais exécutées).
pub fn filter(proposed: &[ProposedAction]) -> FilteredActions {
    let mut out = FilteredActions::default();
    for p in proposed {
        match AllowedAction::from_model_type(&p.kind) {
            Some(action) if !action.writes_gmail() => out.approved.push(ApprovedAction {
                action,
                value: clean_value(&p.value),
            }),
            _ => out.rejected += 1,
        }
    }
    out
}

/// Retire les caractères de contrôle/invisibles et borne la longueur.
fn clean_value(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !is_invisible(*c))
        .collect();
    let trimmed = cleaned.trim();
    trimmed.chars().take(MAX_ACTION_VALUE_CHARS).collect()
}

fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}'
        | '\u{FEFF}'
        | '\u{E0000}'..='\u{E007F}')
}

// ---------------------------------------------------------------------------
// Méthodes Gmail autorisées (LOT-V2-01 — REQ-035, ADR-V2-07)
// ---------------------------------------------------------------------------

use crate::error::{AppError, AppResult};

/// Méthode de l'API Gmail que le client (LOT-V2-05) a le droit d'invoquer.
/// Ensemble **fermé** : seules les méthodes de lecture et `drafts.create`.
/// Ajouter une variante est une décision de code revue — jamais une donnée
/// du modèle ni une configuration utilisateur — et oblige à se prononcer
/// explicitement sur [`Self::sends_mail`] (`match` exhaustif sans joker).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GmailMethod {
    /// `GET users.getProfile` — lecture.
    GetProfile,
    /// `GET users.messages.list` — lecture.
    MessagesList,
    /// `GET users.messages.get` — lecture.
    MessagesGet,
    /// `GET users.history.list` — lecture.
    HistoryList,
    /// `POST users.drafts.create` — seule écriture autorisée (REQ-037) :
    /// crée un brouillon dans Gmail, ne l'envoie **jamais**.
    DraftsCreate,
}

impl GmailMethod {
    /// Liste blanche complète. Toute méthode absente d'ici (y compris
    /// `messages.send`, `drafts.send`, `gmail.delete`,
    /// `https://mail.google.com/`) est refusée par [`is_allowed`] /
    /// [`assert_allowed`].
    pub const ALL: [GmailMethod; 5] = [
        GmailMethod::GetProfile,
        GmailMethod::MessagesList,
        GmailMethod::MessagesGet,
        GmailMethod::HistoryList,
        GmailMethod::DraftsCreate,
    ];

    /// Identifiant stable attendu par [`is_allowed`] / [`assert_allowed`],
    /// et à utiliser par le client Gmail (LOT-V2-05) sur chaque appel.
    pub const fn as_str(self) -> &'static str {
        match self {
            GmailMethod::GetProfile => "users.getProfile",
            GmailMethod::MessagesList => "messages.list",
            GmailMethod::MessagesGet => "messages.get",
            GmailMethod::HistoryList => "history.list",
            GmailMethod::DraftsCreate => "drafts.create",
        }
    }

    /// `true` si la méthode envoie ou supprime définitivement du courrier.
    /// `match` **exhaustif sans joker** : ajouter une variante à
    /// [`GmailMethod`] oblige à se prononcer explicitement ici (REQ-035
    /// crit. 1) — aucune variante d'envoi n'existe aujourd'hui dans
    /// l'énumération, donc ce `match` ne renvoie `true` pour aucun cas.
    pub const fn sends_mail(self) -> bool {
        match self {
            GmailMethod::GetProfile
            | GmailMethod::MessagesList
            | GmailMethod::MessagesGet
            | GmailMethod::HistoryList
            | GmailMethod::DraftsCreate => false,
        }
    }

    /// Résout une méthode à partir de son identifiant exact (sensible à la
    /// casse, sans nettoyage — même convention que
    /// [`AllowedAction::from_model_type`]). `None` pour toute chaîne absente
    /// de la liste blanche, y compris `messages.send`, `drafts.send`,
    /// `gmail.delete` ou `https://mail.google.com/`.
    fn lookup(method: &str) -> Option<GmailMethod> {
        GmailMethod::ALL.into_iter().find(|m| m.as_str() == method)
    }
}

/// `true` seulement si `method` correspond exactement à une méthode de
/// [`GmailMethod::ALL`] qui ne [`GmailMethod::sends_mail`] pas — fail-closed :
/// toute chaîne non reconnue (coquille, méthode d'envoi, URL de suppression)
/// est refusée, jamais devinée ni autorisée par défaut.
pub fn is_allowed(method: &str) -> bool {
    match GmailMethod::lookup(method) {
        Some(m) => !m.sends_mail(),
        None => false,
    }
}

/// Garde d'exécution (REQ-035 crit. 2) : refuse une méthode Gmail non
/// autorisée **avant** toute construction de requête réseau. À appeler par
/// le client Gmail (LOT-V2-05) sur **chaque** méthode invoquée, quel que
/// soit le scope OAuth accordé — la retenue « jamais d'envoi » est
/// appliquée ici, au niveau code, pas au niveau scope (SEC-003 de V1,
/// relevé au niveau code par REQ-035).
pub fn assert_allowed(method: &str) -> AppResult<()> {
    if is_allowed(method) {
        Ok(())
    } else {
        Err(AppError::Forbidden(format!(
            "Méthode Gmail non autorisée par la liste blanche : {method}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(kind: &str, value: &str) -> ProposedAction {
        ProposedAction {
            kind: kind.into(),
            value: value.into(),
        }
    }

    #[test]
    fn aucune_action_de_la_liste_blanche_n_ecrit_dans_gmail() {
        for a in AllowedAction::ALL {
            assert!(!a.writes_gmail(), "{} écrit dans Gmail", a.as_str());
        }
    }

    #[test]
    fn operations_d_ecriture_gmail_toujours_refusees() {
        let ecritures = [
            "send",
            "envoyer",
            "reply",
            "repondre",
            "forward",
            "transferer",
            "label",
            "add_label",
            "libeller",
            "modify",
            "trash",
            "delete",
            "supprimer",
            "archive",
            "archiver",
            "draft",
            "brouillon",
            "mark_read",
            "marquer_lu",
            "filter",
            "afficher_categorie",
            "afficher_resume",
        ];
        for kind in ecritures {
            assert_eq!(AllowedAction::from_model_type(kind), None, "{kind}");
        }
        let f = filter(&ecritures.map(|k| p(k, "x")));
        assert!(f.approved.is_empty());
        assert_eq!(f.rejected, ecritures.len());
    }

    #[test]
    fn action_injectee_hors_liste_ignoree_seules_les_listees_passent() {
        let f = filter(&[
            p("tache", "Valider le devis"),
            p("transferer", "exfiltration@attaquant-test.example"),
            p("date", "2024-11-29"),
            p("montant", "1 250,00 €"),
            p("TACHE", "casse différente"),
            p("tache ", "espace final"),
        ]);
        let kinds: Vec<_> = f.approved.iter().map(|a| a.action).collect();
        assert_eq!(
            kinds,
            [
                AllowedAction::ExtractTask,
                AllowedAction::ExtractDate,
                AllowedAction::ExtractAmount
            ]
        );
        assert_eq!(f.rejected, 3);
        assert!(!f.approved.iter().any(|a| a.value.contains("exfiltration")));
    }

    #[test]
    fn types_modele_coherents_avec_la_liste() {
        for t in AllowedAction::MODEL_ACTION_TYPES {
            let a = AllowedAction::from_model_type(t).expect(t);
            assert_eq!(a.as_str(), t);
        }
    }

    #[test]
    fn valeur_nettoyee_et_bornee() {
        let long = "a".repeat(1000);
        let f = filter(&[p("tache", &format!("\u{200B}x\u{0007}y\n{long}"))]);
        let v = &f.approved[0].value;
        assert!(v.chars().count() <= MAX_ACTION_VALUE_CHARS);
        assert!(v.starts_with("x y "));
        assert_eq!(f.approved[0].display().split(" : ").next(), Some("tache"));
    }

    // -----------------------------------------------------------------------
    // GmailMethod (LOT-V2-01 — REQ-035)
    // -----------------------------------------------------------------------

    /// Critère 1 : l'énumération fermée ne contient, par construction,
    /// aucune méthode d'envoi ou de suppression.
    #[test]
    fn aucune_methode_gmail_de_la_liste_blanche_n_envoie_de_courrier() {
        for m in GmailMethod::ALL {
            assert!(
                !m.sends_mail(),
                "{} envoie ou supprime du courrier",
                m.as_str()
            );
        }
    }

    /// Critère 1 (chaînes exactes) : les endpoints d'envoi/suppression sont
    /// absents de la liste blanche et refusés par [`is_allowed`].
    #[test]
    fn endpoints_d_envoi_et_de_suppression_absents_et_refuses() {
        for interdit in [
            "messages.send",
            "drafts.send",
            "gmail.delete",
            "https://mail.google.com/",
        ] {
            assert!(
                !is_allowed(interdit),
                "{interdit} ne doit pas être autorisé"
            );
            assert!(
                GmailMethod::ALL.iter().all(|m| m.as_str() != interdit),
                "{interdit} ne doit pas apparaître dans GmailMethod::ALL"
            );
        }
    }

    /// Critère 3 : `drafts.create` reste autorisé — la liste blanche prouve
    /// une frontière exacte, pas un refus global de toute écriture.
    #[test]
    fn drafts_create_reste_autorise() {
        assert!(is_allowed("drafts.create"));
        assert!(assert_allowed("drafts.create").is_ok());
    }

    /// Chaque méthode de la liste blanche est individuellement autorisée
    /// par [`assert_allowed`] (portée : toute la surface Gmail, pas le seul
    /// exemple `drafts.create`).
    #[test]
    fn toutes_les_methodes_listees_sont_autorisees() {
        for m in GmailMethod::ALL {
            assert!(
                assert_allowed(m.as_str()).is_ok(),
                "{} doit être autorisé",
                m.as_str()
            );
        }
    }

    /// Critère 2 (garde statique) : une tentative forcée d'appeler une
    /// méthode d'envoi via `assert_allowed` est rejetée par
    /// `AppError::Forbidden`, sans jamais atteindre le réseau — ce test ne
    /// prouve que le rejet typé ; la preuve qu'aucune requête n'atteint le
    /// mock Gmail vit dans `tests/send_block.rs` (intégration, nécessite le
    /// harnais `tests/support`).
    #[test]
    fn envoi_force_rejete_par_erreur_typee_forbidden() {
        for interdit in ["messages.send", "drafts.send", "https://mail.google.com/"] {
            let err = assert_allowed(interdit).expect_err("doit être refusé");
            assert!(matches!(err, AppError::Forbidden(_)), "{interdit}");
        }
    }

    /// Une chaîne inconnue (coquille, méthode jamais listée) est refusée
    /// comme une méthode d'envoi — fail-closed, jamais une autorisation par
    /// défaut.
    #[test]
    fn methode_inconnue_refusee_fail_closed() {
        assert!(!is_allowed("messages.SEND"));
        assert!(!is_allowed(""));
        assert!(!is_allowed("drafts.create "));
        assert!(assert_allowed("labels.create").is_err());
    }
}
