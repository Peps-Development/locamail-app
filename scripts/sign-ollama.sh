#!/usr/bin/env bash
# LOT-V2-17 — Signe indépendamment, hardened runtime, chaque fichier Mach-O
# embarqué comme ressource Ollama (binaire principal, bibliothèques
# dynamiques, "bundles" GGML dlopen'ées) — AVANT que `tauri build` ne signe
# l'app elle-même (REQ-032, AC-V2-045/046).
#
# Appelé automatiquement par Tauri via le hook `build.beforeBundleCommand`
# de src-tauri/tauri.conf.json, à CHAQUE `tauri build` / `npx tauri build`
# — y compris en local sans certificat. Dans ce cas (APPLE_SIGNING_IDENTITY
# non défini), ce script ne fait RIEN et sort en succès : le build local
# ad-hoc actuel (signingIdentity "-" dans tauri.conf.json) n'est pas modifié.
#
# Pourquoi signer ICI (sur la ressource source, avant le bundling) et pas
# après coup sur le .app final : `tauri build` scelle les empreintes de
# TOUTES les ressources du bundle dans la signature de l'app (le
# "CodeResources" du bundle) au moment où il signe l'app. Si on modifiait
# les binaires Ollama APRÈS (en les signant à l'intérieur d'un .app déjà
# signé), on changerait leurs octets et on invaliderait la signature de
# l'app ("resource envelope is obsolete"). On signe donc la ressource à sa
# source (src-tauri/resources/ollama/bin/), via le hook `beforeBundleCommand`
# qui s'exécute APRÈS la compilation mais AVANT que Tauri ne copie les
# ressources dans Contents/Resources/ puis ne signe l'app : l'app scelle
# alors des fichiers déjà signés, dans le bon ordre.
#
# Contrôle d'intégrité (revue code-review, finding M-02) : AVANT de signer
# quoi que ce soit, chaque fichier Mach-O doit avoir son SHA256 ACTUEL
# présent dans resources/ollama/KNOWN-GOOD-SHA256.txt — un manifeste écrit
# par scripts/fetch-ollama.sh juste après extraction de l'archive dont le
# SHA256 global vient d'être vérifié. C'est un contrôle de CONTENU
# cryptographique (SHA256 par fichier), pas seulement un libellé de version
# — il détecte qu'un fichier a été remplacé entre le téléchargement vérifié
# et cette étape de signature (ex. dépendance npm/cargo compromise exécutée
# dans la même fenêtre de build, cf. finding M-02 de la revue).
#
# Idempotence : après une signature réussie, le SHA256 (post-signature) de
# chaque fichier est AJOUTÉ à ce même manifeste. Un second `tauri build` (ou
# un changement d'identité) retrouve donc son propre résultat précédent
# comme valeur de confiance et ne tombe jamais en erreur d'intégrité sur un
# fichier qu'il a lui-même déjà signé — un script différent ne peut pas
# produire par hasard le même SHA256 (résistance aux préimages).
#
# Usage : bash scripts/sign-ollama.sh
#
# Variable d'environnement :
#   APPLE_SIGNING_IDENTITY   Identité Developer ID Application exacte
#                            (ex. "Developer ID Application: Nom (TEAMID)").
#                            Absente ou vide => no-op (build ad-hoc local).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RES_DIR="${ROOT}/src-tauri/resources/ollama"
BIN_DIR="${RES_DIR}/bin"
ENTITLEMENTS="${ROOT}/src-tauri/entitlements/ollama.plist"
KNOWN_GOOD="${RES_DIR}/KNOWN-GOOD-SHA256.txt"

IDENTITY="${APPLE_SIGNING_IDENTITY:-}"

if [[ -z "${IDENTITY}" ]]; then
  echo "sign-ollama.sh : APPLE_SIGNING_IDENTITY non défini — signature Ollama ignorée (build ad-hoc local inchangé)."
  exit 0
fi

if [[ ! -d "${BIN_DIR}" ]]; then
  echo "ERREUR sign-ollama.sh : ${BIN_DIR} introuvable. Lancez 'bash scripts/fetch-ollama.sh' avant 'tauri build'." >&2
  exit 1
