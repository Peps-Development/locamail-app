//! Build script Tauri + injection du client OAuth unique (REQ-034, LOT-V2-02).
//!
//! `LOCAMAIL_OAUTH_CLIENT_ID` / `LOCAMAIL_OAUTH_CLIENT_SECRET` (secret de
//! client *public*/PKCE, pas un vrai secret serveur — voir
//! `docs/oauth-client-public.md`) sont lues dans l'environnement du build et
//! propagées à la compilation via `cargo:rustc-env`, consommées par
//! `src/oauth/client_config.rs` avec `env!(...)`.
//!
//! - Build **release** (`cargo build --release`, `npm run tauri build`) sans
//!   ces deux variables (absentes ou vides) → échec de build explicite :
//!   jamais de valeur par défaut factice livrée (REQ-034 crit. 2).
//! - Build **debug**/`cargo test` sans injection → placeholder
//!   `TODO-LOT-V2-02…` injecté à la place, détecté par
//!   `client_config::is_configured` (le squelette reste sûr tant qu'aucun
//!   identifiant réel n'est fourni).
//!
//! Les valeurs injectées ne sont jamais affichées dans le panic de ce
//! script : seule leur présence/absence est signalée.

const CLIENT_ID_VAR: &str = "LOCAMAIL_OAUTH_CLIENT_ID";
const CLIENT_SECRET_VAR: &str = "LOCAMAIL_OAUTH_CLIENT_SECRET";
const PLACEHOLDER_CLIENT_ID: &str = "TODO-LOT-V2-02.apps.googleusercontent.com";
const PLACEHOLDER_CLIENT_SECRET: &str = "TODO-LOT-V2-02-not-a-real-secret";

fn main() {
    // `tauri_build::build()` émet ses propres `rerun-if-changed`/
    // `rerun-if-env-changed` (tauri.conf.json, capabilities, TAURI_CONFIG…) ;
    // dès qu'un script émet de telles directives, Cargo arrête de surveiller
    // tout le reste du paquet par défaut — y compris `build.rs` lui-même.
    // Sans cette ligne, une modification de ce fichier (ou de ses variables
    // OAuth) ne redéclenche pas ce script tant qu'aucune des directives
    // ci-dessus n'a changé (constaté en implémentant ce lot).
    println!("cargo:rerun-if-changed=build.rs");
    tauri_build::build();
    inject_oauth_client();
}

/// Injecte `client_id`/secret au build (`cargo:rustc-env`), lus depuis
/// l'environnement. Release sans injection → panique (build refusé) ; en
/// dehors de release (debug, `cargo test`), un placeholder explicite est
/// injecté à la place.
fn inject_oauth_client() {
    println!("cargo:rerun-if-env-changed={CLIENT_ID_VAR}");
    println!("cargo:rerun-if-env-changed={CLIENT_SECRET_VAR}");

    let client_id = non_empty_env(CLIENT_ID_VAR);
    let client_secret = non_empty_env(CLIENT_SECRET_VAR);
    // Cargo fixe `PROFILE` à "release" ou "debug" pour les build scripts,
    // selon qu'un build release (`--release`, dont `tauri build`) a été
    // demandé — https://doc.rust-lang.org/cargo/reference/environment-variables.html
    let is_release = std::env::var("PROFILE").as_deref() == Ok("release");

    let (id, secret) = if let (Some(id), Some(secret)) = (&client_id, &client_secret) {
        (id.clone(), secret.clone())
    } else if is_release {
        panic!(
            "Build release refusé : {CLIENT_ID_VAR} ({}) et/ou {CLIENT_SECRET_VAR} ({}) \
             absente(s) ou vide(s). Aucune valeur par défaut factice n'est livrée en \
             production — injecter le client OAuth réel de l'éditeur au build \
             (voir docs/oauth-client-public.md).",
            if client_id.is_some() {
                "présente"
            } else {
                "absente"
            },
            if client_secret.is_some() {
                "présente"
            } else {
                "absente"
            },
        );
    } else {
        (
            PLACEHOLDER_CLIENT_ID.to_owned(),
            PLACEHOLDER_CLIENT_SECRET.to_owned(),
        )
    };

    println!("cargo:rustc-env={CLIENT_ID_VAR}={id}");
    println!("cargo:rustc-env={CLIENT_SECRET_VAR}={secret}");
}

fn non_empty_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}
