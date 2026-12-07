//! LOT-V2-04 — AC-V2-049 (REQ-034 crit. 2) : preuve structurelle, comme
//! `gmail_client::tests::aucune_route_d_ecriture_dans_le_source` ou
//! `no_control_http_server.rs`, qu'aucun identifiant OAuth **réel** n'est
//! commité dans le dépôt, et que `client_id`/`client_secret` ne sont jamais
//! lus autrement qu'au build (`env!(...)`, injecté par `build.rs` depuis
//! `LOCAMAIL_OAUTH_CLIENT_ID`/`LOCAMAIL_OAUTH_CLIENT_SECRET`).
//!
//! Ce test relit le code source réel de `client_config.rs` et `build.rs` :
//! toute occurrence du suffixe `.apps.googleusercontent.com` (format d'un
//! identifiant client Google) doit porter le préfixe placeholder connu
//! (`TODO-LOT-V2-02`) — jamais un identifiant qui ressemblerait à un vrai
//! client publié. Complète `client_config::tests` (qui prouve le
//! comportement d'exécution de `is_configured`/`current()`) par la preuve
//! statique correspondante, et sert de garde de régression si un futur
//! commit venait à coller en dur un identifiant réel « pour tester vite ».
//!
//! N'a besoin d'aucun matériel ni feature particulière (source scan pur).

use std::fs;
use std::path::PathBuf;

const PLACEHOLDER_PREFIX: &str = "TODO-LOT-V2-02";
const GOOGLE_CLIENT_ID_SUFFIX: &str = ".apps.googleusercontent.com";

fn src_file(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("lecture {path:?} impossible : {e}"))
}

/// Chaque occurrence du suffixe d'un identifiant client Google, dans les
/// deux seuls fichiers qui en parlent, doit porter le préfixe placeholder —
/// jamais un identifiant qui ressemblerait à un vrai client publié par
/// IArche (la seule façon de l'obtenir est l'injection au build, voir
/// `docs/oauth-client-public.md`).
#[test]
fn aucun_identifiant_oauth_reel_commite_dans_client_config_ou_build_rs() {
    for rel in ["src/oauth/client_config.rs", "build.rs"] {
        let content = src_file(rel);
        for line in content.lines() {
            if !line.contains(GOOGLE_CLIENT_ID_SUFFIX) {
                continue;
            }
            assert!(
                line.contains(PLACEHOLDER_PREFIX),
                "{rel} contient une occurrence de `{GOOGLE_CLIENT_ID_SUFFIX}` sans le préfixe \
                 placeholder `{PLACEHOLDER_PREFIX}` — identifiant réel suspecté : {line:?}"
            );
        }
    }
}

/// `client_config.rs` ne lit `client_id`/`client_secret` que via `env!(...)`
/// (figé au build), jamais via `std::env::var` au runtime ni une valeur
/// constante codée en dur — sinon une app déjà compilée pourrait être
/// reconfigurée à l'exécution, ou un identifiant pourrait être codé en dur
/// hors du mécanisme d'injection `build.rs`.
#[test]
fn client_id_et_secret_lus_uniquement_via_env_macro_au_build() {
    let content = src_file("src/oauth/client_config.rs");
    let production_code = content
        .split("#[cfg(test)]")
        .next()
        .expect("fragment avant #[cfg(test)]");
    assert!(
        production_code.contains(r#"env!("LOCAMAIL_OAUTH_CLIENT_ID")"#),
        "client_id doit être lu via env!(...) (injection au build)"
    );
    assert!(
        production_code.contains(r#"env!("LOCAMAIL_OAUTH_CLIENT_SECRET")"#),
        "client_secret doit être lu via env!(...) (injection au build)"
    );
    assert!(
        !production_code.contains("std::env::var"),
        "aucune lecture runtime de l'environnement utilisateur pour le client OAuth"
    );
}

/// `.env.example` (racine du dépôt) ne porte que des valeurs placeholder —
/// jamais un identifiant qui ressemblerait à un vrai client publié.
#[test]
fn env_example_racine_ne_contient_aucun_identifiant_reel() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri a un parent (racine du dépôt)")
        .join(".env.example");
    let content = fs::read_to_string(&path).unwrap_or_else(|e| panic!("lecture {path:?} : {e}"));
    for line in content.lines() {
        if line.trim_start().starts_with('#') || !line.contains('=') {
            continue;
        }
        assert!(
            !line.contains(GOOGLE_CLIENT_ID_SUFFIX) || line.contains(PLACEHOLDER_PREFIX) || {
                let value = line.split_once('=').map(|(_, v)| v.trim()).unwrap_or("");
                value.is_empty()
            },
            ".env.example:  {line:?} ne doit contenir qu'un placeholder vide ou explicite"
        );
    }
}
