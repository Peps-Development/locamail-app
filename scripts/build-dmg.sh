#!/usr/bin/env bash
# LOT-V2-17 (correctif finding H-01) — Construit un .dmg à partir d'un .app
# DÉJÀ existant sur disque (signé, et idéalement déjà notarisé/staplé), sans
# jamais passer par le bundler dmg de Tauri.
#
# Pourquoi ne pas utiliser `tauri bundle --bundles dmg` : vérifié
# empiriquement pendant cette correction — cette commande RECONSTRUIT et
# RE-SIGNE l'.app depuis le binaire compilé + les ressources à chaque appel
# (elle réexécute aussi `beforeBundleCommand`, donc `sign-ollama.sh`), même
# si un .app signé existe déjà au même endroit. Un fichier marqueur déposé
# dans Contents/Resources/ de l'.app ne survit PAS à `tauri bundle --bundles
# dmg` : la preuve que l'.app interne au DMG n'est jamais celui qu'on vient
# de stapler, mais une copie fraîchement reconstruite — exactement le bug
# relevé en revue (H-01). On construit donc le .dmg nous-mêmes avec
# `hdiutil`, directement à partir du .app déjà staplé sur disque, pour
# garantir que c'est OCTET POUR OCTET le même .app (ticket de notarisation
# inclus) qui se retrouve dans le conteneur distribué.
#
# Usage :
#   bash scripts/build-dmg.sh <chemin/vers/App.app> <chemin/sortie/App.dmg> [NomDuVolume]
set -euo pipefail

fail() {
  echo "ERREUR build-dmg.sh : $1" >&2
  exit 1
}

APP_PATH="${1:-}"
DMG_PATH="${2:-}"
VOLUME_NAME="${3:-$(basename "${APP_PATH:-app}" .app)}"

[[ -n "${APP_PATH}" && -d "${APP_PATH}" ]] || fail "chemin d'app manquant ou introuvable : '${APP_PATH:-}'."
[[ -n "${DMG_PATH}" ]] || fail "chemin de sortie du .dmg manquant."
command -v hdiutil >/dev/null 2>&1 || fail "hdiutil introuvable (outil macOS standard, devrait toujours être présent)."

mkdir -p "$(dirname "${DMG_PATH}")"
rm -f "${DMG_PATH}"

STAGING="$(mktemp -d -t locamail-dmg-staging)"
trap 'rm -rf "${STAGING}"' EXIT

echo "build-dmg.sh : copie de $(basename "${APP_PATH}") (octet pour octet, ditto) dans le dossier de montage…"
ditto "${APP_PATH}" "${STAGING}/$(basename "${APP_PATH}")"

echo "build-dmg.sh : création du lien symbolique Applications (installation par glisser-déposer)…"
ln -s /Applications "${STAGING}/Applications"

echo "build-dmg.sh : création du disque image (${VOLUME_NAME})…"
hdiutil create \
  -volname "${VOLUME_NAME}" \
  -srcfolder "${STAGING}" \
  -fs HFS+ \
  -format UDZO \
  -ov \
  "${DMG_PATH}"

[[ -f "${DMG_PATH}" ]] || fail "le .dmg n'a pas été créé (${DMG_PATH})."
echo "build-dmg.sh : ${DMG_PATH} créé."
