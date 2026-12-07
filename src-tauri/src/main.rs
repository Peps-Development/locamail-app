// Point d'entrée binaire de LocaMail (orchestrateur Rust).
// Toute la logique vit dans `locamail_lib` (src/lib.rs) pour rester
// compatible avec le pattern mobile de Tauri (lib partagée desktop/mobile)
// même si LocaMail cible exclusivement macOS Apple Silicon en V1.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    locamail_lib::run();
}
