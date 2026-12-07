//! Erreurs typées de l'orchestrateur (LOT-01 — fichier figé).
//!
//! `AppError` est la seule erreur qui traverse l'IPC. Elle est sérialisée vers
//! la webview sous la forme `{ kind, message }` (type TS `AppErrorPayload`,
//! généré dans `src/bindings.ts`).
//!
//! **Règle REQ-029** : le `message` est un texte en français neutre destiné à
//! l'utilisateur. Il ne doit JAMAIS contenir de contenu de mail (sujet, corps,
//! expéditeur, extrait, pièce jointe) ni de secret (token, `client_secret`,
//! clé SQLCipher). Les modules domaine sont responsables de construire des
//! messages génériques ; les détails techniques vont dans les logs expurgés
//! (LOT-06), pas ici.

use serde::{Serialize, Serializer};
use ts_rs::TS;

/// Erreur applicative unique renvoyée par toutes les commandes IPC.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Pré-requis système non satisfaits (arch, macOS, RAM, disque, FileVault).
    #[error("{0}")]
    Preflight(String),
    /// Moteur d'inférence local (démarrage, supervision, API REST).
    #[error("{0}")]
    Engine(String),
    /// Téléchargement / vérification d'intégrité du modèle.
    #[error("{0}")]
    Download(String),
    /// Configuration tenant (signature Ed25519, format, persistance).
    #[error("{0}")]
    Config(String),
    /// Flux OAuth Desktop (PKCE, loopback, échange/refresh de token).
    #[error("{0}")]
    OAuth(String),
    /// Appels Gmail API.
    #[error("{0}")]
    Gmail(String),
    /// Méthode Gmail refusée par la liste blanche (LOT-V2-01, REQ-035) —
    /// rejet de [`crate::whitelist::assert_allowed`], **avant** toute
    /// requête réseau. Mappée sur [`AppErrorKind::Gmail`] côté IPC (voir
    /// [`AppError::kind`]) plutôt que sur une nouvelle variante de
    /// `AppErrorKind` : `src/bindings.ts`/`src/ipc.ts` sont gelés depuis
    /// LOT-V2-00 (contrat IPC re-gelé) et ce refus reste, pour le front,
    /// une erreur de la famille Gmail. `matches!(err, AppError::Forbidden(_))`
    /// reste le moyen de le distinguer côté Rust (tests, LOT-V2-05).
    #[error("{0}")]
    Forbidden(String),
    /// Classification / sortie du modèle.
    #[error("{0}")]
    Inference(String),
    /// Base locale chiffrée (SQLCipher).
    #[error("{0}")]
    Store(String),
    /// Trousseau macOS.
    #[error("{0}")]
    Keychain(String),
    /// Commande déclarée au LOT-01 mais pas encore implémentée par son lot.
    #[error("Cette fonctionnalité n'est pas encore disponible dans cette version.")]
    NotImplemented,
}

/// Famille d'erreur exposée au front (discriminant stable pour l'UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AppErrorKind {
    Preflight,
    Engine,
    Download,
    Config,
    #[serde(rename = "oauth")]
    OAuth,
    Gmail,
    Inference,
    Store,
    Keychain,
    NotImplemented,
}

/// Forme sérialisée d'une `AppError`, telle que reçue par `invoke()` en cas d'échec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct AppErrorPayload {
    pub kind: AppErrorKind,
    /// Message en français neutre, sans contenu de mail ni secret.
    pub message: String,
}

impl AppError {
    /// Discriminant exposé au front.
    pub fn kind(&self) -> AppErrorKind {
        match self {
            AppError::Preflight(_) => AppErrorKind::Preflight,
            AppError::Engine(_) => AppErrorKind::Engine,
            AppError::Download(_) => AppErrorKind::Download,
            AppError::Config(_) => AppErrorKind::Config,
            AppError::OAuth(_) => AppErrorKind::OAuth,
            AppError::Gmail(_) => AppErrorKind::Gmail,
            AppError::Forbidden(_) => AppErrorKind::Gmail,
            AppError::Inference(_) => AppErrorKind::Inference,
            AppError::Store(_) => AppErrorKind::Store,
            AppError::Keychain(_) => AppErrorKind::Keychain,
            AppError::NotImplemented => AppErrorKind::NotImplemented,
        }
    }

    /// Payload `{ kind, message }` envoyé à la webview.
    pub fn to_payload(&self) -> AppErrorPayload {
        AppErrorPayload {
            kind: self.kind(),
            message: self.to_string(),
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_payload().serialize(serializer)
    }
}

/// Alias de résultat pour les commandes IPC et les modules domaine.
pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialise_en_kind_message() {
        let json = serde_json::to_value(AppError::Config("Signature invalide.".into())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "config", "message": "Signature invalide." })
        );
    }

    #[test]
    fn not_implemented_a_un_message_francais_stable() {
        let json = serde_json::to_value(AppError::NotImplemented).unwrap();
        assert_eq!(json["kind"], "not_implemented");
        assert!(json["message"]
            .as_str()
            .unwrap()
            .contains("pas encore disponible"));
    }

    #[test]
    fn oauth_kind_lisible() {
        let json = serde_json::to_value(AppError::OAuth("x".into())).unwrap();
        assert_eq!(json["kind"], "oauth");
    }

    /// LOT-V2-01 : `Forbidden` est bien une variante distincte côté Rust
    /// (`matches!`), mais se sérialise sous le `kind` existant `gmail` —
    /// aucune nouvelle valeur `AppErrorKind`, donc aucune dérive de
    /// `src/bindings.ts`/`src/ipc.ts` (gelés depuis LOT-V2-00).
    #[test]
    fn forbidden_se_serialise_sous_le_kind_gmail() {
        let err = AppError::Forbidden("Méthode Gmail non autorisée.".into());
        assert!(matches!(err, AppError::Forbidden(_)));
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["kind"], "gmail");
        assert_eq!(json["message"], "Méthode Gmail non autorisée.");
    }
}
