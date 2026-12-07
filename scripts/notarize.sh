#!/usr/bin/env bash
# LOT-V2-17 — Notarisation Apple (notarytool) + stapling + vérifications
# (REQ-032, AC-V2-045/046).
#
# N'est JAMAIS appelé automatiquement par `tauri build` (ni par
# scripts/sign-ollama.sh) : c'est un script SÉPARÉ, lancé explicitement
# après un `tauri build --bundles app` réussi (voir .github/workflows/release.yml).
#
# Pourquoi séparé de `tauri build` : tauri-bundler sait notariser
# automatiquement lui-même si les variables APPLE_ID/APPLE_PASSWORD ou
# APPLE_API_KEY/APPLE_API_ISSUER/APPLE_API_KEY_PATH sont présentes DANS
# L'ENVIRONNEMENT au moment du build. Pour garder un contrôle explicite
# (vérification de version Ollama, construction + staple du .dmg APRÈS
# celui de l'.app, spctl/codesign de contrôle) et éviter une notarisation
# en double/concurrente, le pipeline de release n'exporte les variables de
# notarisation QUE pour l'étape qui appelle ce script — jamais pendant
# l'étape `tauri build` elle-même.
#
# Ordre de signature/notarisation (correctif finding H-01 de la revue) :
#   1. `tauri build --bundles app` (en amont, PAS ce script) produit et
#      signe UNIQUEMENT l'.app (pas de .dmg à ce stade).
#   2. Ce script soumet l'.app à notarytool, attend, puis STAPLE l'.app.
#   3. Ce script construit ENSUITE le .dmg via scripts/build-dmg.sh, à
#      partir de cet .app DÉJÀ staplé (copie octet pour octet, jamais via
#      `tauri bundle --bundles dmg`, qui reconstruit et re-signe l'.app à
#      chaque appel — vérifié empiriquement, voir build-dmg.sh).
#   4. Ce script soumet le .dmg ainsi construit à notarytool, attend, puis
#      STAPLE le .dmg.
# Résultat : l'.app À L'INTÉRIEUR du .dmg distribué porte bien son propre
# ticket de notarisation stapled (vérifié en fin de script par
# `xcrun stapler validate` sur l'.app extrait du .dmg final — pas
# seulement sur la copie autonome).
#
# Signature du .dmg (LOT-32, avenant D-026, correctif du défaut constaté en
# D-025) : le .dmg que construit build-dmg.sh n'est PAS signé ; sans
# signature propre, le contrôle final `spctl -t open --context
# context:primary-signature` répond « no usable signature ». Ce script signe
# donc le .dmg avec l'identité Developer ID (APPLE_SIGNING_IDENTITY,
# horodatage) AVANT de le soumettre, et refuse de démarrer sans elle.
#
# Usage :
#   bash scripts/notarize.sh [--dry-run] [chemin/vers/App.app] [chemin/sortie/App.dmg]
#   --dry-run : fait tout SAUF les échanges avec Apple (aucun `notarytool
#               submit`, aucun `stapler staple`) et les contrôles qui
#               supposent une notarisation (spctl, stapler validate) : prouve
#               la chaîne (version Ollama, construction et signature du .dmg,
#               codesign --verify) sans rien envoyer.
# Sans arguments, recherche automatiquement le premier .app sous
# src-tauri/target/*/release/bundle/macos/, et place le .dmg produit dans
# le dossier bundle/dmg/ correspondant.
#
# Variables d'environnement requises :
#   APPLE_SIGNING_IDENTITY  Identité de signature exacte, par ex.
#                        "Developer ID Application: Nom (TEAMID)" ; doit être
#                        présente dans un trousseau de la liste de recherche
#                        (en local : le trousseau jetable de release-local.sh ;
#                        en CI : le trousseau CI déverrouillé).
#   APPLE_API_KEY_ID     Key ID de la clé API App Store Connect (notarytool).
#   APPLE_API_ISSUER     Issuer ID associé à cette clé API.
#   APPLE_API_KEY_PATH   Chemin local vers la clé privée .p8.
#     — ou, en CI (pas de fichier local) : APPLE_API_KEY, contenu du .p8
#       encodé en base64 ; décodé dans un fichier temporaire supprimé en
#       fin de script.
#
# Si une seule de ces variables manque, le script échoue IMMÉDIATEMENT
# avec un message en français explicite (jamais de soumission partielle).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

fail() {
  echo "ERREUR notarize.sh : $1" >&2
  exit 1
}

