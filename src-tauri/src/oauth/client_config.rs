//! Client OAuth unique de l'app publiée (REQ-034). Propriétaire : LOT-V2-02.
//!
//! V2 n'a plus de config tenant importée par l'utilisateur (REQ-007 retiré) :
//! un seul client OAuth Desktop « External », publié une fois par IArche et
//! embarqué au build, sert tous les utilisateurs. `oauth::mod` (gelé) est
//! déjà rebranché sur cette API ; ce fichier ne touche à rien d'autre.
//!
//! ## Injection au build
//! `client_id` et le « secret » de client sont lus **au build**, jamais au
//! runtime, via les variables d'environnement `LOCAMAIL_OAUTH_CLIENT_ID` /
//! `LOCAMAIL_OAUTH_CLIENT_SECRET`. `build.rs` les propage à la compilation
//! (`cargo:rustc-env`) et ce module les récupère avec `env!(...)` — une
//! valeur figée dans le binaire à la compilation, jamais lue depuis
//! l'environnement de l'utilisateur final.
//!
//! Le « secret » du client Desktop est un **secret de client public/PKCE**
//! (pas un vrai secret serveur) : sûr à embarquer dans un binaire distribué,
//! mais tenu hors des sources malgré tout et injecté au build — voir
//! `docs/oauth-client-public.md`.
//!
//! - Build **release** (`cargo build --release`, `npm run tauri build`) sans
//!   ces deux variables → `build.rs` fait échouer le build explicitement.
//!   Jamais de valeur par défaut factice livrée (REQ-034 crit. 2).
//! - Build **debug**/`cargo test` sans injection → `build.rs` injecte un
//!   placeholder explicitement invalide (préfixé [`PLACEHOLDER_PREFIX`]),
//!   détecté par [`is_configured`] ; [`super::connect_gmail`] refuse de
//!   joindre Google tant qu'il est présent.

use zeroize::Zeroizing;

use super::SCOPES;

/// Préfixe du placeholder de build (debug/test sans injection réelle). Tant
/// qu'il préfixe l'identifiant, aucun parcours réel ne doit joindre Google
/// (garde de [`super::connect_gmail`] via [`is_configured`]).
const PLACEHOLDER_PREFIX: &str = "TODO-LOT-V2-02";

/// Client OAuth Desktop unique, embarqué au build (REQ-034).
pub struct OAuthClient {
    pub client_id: String,
    /// "Secret" PKCE d'un client public (pas un vrai secret serveur), gardé
    /// hors du dépôt malgré tout, injecté au build.
    pub client_secret: Zeroizing<String>,
    /// Scopes fermés de l'app (REQ-034) — identiques à `oauth::SCOPES`,
    /// aucun autre scope n'est atteignable.
    pub scopes: &'static [&'static str],
}

/// `true` dès qu'un vrai client OAuth est injecté au build (`client_id` ne
/// porte pas le préfixe placeholder) ; `false` pour un build debug/test sans
/// injection. Fail-closed : en cas de doute (préfixe présent), jamais
/// considéré configuré.
pub fn is_configured(client: &OAuthClient) -> bool {
    !client.client_id.starts_with(PLACEHOLDER_PREFIX)
}

/// `client_id`/secret figés au build par `build.rs` (`cargo:rustc-env`)
/// depuis `LOCAMAIL_OAUTH_CLIENT_ID`/`LOCAMAIL_OAUTH_CLIENT_SECRET`. Voir la
/// doc de ce module pour le comportement en release vs debug/test.
pub fn current() -> OAuthClient {
    OAuthClient {
        client_id: env!("LOCAMAIL_OAUTH_CLIENT_ID").to_owned(),
        client_secret: Zeroizing::new(env!("LOCAMAIL_OAUTH_CLIENT_SECRET").to_owned()),
        scopes: &SCOPES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_couvrent_exactement_le_contrat_req_034() {
        assert_eq!(current().scopes, SCOPES);
        assert_eq!(current().scopes.len(), 4);
    }

    #[test]
    fn client_id_et_secret_non_vides() {
        let c = current();
        assert!(!c.client_id.is_empty());
        assert!(!c.client_secret.is_empty());
    }

    /// Invariant valable quelle que soit l'injection au build : `is_configured`
    /// reflète exactement l'absence du préfixe placeholder, jamais l'inverse
    /// (fail-closed — un id qui porte le préfixe n'est jamais pris pour un
    /// client réel, même par accident).
    #[test]
    fn coherence_is_configured_et_prefixe_placeholder() {
        let c = current();
        assert_eq!(
            is_configured(&c),
            !c.client_id.starts_with(PLACEHOLDER_PREFIX)
        );
    }

    /// `cargo test` (sans `LOCAMAIL_OAUTH_CLIENT_ID`/`_SECRET`) → placeholder
    /// debug, non configuré : REQ-034 crit. 2, aucune connexion réelle sans
    /// injection explicite. Si ce test tourne dans un build où les variables
    /// ont bien été exportées à une vraie valeur (vérification manuelle de
    /// ce lot, même shell pour le build et l'exécution des tests),
    /// `current()` doit refléter exactement ce qui a été injecté — c'est le
    /// critère « build injecté utilise l'id injecté ».
    ///
    /// Note : Cargo réexpose au runtime de `cargo test`/`cargo run` la
    /// valeur `cargo:rustc-env` résolue par `build.rs` — la variable est
    /// donc **toujours** visible ici, y compris quand `build.rs` n'a fait
    /// qu'injecter le placeholder de repli. On ne peut donc distinguer
    /// « vraie injection » de « placeholder » qu'en comparant au préfixe
    /// connu, jamais à la simple présence/non-vacuité de la variable.
    #[test]
    fn injection_au_build_reflete_lenvironnement_si_fournie() {
        let c = current();
        match std::env::var("LOCAMAIL_OAUTH_CLIENT_ID") {
            Ok(id) if !id.is_empty() && !id.starts_with(PLACEHOLDER_PREFIX) => {
                assert_eq!(
                    c.client_id, id,
                    "le client injecté au build doit être celui exposé par current()"
                );
                assert!(
                    is_configured(&c),
                    "un client réellement injecté doit être considéré configuré"
                );
            }
            _ => {
                assert!(c.client_id.starts_with(PLACEHOLDER_PREFIX));
                assert!(!is_configured(&c));
            }
        }
    }
}
