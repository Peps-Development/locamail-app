//! AC-048 / REQ-027 crit. 1 — preuve structurelle (comme
//! `gmail_client::tests::aucune_route_d_ecriture_dans_le_source`, revue de
//! code exécutable plutôt qu'un test à l'exécution) : l'app n'expose aucun
//! endpoint HTTP de pilotage. La webview ne parle à l'orchestrateur Rust que
//! via l'IPC Tauri (`invoke`/événements), jamais via un serveur réseau — seul
//! Ollama (processus enfant supervisé, LOT-07) écoute en HTTP, sur un port
//! loopback aléatoire, et seulement pour sa propre API d'inférence.
//!
//! Ce test n'a besoin d'aucun matériel : il relit le code source réel
//! (`Cargo.toml`, `src/lib.rs`, tout `src/**/*.rs`) et vérifie des invariants
//! architecturaux mécaniques. Le comportement d'exécution de chacun des deux
//! seuls points `TcpListener::bind` restants (OAuth loopback éphémère, moteur
//! Ollama loopback) est lui déjà prouvé par `tests/oauth.rs` (fermeture après
//! l'unique callback) et `tests/engine.rs` (bind loopback, port choisi par
//! l'OS, API Ollama uniquement).

use std::fs;
use std::path::{Path, PathBuf};

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("lecture {}: {e}", path.display()))
}

/// Liste tous les fichiers `.rs` sous `src/` (pas `tests/`, pas `target/`).
fn all_rust_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&src_dir(), &mut out);
    out
}

/// Aucun framework de serveur HTTP (qui exposerait un port de pilotage) n'est
/// une dépendance du binaire — ni directe (`Cargo.toml`) ni résolue
/// (`Cargo.lock`, détecte aussi un ajout transitif inattendu).
#[test]
fn aucune_dependance_serveur_http_dans_le_manifeste() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = read(&root.join("Cargo.toml"));
    let lock = read(&root.join("Cargo.lock"));

    // Frameworks serveur HTTP usuels en Rust. `hyper` seul est exclu de cette
    // liste : `reqwest` (client HTTP du moteur Ollama et du fallback HF,
    // REQ-027/§6.2) le tire en dépendance transitive côté *client* — c'est
    // `hyper::Server` (le composant serveur) qui serait le signal, détecté
    // séparément ci-dessous dans le code source.
    let forbidden_crates = [
        "axum",
        "warp",
        "actix-web",
        "actix-rt",
        "actix-http",
        "tiny_http",
        "rocket",
        "tide",
        "tauri-plugin-localhost",
        "tauri-plugin-http-server",
    ];
    for name in forbidden_crates {
        assert!(
            !manifest.contains(name),
            "Cargo.toml ne doit déclarer aucun framework serveur HTTP ({name})"
        );
        let needle = format!("name = \"{name}\"");
        assert!(
            !lock.contains(&needle),
            "Cargo.lock ne doit résoudre aucun framework serveur HTTP ({name})"
        );
    }
}

/// Le point d'entrée (`src/lib.rs`, propriété LOT-01/FROZEN) n'enregistre que
/// l'IPC Tauri standard (`invoke_handler` + `generate_handler!`) comme
/// surface de pilotage — jamais un plugin ou un serveur réseau additionnel.
#[test]
fn point_d_entree_n_enregistre_que_l_ipc_tauri() {
    let lib_rs = read(&src_dir().join("lib.rs"));
    assert!(
        lib_rs.contains("invoke_handler(tauri::generate_handler!"),
        "lib.rs doit piloter l'app via l'IPC Tauri standard"
    );
    for forbidden in [
        ".plugin(",
        "axum::",
        "warp::",
        "hyper::Server",
        "TcpListener",
    ] {
        assert!(
            !lib_rs.contains(forbidden),
            "lib.rs ne doit enregistrer aucune surface réseau additionnelle ({forbidden})"
        );
    }
}

/// Chaque site `TcpListener::bind` du code de *production* (hors `#[cfg(test)]`
/// et hors module gated `testkit`, qui ne compile jamais dans le binaire
/// livré) appartient à la liste exhaustive et documentée des deux usages
/// légitimes : le callback OAuth loopback éphémère (LOT-12) et le port
/// aléatoire du moteur Ollama supervisé (LOT-07). Aucun autre serveur de
/// pilotage ne doit jamais apparaître.
#[test]
fn seuls_oauth_loopback_et_moteur_ollama_ouvrent_un_port_en_production() {
    const ALLOWED: [&str; 2] = ["oauth/loopback.rs", "engine/process.rs"];

    let mut offenders = Vec::new();
    for path in all_rust_files() {
        let content = read(&path);
        // Ne considère que le code de production : tout ce qui précède le
        // premier `#[cfg(test)]` (même convention que
        // `gmail_client::tests::aucune_route_d_ecriture_dans_le_source`), et
        // seulement si le fichier n'est pas entièrement gated test/testkit.
        if content.contains("#![cfg(any(test, feature = \"testkit\"))]")
            || content.contains("#![cfg(test)]")
        {
            continue; // module entier absent du binaire livré (ex. testkit).
        }
        let production_code = content.split("#[cfg(test)]").next().unwrap_or(&content);
        if !production_code.contains("TcpListener::bind") {
            continue;
        }
        let rel = path
            .strip_prefix(src_dir())
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if !ALLOWED.contains(&rel.as_str()) {
            offenders.push(rel);
        }
    }
    assert!(
        offenders.is_empty(),
        "fichier(s) de production ouvrant un port TCP hors de la liste autorisée {ALLOWED:?} : {offenders:?}"
    );
}