fi

if [[ ! -f "${ENTITLEMENTS}" ]]; then
  echo "ERREUR sign-ollama.sh : fichier d'entitlements introuvable (${ENTITLEMENTS})." >&2
  exit 1
fi

if [[ ! -f "${KNOWN_GOOD}" ]]; then
  echo "ERREUR sign-ollama.sh : manifeste d'intégrité introuvable (${KNOWN_GOOD})." >&2
  echo "Relancez 'bash scripts/fetch-ollama.sh' (il écrit ce manifeste juste après vérification du SHA256 de l'archive)." >&2
  exit 1
fi

command -v codesign >/dev/null 2>&1 \
  || { echo "ERREUR sign-ollama.sh : codesign introuvable (Xcode Command Line Tools requis)." >&2; exit 1; }
command -v file >/dev/null 2>&1 \
  || { echo "ERREUR sign-ollama.sh : la commande 'file' est introuvable." >&2; exit 1; }
command -v shasum >/dev/null 2>&1 \
  || { echo "ERREUR sign-ollama.sh : shasum introuvable." >&2; exit 1; }

echo "sign-ollama.sh : inventaire des fichiers Mach-O sous ${BIN_DIR}…"

SIGNED_COUNT=0
while IFS= read -r -d '' f; do
  if file "$f" | grep -q "Mach-O"; then
    rel="./${f#"${BIN_DIR}"/}"
    current_hash="$(shasum -a 256 "$f" | awk '{print $1}')"
    known_line="${current_hash}  ${rel}"
    if ! grep -qxF "${known_line}" "${KNOWN_GOOD}"; then
      echo "ERREUR sign-ollama.sh : altération détectée sur ${rel}" >&2
      echo "  SHA256 actuel (${current_hash}) absent de ${KNOWN_GOOD}." >&2
      echo "  Ce fichier ne correspond ni à l'archive Ollama vérifiée par fetch-ollama.sh," >&2
      echo "  ni à une signature précédente produite par ce script. Refus de signer." >&2
      exit 1
    fi
    echo "  -> signature : src-tauri/resources/ollama/bin/${f#"${BIN_DIR}"/}"
    codesign --force \
      --options runtime \
      --timestamp \
      --entitlements "${ENTITLEMENTS}" \
      --sign "${IDENTITY}" \
      "$f"
    SIGNED_COUNT=$((SIGNED_COUNT + 1))
  fi
done < <(find "${BIN_DIR}" -type f -print0)

if [[ "${SIGNED_COUNT}" -eq 0 ]]; then
  echo "ERREUR sign-ollama.sh : aucun fichier Mach-O trouvé sous ${BIN_DIR} — ressource Ollama absente ou corrompue." >&2
  exit 1
fi

echo "sign-ollama.sh : vérification des ${SIGNED_COUNT} signature(s) (hardened runtime)…"
while IFS= read -r -d '' f; do
  if file "$f" | grep -q "Mach-O"; then
    codesign --verify --strict "$f" \
      || { echo "ERREUR sign-ollama.sh : signature invalide pour ${f#"${ROOT}/"}" >&2; exit 1; }
  fi
done < <(find "${BIN_DIR}" -type f -print0)

echo "sign-ollama.sh : mise à jour du manifeste d'intégrité avec les SHA256 post-signature (idempotence)…"
while IFS= read -r -d '' f; do
  if file "$f" | grep -q "Mach-O"; then
    rel="./${f#"${BIN_DIR}"/}"
    new_hash="$(shasum -a 256 "$f" | awk '{print $1}')"
    new_line="${new_hash}  ${rel}"
    grep -qxF "${new_line}" "${KNOWN_GOOD}" || echo "${new_line}" >> "${KNOWN_GOOD}"
  fi
done < <(find "${BIN_DIR}" -type f -print0)

echo "sign-ollama.sh : ${SIGNED_COUNT} fichier(s) Mach-O signé(s) avec succès (identité « ${IDENTITY} »)."
