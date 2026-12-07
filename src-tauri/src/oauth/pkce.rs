//! PKCE S256 (RFC 7636) et `state` anti-CSRF. Propriétaire : LOT-12.
//!
//! Aléa : CSPRNG de l'OS (`getrandom`). Le `code_verifier` n'apparaît jamais
//! dans l'URL d'autorisation (seul le `code_challenge` y figure) et n'est
//! transmis qu'au token endpoint. Aucun `Debug` ne l'expose.

use std::fmt;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

/// Méthode PKCE unique acceptée (jamais `plain`).
pub const CODE_CHALLENGE_METHOD: &str = "S256";

/// Paire PKCE : `code_verifier` secret + `code_challenge` = BASE64URL(SHA256(verifier)).
pub struct Pkce {
    verifier: Zeroizing<String>,
    challenge: String,
}

impl Pkce {
    /// 32 octets aléatoires → verifier de 43 caractères `[A-Za-z0-9-_]` (RFC 7636 §4.1).
    pub fn generate() -> AppResult<Self> {
        let verifier = Zeroizing::new(URL_SAFE_NO_PAD.encode(random_bytes::<32>()?));
        let challenge = challenge_for(&verifier);
        Ok(Self {
            verifier,
            challenge,
        })
    }

    pub fn verifier(&self) -> &str {
        &self.verifier
    }

    pub fn challenge(&self) -> &str {
        &self.challenge
    }
}

impl fmt::Debug for Pkce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pkce")
            .field("verifier", &"<masqué>")
            .field("challenge", &self.challenge)
            .finish()
    }
}

/// `code_challenge` S256 d'un verifier.
pub fn challenge_for(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// `state` aléatoire (256 bits, base64url) lié à une seule tentative de connexion.
pub fn random_state() -> AppResult<String> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes::<32>()?))
}

/// Comparaison en temps constant (longueurs publiques).
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn random_bytes<const N: usize>() -> AppResult<[u8; N]> {
    let mut buf = [0u8; N];
    getrandom::getrandom(&mut buf).map_err(|_| {
        AppError::OAuth("Impossible de préparer la connexion sécurisée.".to_owned())
    })?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vecteur_rfc7636_annexe_b() {
        assert_eq!(
            challenge_for("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn verifier_conforme_et_aleatoire() {
        let a = Pkce::generate().unwrap();
        let b = Pkce::generate().unwrap();
        assert_eq!(a.verifier().len(), 43);
        assert!(a
            .verifier()
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'));
        assert_ne!(a.verifier(), b.verifier());
        assert_eq!(a.challenge(), challenge_for(a.verifier()));
        assert!(!format!("{a:?}").contains(a.verifier()));
    }

    #[test]
    fn state_aleatoire_et_comparaison() {
        let s1 = random_state().unwrap();
        let s2 = random_state().unwrap();
        assert_ne!(s1, s2);
        assert!(constant_time_eq(&s1, &s1.clone()));
        assert!(!constant_time_eq(&s1, &s2));
        assert!(!constant_time_eq(&s1, &s1[1..]));
    }
}
