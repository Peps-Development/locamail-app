//! LOT-V2-10 (QA M1) — AC-V2-047 / REQ-033 : preuve structurelle que la
//! récupération initiale (3e clic, `ipc::run_mini_simulation`) met bien en
//! file l'analyse de style, comme `v2_m0_oauth_client_injection.rs` le fait
//! pour un autre invariant de ce même fichier.
//!
//! Pourquoi une preuve statique plutôt qu'un test d'intégration classique :
//! `style_profile::maybe_enqueue_initial` prend un `tauri::AppHandle`
//! (runtime concret `Wry` par défaut, pas générique sur `R: Runtime`) — il
//! n'existe aucun moyen de construire cette valeur en test sans un vrai
//! runtime fenêtré (`tauri::test::mock_app()` renvoie un `AppHandle<
//! MockRuntime>`, un type distinct, incompatible). La logique de décision
//! elle-même (« ne jamais relancer une analyse déjà réclamée ») est déjà
//! prouvée dynamiquement, sans `AppHandle`, par
//! `style_profile::tests::should_launch_on_enqueue_ne_declenche_qu_une_fois`.
//! Le seul maillon non couvert par un test dynamique est donc le *câblage*
//! lui-même — cette seule ligne d'appel dans `ipc::run_mini_simulation`.
//! Ce test relit le code source réel de `ipc/mod.rs` et prouve que cet appel
//! existe, qu'il suit l'appel à `simulation::run_mini_simulation` (donc
//! seulement après une récupération réussie), et qu'il n'est gardé par
//! aucune condition supplémentaire (passage inconditionnel, cohérent avec le
//! fait que l'idempotence réelle vit entièrement dans
//! `style_profile::maybe_enqueue_initial`/`should_launch_on_enqueue`, pas
//! dans l'appelant).

use std::fs;
use std::path::PathBuf;

fn src_file(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("lecture {path:?} impossible : {e}"))
}

#[test]
fn run_mini_simulation_met_en_file_l_analyse_de_style_apres_une_recuperation_reussie() {
    let content = src_file("src/ipc/mod.rs");

    let fn_start = content
        .find("pub async fn run_mini_simulation(")
        .expect("la commande IPC run_mini_simulation doit exister");
    // Bornée au corps de cette seule fonction (jusqu'à la commande IPC
    // suivante), pour ne pas se laisser abuser par un appel similaire
    // ailleurs dans le fichier.
    let next_fn = content[fn_start + 1..]
        .find("#[tauri::command")
        .map(|i| fn_start + 1 + i)
        .unwrap_or(content.len());
    let body = &content[fn_start..next_fn];

    let simulation_call = body
        .find("simulation::run_mini_simulation(")
        .expect("run_mini_simulation doit déléguer à simulation::run_mini_simulation");
    let enqueue_call = body.find("style_profile::maybe_enqueue_initial(").expect(
        "run_mini_simulation doit appeler style_profile::maybe_enqueue_initial \
             après une récupération réussie (REQ-033, AC-V2-047)",
    );

    assert!(
        enqueue_call > simulation_call,
        "la mise en file de l'analyse de style doit survenir APRÈS la récupération \
         (jamais avant, jamais en parallèle d'un résultat pas encore connu)"
    );

    // Pas de garde conditionnelle entre les deux appels (ex. `if`/`match`) :
    // l'appel est inconditionnel dès qu'une récupération a réussi (le `?`
    // de la ligne précédente fait déjà échouer tout le chemin sinon).
    // L'idempotence réelle (ne jamais relancer une analyse déjà réclamée)
    // vit entièrement dans `maybe_enqueue_initial`/`should_launch_on_enqueue`,
    // pas ici.
    let between = &body[simulation_call..enqueue_call];
    assert!(
        !between.contains("if ") && !between.contains("match "),
        "aucune condition ne doit séparer la récupération réussie de la mise en \
         file — l'idempotence est la responsabilité de style_profile, pas de \
         l'appelant"
    );
}
