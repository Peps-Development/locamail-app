#!/usr/bin/env bash
# LOT-07 — Récupère le binaire Ollama darwin FIGÉ et l'installe dans
# src-tauri/resources/ollama/bin/ (gitignoré : le binaire n'est jamais commité).
#
# Version figée : 0.34.4 (inclut le correctif des pulls hf.co livré en 0.34.3 ;
# 0.34.2 est à proscrire — R-08). Pour changer de version : mettre à jour
# OLLAMA_VERSION + OLLAMA_SHA256 (champ `digest` de l'asset GitHub
# `ollama-darwin.tgz`) ET src-tauri/resources/ollama/VERSION.
#
# LOT-V2-17 (revue code-review, finding M-02) — ce script écrit aussi, juste
# après extraction et vérification du SHA256 de l'ARCHIVE, un manifeste
# `KNOWN-GOOD-SHA256.txt` (SHA256 PAR FICHIER de chaque Mach-O extrait).
# `scripts/sign-ollama.sh` l'utilise pour détecter une altération de contenu
# entre ce téléchargement vérifié et l'étape de signature — un contrôle que
# le simple horodatage `.version` ne peut pas fournir (il ne porte que sur un
# libellé de version texte, jamais sur le contenu réel des fichiers).
#
# Usage : bash scripts/fetch-ollama.sh [--force]
set -euo pipefail

OLLAMA_VERSION="0.34.4"
OLLAMA_SHA256="e9c8fddaab5f48f47f2c4ae3d23d0732f5182417125353faeed2188e34a22799"
ASSET="ollama-darwin.tgz"
URL="https://github.com/ollama/ollama/releases/download/v${OLLAMA_VERSION}/${ASSET}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RES_DIR="${ROOT}/src-tauri/resources/ollama"
BIN_DIR="${RES_DIR}/bin"
STAMP="${BIN_DIR}/.version"
KNOWN_GOOD="${RES_DIR}/KNOWN-GOOD-SHA256.txt"

# Écrit (écrase) le manifeste SHA256 par fichier des binaires actuellement
# dans BIN_DIR. Déterministe (tri par chemin) pour un diff stable.
write_known_good_manifest() {
  ( cd "${BIN_DIR}" && find . -type f -print0 | sort -z | xargs -0 shasum -a 256 ) > "${KNOWN_GOOD}"
}

pinned_file="$(tr -d '[:space:]' < "${RES_DIR}/VERSION")"
if [[ "${pinned_file}" != "${OLLAMA_VERSION}" ]]; then
  echo "ERREUR : ${RES_DIR}/VERSION (${pinned_file}) != version du script (${OLLAMA_VERSION})." >&2
  exit 1
fi

if [[ "${1:-}" != "--force" && -x "${BIN_DIR}/ollama" && -f "${STAMP}" \
      && "$(cat "${STAMP}")" == "${OLLAMA_VERSION}" ]]; then
  if [[ -f "${KNOWN_GOOD}" ]]; then
    echo "Ollama ${OLLAMA_VERSION} déjà installé dans ${BIN_DIR} (--force pour réinstaller)."
    exit 0
  fi
  # Manifeste absent (installation antérieure à LOT-V2-17) : on ne le génère
  # jamais depuis les fichiers déjà sur disque, qui n'ont pas été revérifiés
  # (N-01). On retélécharge l'archive et on revérifie son SHA256.
  echo "Manifeste ${KNOWN_GOOD} absent : retéléchargement vérifié d'Ollama ${OLLAMA_VERSION}."
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

echo "Téléchargement de ${URL}"
curl --fail --location --proto '=https' --tlsv1.2 --retry 3 -o "${TMP}/${ASSET}" "${URL}"

actual="$(shasum -a 256 "${TMP}/${ASSET}" | awk '{print $1}')"
if [[ "${actual}" != "${OLLAMA_SHA256}" ]]; then
  echo "ERREUR : SHA256 inattendu pour ${ASSET}" >&2
  echo "  attendu : ${OLLAMA_SHA256}" >&2
  echo "  obtenu  : ${actual}" >&2
  exit 1
fi
echo "SHA256 vérifié (${actual})."

rm -rf "${BIN_DIR}"
mkdir -p "${BIN_DIR}"
tar -xzf "${TMP}/${ASSET}" -C "${BIN_DIR}"

if [[ ! -x "${BIN_DIR}/ollama" ]]; then
  echo "ERREUR : l'archive ne contient pas d'exécutable 'ollama' à la racine." >&2
  exit 1
fi
# Retire l'attribut de quarantaine éventuel (binaire non signé en M0, D3).
xattr -dr com.apple.quarantine "${BIN_DIR}" 2>/dev/null || true

# Manifeste d'intégrité (M-02) : écrit APRÈS l'extraction mais AVANT le
# stamp de version, à partir de l'archive dont le SHA256 vient d'être
# vérifié ci-dessus — c'est la base de confiance que sign-ollama.sh contrôle
# avant de signer quoi que ce soit.
write_known_good_manifest
echo "Manifeste d'intégrité écrit : ${KNOWN_GOOD}"

printf '%s' "${OLLAMA_VERSION}" > "${STAMP}"
echo "Ollama ${OLLAMA_VERSION} installé dans ${BIN_DIR}."
