//! Lien vers la politique de confidentialité publiée (LOT-V2-16 — REQ-045).
//!
//! L'app ouvre **une seule** adresse, constante et compilée dans le binaire :
//! la webview ne transmet aucune URL (commande IPC sans paramètre), donc
//! cette commande ne peut pas servir à ouvrir une destination arbitraire.
//! Même mécanisme que la connexion Google (`oauth::loopback::open_system_browser`) :
//! `/usr/bin/open`, argument unique, sans shell ni plugin Tauri — la
//! capability de la fenêtre reste minimale.

use crate::error::{AppError, AppResult};

/// Adresse publique de la politique (rendu de `PRIVACY.md` par le site).
pub const PRIVACY_POLICY_URL: &str = "https://locamail.fr/confidentialite";

/// Ouvre [`PRIVACY_POLICY_URL`] dans le navigateur par défaut.
pub fn open_privacy_policy() -> AppResult<()> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg(PRIVACY_POLICY_URL)
        .status()
        .map_err(|_| open_err())?;
    if status.success() {
        Ok(())
    } else {
        Err(open_err())
    }
}

fn open_err() -> AppError {
    // Aucune variante dédiée : `Config` couvre la configuration du poste
    // (ici, le navigateur par défaut). Le message donne l'adresse pour
    // qu'elle reste consultable à la main.
    AppError::Config(format!(
        "Impossible d'ouvrir le navigateur. La politique est consultable sur {PRIVACY_POLICY_URL}."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_constante_https_vers_la_page_publiee() {
        let url = reqwest::Url::parse(PRIVACY_POLICY_URL).unwrap();
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("locamail.fr"));
        assert_eq!(url.path(), "/confidentialite");
    }
}