DRY_RUN=0
POSITIONAL=()
for arg in "$@"; do
  case "${arg}" in
    --dry-run) DRY_RUN=1 ;;
    *) POSITIONAL+=("${arg}") ;;
  esac
done
if [[ ${#POSITIONAL[@]} -gt 0 ]]; then set -- "${POSITIONAL[@]}"; else set --; fi

command -v xcrun >/dev/null 2>&1 \
  || fail "xcrun introuvable (Xcode Command Line Tools requis)."
command -v ditto >/dev/null 2>&1 \
  || fail "ditto introuvable (outil macOS standard, devrait toujours être présent)."

# --- Répertoire temporaire (clé décodée + zip de soumission) ----------------
TMP_DIR="$(mktemp -d -t locamail-notarize)"
trap 'rm -rf "${TMP_DIR}"' EXIT

# --- Identité de signature (signature du .dmg, D-026) -----------------------
# Vérifiée AVANT toute étape coûteuse : un .dmg non signé échouerait au
# contrôle final spctl, après deux soumissions à Apple.
: "${APPLE_SIGNING_IDENTITY:=}"
[[ -n "${APPLE_SIGNING_IDENTITY}" ]] \
  || fail "APPLE_SIGNING_IDENTITY manquant — identité « Developer ID Application: Nom (TEAMID) » requise pour signer le .dmg avant sa soumission (sans signature, spctl répond « no usable signature »). Voir scripts/release-local.sh (local) ou .github/workflows/release.yml (CI)."
command -v security >/dev/null 2>&1 \
  || fail "security introuvable (outil macOS standard, devrait toujours être présent)."
security find-identity -v -p codesigning 2>/dev/null | grep -qF -- "\"${APPLE_SIGNING_IDENTITY}\"" \
  || fail "L'identité « ${APPLE_SIGNING_IDENTITY} » est introuvable parmi les identités de signature valides des trousseaux de la liste de recherche (trousseau verrouillé, certificat non importé, ou identité ad-hoc « - » non acceptée par Apple)."

# --- Identifiants Apple (notarytool, authentification par clé API) ---------
: "${APPLE_API_KEY_ID:=}"
: "${APPLE_API_ISSUER:=}"
: "${APPLE_API_KEY_PATH:=}"
: "${APPLE_API_KEY:=}"

[[ -n "${APPLE_API_KEY_ID}" ]] \
  || fail "APPLE_API_KEY_ID manquant — Key ID de la clé API App Store Connect requis pour notarytool. Voir outputs/lots-v2/LOT-V2-17/HANDOFF.md (checklist enrôlement Apple)."
[[ -n "${APPLE_API_ISSUER}" ]] \
  || fail "APPLE_API_ISSUER manquant — Issuer ID requis pour notarytool. Voir outputs/lots-v2/LOT-V2-17/HANDOFF.md (checklist enrôlement Apple)."

if [[ -n "${APPLE_API_KEY_PATH}" ]]; then
  [[ -f "${APPLE_API_KEY_PATH}" ]] || fail "APPLE_API_KEY_PATH (${APPLE_API_KEY_PATH}) introuvable."
  KEY_PATH="${APPLE_API_KEY_PATH}"
elif [[ -n "${APPLE_API_KEY}" ]]; then
  KEY_PATH="${TMP_DIR}/AuthKey.p8"
  printf '%s' "${APPLE_API_KEY}" | base64 -D > "${KEY_PATH}" 2>/dev/null \
    || fail "Impossible de décoder APPLE_API_KEY (base64 invalide)."
else
  fail "Ni APPLE_API_KEY_PATH ni APPLE_API_KEY ne sont définis — impossible d'authentifier notarytool. Voir outputs/lots-v2/LOT-V2-17/HANDOFF.md (checklist enrôlement Apple : clé API App Store Connect)."
fi

NOTARY_AUTH=(--key "${KEY_PATH}" --key-id "${APPLE_API_KEY_ID}" --issuer "${APPLE_API_ISSUER}")
# L-01 : jamais imprimer NOTARY_AUTH en entier (contient le CHEMIN de la clé
# privée) dans un message visible en logs CI — seuls key-id/issuer, qui sont
# de simples identifiants de compte, pas un secret exploitable isolément.
NOTARY_AUTH_SAFE_DISPLAY="--key-id ${APPLE_API_KEY_ID} --issuer ${APPLE_API_ISSUER}"

# --- Localisation de l'app produite par `tauri build --bundles app` --------
APP_PATH="${1:-}"
DMG_PATH="${2:-}"

if [[ -z "${APP_PATH}" ]]; then
  APP_PATH="$(find "${ROOT}/src-tauri/target" -type d -path '*/release/bundle/macos/*.app' 2>/dev/null | head -n1)"
fi
[[ -n "${APP_PATH}" && -d "${APP_PATH}" ]] \
  || fail "Bundle .app introuvable (lancez d'abord 'npx tauri build --bundles app'). Reçu : '${APP_PATH:-aucun}'."

if [[ -z "${DMG_PATH}" ]]; then
  BUNDLE_DIR="$(dirname "$(dirname "${APP_PATH}")")"
  DMG_PATH="${BUNDLE_DIR}/dmg/$(basename "${APP_PATH}" .app).dmg"
fi

if [[ "${DRY_RUN}" -eq 1 ]]; then
  echo "notarize.sh : MODE --dry-run — aucune soumission à Apple, aucun stapling."
fi
echo "notarize.sh : app = ${APP_PATH}"
echo "notarize.sh : dmg (à construire après stapling de l'app) = ${DMG_PATH}"

# --- Vérification de VERSION Ollama embarquée (PAS un contrôle d'intégrité
# cryptographique — celui-ci est fait PLUS TÔT dans le pipeline, par
# scripts/sign-ollama.sh, via le manifeste SHA256 par fichier
# resources/ollama/KNOWN-GOOD-SHA256.txt, avant même que ces binaires ne
# soient signés. Ce que ce script vérifie ICI est seulement une cohérence
# de libellé de version entre le bundle final et scripts/fetch-ollama.sh —
# un garde-fou de régression, pas une preuve cryptographique de contenu.
# Voir revue code-review M-02/M-03.) ------------------------------------
FETCH_SCRIPT="${ROOT}/scripts/fetch-ollama.sh"
[[ -f "${FETCH_SCRIPT}" ]] || fail "${FETCH_SCRIPT} introuvable."

PINNED_VERSION="$(grep -m1 '^OLLAMA_VERSION=' "${FETCH_SCRIPT}" | cut -d'"' -f2)"
[[ -n "${PINNED_VERSION}" ]] \
  || fail "Impossible de lire OLLAMA_VERSION dans ${FETCH_SCRIPT}."

STAMP="${APP_PATH}/Contents/Resources/ollama/bin/.version"
[[ -f "${STAMP}" ]] \
  || fail "Horodatage de version Ollama introuvable dans le bundle (${STAMP}) — le binaire embarqué n'a pas été installé via scripts/fetch-ollama.sh."
BUNDLED_VERSION="$(cat "${STAMP}")"
[[ "${BUNDLED_VERSION}" == "${PINNED_VERSION}" ]] \
  || fail "Version Ollama embarquée (${BUNDLED_VERSION}) != version figée dans fetch-ollama.sh (${PINNED_VERSION}) — build incohérent, refus de notariser."

echo "notarize.sh : vérification de version Ollama OK (${BUNDLED_VERSION} = version figée dans fetch-ollama.sh)."
echo "notarize.sh : NOTE — ceci est un contrôle de VERSION (libellé), pas d'intégrité cryptographique du contenu ; l'intégrité par SHA256 est vérifiée plus tôt par scripts/sign-ollama.sh (manifeste KNOWN-GOOD-SHA256.txt), avant la signature."

# === Étape 1 : notariser + stapler l'.APP (avant toute construction de dmg) =
if [[ "${DRY_RUN}" -eq 1 ]]; then
  echo "notarize.sh : [dry-run] soumission et stapling de l'app OMIS."
else
  echo "notarize.sh : archivage de l'app pour soumission (ditto)…"
  APP_ZIP="${TMP_DIR}/$(basename "${APP_PATH}").zip"
  ditto -c -k --keepParent "${APP_PATH}" "${APP_ZIP}"

  echo "notarize.sh : soumission de l'app à notarytool (--wait)…"
  xcrun notarytool submit "${APP_ZIP}" "${NOTARY_AUTH[@]}" --wait \
    || fail "notarytool a rejeté l'app. Consultez le détail avec : xcrun notarytool log <submission-id> ${NOTARY_AUTH_SAFE_DISPLAY}"

  echo "notarize.sh : stapling du ticket sur l'app…"
  xcrun stapler staple "${APP_PATH}" \
    || fail "Échec du stapling sur ${APP_PATH}."
fi

# === Étape 2 : construire le .dmg à partir de l'app DÉSORMAIS staplée ======
echo "notarize.sh : construction du .dmg à partir de l'app staplée (scripts/build-dmg.sh)…"
bash "${ROOT}/scripts/build-dmg.sh" "${APP_PATH}" "${DMG_PATH}" "LocaMail" \
  || fail "Échec de la construction du .dmg."

# === Étape 3 : SIGNER le .dmg (D-026) ======================================
# Le .dmg construit par build-dmg.sh n'est pas signé : on le signe avec
# l'identité Developer ID, horodatage Apple inclus, AVANT de le soumettre.
# Signer le .dmg ne touche pas l'app qu'il contient (le conteneur est signé,
# pas son contenu).
echo "notarize.sh : signature du .dmg (Developer ID, horodatage)…"
codesign --force --timestamp -s "${APPLE_SIGNING_IDENTITY}" "${DMG_PATH}" \
  || fail "Échec de la signature du .dmg ${DMG_PATH}."
codesign --verify --verbose=2 "${DMG_PATH}" \
  || fail "codesign --verify a échoué sur le .dmg signé ${DMG_PATH}."
codesign -dv --verbose=4 "${DMG_PATH}" 2>&1 | grep -E '^(Authority|Timestamp|Identifier|Format)' || true

# === Étape 4 : notariser + stapler le .DMG ==================================
if [[ "${DRY_RUN}" -eq 1 ]]; then
  echo "notarize.sh : [dry-run] soumission et stapling du .dmg OMIS."
else
  echo "notarize.sh : soumission du .dmg à notarytool (--wait)…"
  xcrun notarytool submit "${DMG_PATH}" "${NOTARY_AUTH[@]}" --wait \
    || fail "notarytool a rejeté le .dmg. Consultez le détail avec : xcrun notarytool log <submission-id> ${NOTARY_AUTH_SAFE_DISPLAY}"

  echo "notarize.sh : stapling du ticket sur le .dmg…"
  xcrun stapler staple "${DMG_PATH}" \
    || fail "Échec du stapling sur ${DMG_PATH}."
fi

# --- Vérifications finales (AC-V2-045 / AC-V2-046) --------------------------
echo "notarize.sh : vérification codesign (app autonome, --deep --strict)…"
codesign --verify --deep --strict --verbose=2 "${APP_PATH}" \
  || fail "codesign --verify a échoué sur ${APP_PATH}."

if [[ "${DRY_RUN}" -eq 1 ]]; then
  echo "notarize.sh : OK [dry-run] — chaîne prouvée jusqu'au .dmg signé et vérifié (codesign) ; RIEN n'a été envoyé à Apple, les contrôles spctl et stapler (qui supposent une notarisation) sont omis."
  exit 0
fi

echo "notarize.sh : vérification Gatekeeper (spctl, app autonome)…"
spctl -a -vv "${APP_PATH}" \
  || fail "spctl a refusé ${APP_PATH} — Gatekeeper bloquerait le lancement, contournement manuel nécessaire (AC-V2-046 non satisfait)."

echo "notarize.sh : vérification Gatekeeper (spctl, dmg)…"
spctl -a -t open --context context:primary-signature -v "${DMG_PATH}" \
  || fail "spctl a refusé ${DMG_PATH} — Gatekeeper bloquerait l'ouverture du disque téléchargé."

# Preuve H-01 : valider le ticket stapler sur l'app EXTRAITE DU DMG FINAL,
# pas seulement sur la copie autonome — c'est précisément le check suggéré
# par la revue pour détecter un .dmg dont l'app interne ne serait pas
# staplée.
echo "notarize.sh : validation du stapling sur l'app À L'INTÉRIEUR du .dmg final (pas seulement la copie autonome)…"
DMG_MOUNT="$(mktemp -d -t locamail-dmg-check)"
hdiutil attach "${DMG_PATH}" -nobrowse -readonly -mountpoint "${DMG_MOUNT}" >/dev/null \
  || fail "Impossible de monter ${DMG_PATH} pour vérification."
INNER_APP="${DMG_MOUNT}/$(basename "${APP_PATH}")"
STAPLE_OK=0
xcrun stapler validate "${INNER_APP}" || STAPLE_OK=1
hdiutil detach "${DMG_MOUNT}" >/dev/null 2>&1 || true
rmdir "${DMG_MOUNT}" 2>/dev/null || true
[[ "${STAPLE_OK}" -eq 0 ]] \
  || fail "Le ticket de notarisation n'est PAS staplé sur l'app à l'intérieur du .dmg final (AC-V2-046 non satisfait) : ${INNER_APP}"

echo "notarize.sh : OK — app et dmg notarisés, staplés (y compris l'app interne au dmg), vérifiés (codesign + spctl + stapler validate)."
