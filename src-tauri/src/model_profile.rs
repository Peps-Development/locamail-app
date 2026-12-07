//! Profil modèle unique (ADR-04, révisé le 2026-09-27) + contrôle VRAM via
//! `GET /api/ps` (LOT-09 — REQ-005).
//!
//! | RAM détectée | Modèle               | `num_ctx` |
//! |--------------|----------------------|-----------|
//! | < 16 Go      | installation refusée | —         |
//! | ≥ 16 Go      | Qwen3.5-9B Q4_K_M    | 16 384    |
//!
//! Le 27B (Q2_K / Q4_K_M) et la sélection par RAM sont abandonnés : le tri et
//! l'extraction n'ont pas besoin d'un 27B, qui occupait 13–15 Go d'un Mac
//! 16 Go. Le 9B tient en ~7 Go cache KV compris.
//!
//! **Sources du modèle** : voir [`SOURCE`] — les valeurs marquées
//! `TODO-VERIFY` doivent être confirmées à la recette LOT-21 (matériel réel)
//! avant toute release.

use crate::download::ModelSource;
use crate::engine::client::{PsResponse, RunningModel};
use crate::error::{AppError, AppResult};
use crate::preflight::MIN_RAM_GB;

/// Nom de l'alias créé à l'étape 4 (partagé avec LOT-16).
pub use crate::classify::MODEL_ALIAS;

/// Seuil de la vérification GPU (étape 6) : part du modèle en VRAM.
pub const MIN_VRAM_RATIO: f64 = 0.95;

/// Sous-chaîne à laquelle l'UI (LOT-11) est couplée pour l'avertissement VRAM.
pub const REDUCED_PERF_MARKER: &str = "performances réduites";

/// Profil modèle ADR-04.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelProfile {
    /// Identifiant stable (persisté, affiché dans la config tenant).
    pub id: &'static str,
    /// Libellé lisible, ex. « Qwen3.5-9B Q4_K_M ».
    pub label: &'static str,
    /// Quantification GGUF.
    pub quant: &'static str,
    /// `num_ctx` par défaut, passé à chaque requête.
    pub num_ctx: u32,
}

pub const PROFILE_QWEN35_9B_Q4KM: ModelProfile = ModelProfile {
    id: "qwen3.5-9b-q4_k_m",
    label: "Qwen3.5-9B Q4_K_M",
    quant: "Q4_K_M",
    num_ctx: 16_384,
};

/// Tous les profils déclarés.
pub const PROFILES: [ModelProfile; 1] = [PROFILE_QWEN35_9B_Q4KM];

/// Profil utilisé : Qwen3.5-9B Q4_K_M / 16 384 pour tout Mac ≥ 16 Go.
pub fn select_profile(ram_gb: u32) -> AppResult<ModelProfile> {
    if ram_gb < MIN_RAM_GB {
        return Err(AppError::Preflight(format!(
            "Votre Mac n'a pas assez de mémoire : {MIN_RAM_GB} Go requis, {ram_gb} Go constatés."
        )));
    }
    Ok(PROFILE_QWEN35_9B_Q4KM)
}

/// Profil par identifiant persisté.
pub fn by_id(id: &str) -> Option<ModelProfile> {
    PROFILES.iter().copied().find(|p| p.id == id)
}

/// Source de téléchargement d'une quantification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuantSource {
    pub quant: &'static str,
    /// Nom passé à `POST /api/pull`.
    pub ollama_model: &'static str,
    /// URL HTTPS directe du GGUF (fallback, REQ-004).
    pub hf_url: &'static str,
    /// SHA256 publié du GGUF (oid LFS Hugging Face).
    pub sha256: &'static str,
    /// Nom local du GGUF.
    pub file_name: &'static str,
    /// `true` tant que la valeur n'a pas été confirmée en recette (LOT-21).
    pub todo_verify: bool,
}

/// Vérifié le 2026-10-01 (relevé initial 2026-09-27) :
/// - tag officiel Ollama `qwen3.5:9b-q4_K_M` (même manifeste que `qwen3.5:9b`,
///   blob unique `sha256:dec52a44…`, 6 594 462 816 octets) — identique au
///   modèle installé en réel au checkpoint 2 ;
/// - fallback HF `unsloth/Qwen3.5-9B-GGUF`, fichier `Qwen3.5-9B-Q4_K_M.gguf`
///   (5 680 522 464 octets, SHA256 = `lfs.oid` = `x-linked-etag`). L'écart de
///   ~0,9 Go avec le blob Ollama est la tour vision (`qwen35.vision.*`, 441
///   tenseurs `v.*`) et les tenseurs `mtp`, absents du GGUF HF texte seul ;
///   mêmes 32 blocs et `tokenizer.chat_template` présent. Chemin de secours
///   éprouvé de bout en bout (Ollama 0.34.4 isolé) : blob 201, création OK,
///   `/api/show` avec template + `num_ctx` 16 384 + température 0,1, inférence
///   JSON valide en 7 s, 100 % VRAM.
pub const SOURCE: QuantSource = QuantSource {
    quant: "Q4_K_M",
    ollama_model: "qwen3.5:9b-q4_K_M",
    hf_url: "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/main/Qwen3.5-9B-Q4_K_M.gguf",
    sha256: "03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8",
    file_name: "Qwen3.5-9B-Q4_K_M.gguf",
    todo_verify: false,
};

/// Toutes les sources déclarées.
pub const SOURCES: [QuantSource; 1] = [SOURCE];

impl ModelProfile {
    /// Source (pull + fallback HF) de ce profil.
    pub fn quant_source(&self) -> AppResult<QuantSource> {
        SOURCES
            .iter()
            .copied()
            .find(|s| s.quant == self.quant)
            .ok_or_else(|| AppError::Download("Source du modèle introuvable.".into()))
    }

    /// [`ModelSource`] attendue par `download::install_model` (LOT-08).
    pub fn model_source(&self) -> AppResult<ModelSource> {
        let s = self.quant_source()?;
        Ok(ModelSource {
            ollama_model: s.ollama_model.into(),
            hf_url: s.hf_url.into(),
            sha256: s.sha256.into(),
            file_name: s.file_name.into(),
        })
    }
}

/// Résultat de la vérification GPU (étape 6).
#[derive(Debug, Clone, PartialEq)]
pub struct GpuCheck {
    /// Part du modèle en VRAM (0.0–1.0), `None` si le modèle n'est pas chargé.
    pub vram_ratio: Option<f64>,
    /// `true` ⇔ ratio ≥ 95 %.
    pub full_gpu: bool,
    /// Message utilisateur (contient [`REDUCED_PERF_MARKER`] si `!full_gpu`).
    pub message: String,
}

fn is_alias(m: &RunningModel, model: &str) -> bool {
    m.name == model
        || m.name
            .strip_prefix(model)
            .is_some_and(|r| r.starts_with(':'))
}

/// Compare `size_vram` / `size` du modèle `model` dans `GET /api/ps`.
pub fn check_vram(ps: &PsResponse, model: &str) -> GpuCheck {
    let ratio = ps
        .models
        .iter()
        .find(|m| is_alias(m, model))
        .map(RunningModel::vram_ratio);
    match ratio {
        Some(r) if r >= MIN_VRAM_RATIO => GpuCheck {
            vram_ratio: Some(r),
            full_gpu: true,
            message: format!(
                "Accélération graphique vérifiée : {} % du modèle en mémoire graphique.",
                pct(r)
            ),
        },
        Some(r) => GpuCheck {
            vram_ratio: Some(r),
            full_gpu: false,
            message: format!(
                "Attention, {REDUCED_PERF_MARKER} : seulement {} % du modèle tient en mémoire \
                 graphique (95 % attendus). Fermez les applications gourmandes, ou demandez \
                 à votre administrateur un modèle plus léger.",
                pct(r)
            ),
        },
        None => GpuCheck {
            vram_ratio: None,
            full_gpu: false,
            message: format!(
                "Attention, {REDUCED_PERF_MARKER} possibles : l'occupation de la mémoire \
                 graphique n'a pas pu être vérifiée. Si le tri est lent, demandez à votre administrateur \
                 un modèle plus léger."
            ),
        },
    }
}

/// Pourcentage entier arrondi à l'inférieur (82,9 % → 82 %, jamais 95 % affiché
/// pour un ratio sous le seuil).
fn pct(r: f64) -> u32 {
    (r.clamp(0.0, 1.0) * 100.0).floor() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ps(name: &str, size: u64, size_vram: u64) -> PsResponse {
        PsResponse {
            models: vec![RunningModel {
                name: name.into(),
                size,
                size_vram,
            }],
        }
    }

    #[test]
    fn profil_unique_9b_16384() {
        assert_eq!(
            select_profile(8).unwrap_err().kind(),
            crate::error::AppErrorKind::Preflight
        );
        assert!(select_profile(15).is_err());
        for ram in [16, 18, 24, 48, 128] {
            let p = select_profile(ram).unwrap();
            assert_eq!(p, PROFILE_QWEN35_9B_Q4KM);
            assert_eq!(p.label, "Qwen3.5-9B Q4_K_M");
            assert_eq!(p.num_ctx, 16_384);
        }
    }

    #[test]
    fn message_refus_ram_chiffre() {
        let msg = select_profile(8).unwrap_err().to_string();
        assert!(msg.contains("16 Go") && msg.contains("8 Go"), "{msg}");
    }

    #[test]
    fn sources_valides_et_verifiees() {
        for p in PROFILES {
            let src = p.model_source().unwrap();
            src.validate().unwrap();
            assert!(src.hf_url.starts_with("https://huggingface.co/"));
        }
        assert!(SOURCES.iter().all(|s| !s.todo_verify));
    }

    #[test]
    fn by_id_retrouve_les_profils() {
        for p in PROFILES {
            assert_eq!(by_id(p.id), Some(p));
        }
        assert_eq!(by_id("inconnu"), None);
    }

    #[test]
    fn vram_pleine() {
        let c = check_vram(&ps("locamail:latest", 100, 100), MODEL_ALIAS);
        assert!(c.full_gpu);
        assert!(!c.message.contains(REDUCED_PERF_MARKER));
        assert!(check_vram(&ps("locamail", 100, 95), MODEL_ALIAS).full_gpu);
    }

    #[test]
    fn vram_insuffisante_porte_le_marqueur() {
        let c = check_vram(&ps("locamail", 1000, 949), MODEL_ALIAS);
        assert!(!c.full_gpu);
        assert!(c.message.contains("performances réduites"));
        assert!(c.message.contains("94 %"));
        assert!(c.message.contains("plus léger"));
    }

    #[test]
    fn modele_absent_de_ps() {
        let c = check_vram(&ps("autre-modele", 100, 100), MODEL_ALIAS);
        assert_eq!(c.vram_ratio, None);
        assert!(c.message.contains(REDUCED_PERF_MARKER));
        let c = check_vram(&ps("locamailx", 100, 100), MODEL_ALIAS);
        assert_eq!(c.vram_ratio, None);
    }
}
