#!/usr/bin/env bash
# LOT-32 (AC-081) — Contrôles rapides de la chaîne de publication, SANS build
# ni échange avec Apple ni vrai certificat :
#   1. syntaxe (bash -n) et shellcheck s'il est installé ;
#   2. notarize.sh refuse de démarrer sans APPLE_SIGNING_IDENTITY, et avec une
#      identité absente des trousseaux ;
#   3. release-local.sh refuse un client OAuth placeholder avant tout trousseau ;
#   4. échec provoqué (.p12 invalide) : le trousseau jetable créé est supprimé,
#      la liste des trousseaux de l'utilisateur est identique avant/après.
# Les données de test (faux .p12, faux notary.env) sont créées dans un dossier
# temporaire et ne contiennent aucun secret réel.
#
# Usage : bash scripts/test-release-chain.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d -t locamail-release-test)"
trap 'rm -rf "${TMP}"' EXIT
KEYCHAIN="${HOME}/Library/Keychains/locamail-release-tmp.keychain-db"
PASS=0

ok() { echo "PASS : $1"; PASS=$((PASS + 1)); }
ko() { echo "FAIL : $1" >&2; exit 1; }

# --- 1. Syntaxe ---------------------------------------------------------------
for f in notarize.sh release-local.sh build-dmg.sh test-release-chain.sh; do
  bash -n "${ROOT}/scripts/${f}" || ko "bash -n ${f}"
done
ok "bash -n sur notarize.sh, release-local.sh, build-dmg.sh, test-release-chain.sh"
if command -v shellcheck >/dev/null 2>&1; then
  shellcheck "${ROOT}/scripts/notarize.sh" "${ROOT}/scripts/release-local.sh" || ko "shellcheck"
  ok "shellcheck"
else
  echo "SKIP : shellcheck non installé"
fi

# --- 2. notarize.sh exige l'identité -------------------------------------------
# Toutes les autres variables sont fournies : seule l'identité manque.
echo "fake-key" > "${TMP}/AuthKey.p8"
OUT="$(env -i PATH="${PATH}" HOME="${HOME}" \
  APPLE_API_KEY_ID=TESTKEYID APPLE_API_ISSUER=test-issuer APPLE_API_KEY_PATH="${TMP}/AuthKey.p8" \
  bash "${ROOT}/scripts/notarize.sh" 2>&1)" && ko "notarize.sh a démarré sans APPLE_SIGNING_IDENTITY"
echo "${OUT}" | grep -q 'APPLE_SIGNING_IDENTITY manquant' || ko "message de refus sans identité absent : ${OUT}"
ok "notarize.sh refuse de démarrer sans APPLE_SIGNING_IDENTITY"

OUT="$(env -i PATH="${PATH}" HOME="${HOME}" \
  APPLE_SIGNING_IDENTITY="Developer ID Application: Test Inexistant (TEST000000)" \
  APPLE_API_KEY_ID=TESTKEYID APPLE_API_ISSUER=test-issuer APPLE_API_KEY_PATH="${TMP}/AuthKey.p8" \
  bash "${ROOT}/scripts/notarize.sh" 2>&1)" && ko "notarize.sh a démarré avec une identité inexistante"
echo "${OUT}" | grep -q 'introuvable parmi les identités' || ko "message d'identité introuvable absent : ${OUT}"
ok "notarize.sh refuse une identité absente des trousseaux (avant toute soumission)"

# --- 3 et 4. release-local.sh avec un dossier de signature factice -------------
FAKE="${TMP}/signing"
mkdir -p "${FAKE}"
echo "not a pkcs12 file" > "${FAKE}/developer-id-application.p12"
echo "dummy-password" > "${FAKE}/developer-id-application.p12.pass"
cat > "${FAKE}/notary.env" <<EOF
APPLE_SIGNING_IDENTITY="Developer ID Application: Test Inexistant (TEST000000)"
APPLE_API_KEY_ID=TESTKEYID
APPLE_API_ISSUER=test-issuer
APPLE_API_KEY_PATH=${TMP}/AuthKey.p8
EOF

snapshot() { security list-keychains -d user; echo "default: $(security default-keychain -d user)"; }
BEFORE="$(snapshot)"

# 3. client OAuth placeholder : refusé avant la création du trousseau.
printf 'LOCAMAIL_OAUTH_CLIENT_ID=TODO-LOT-V2-02.apps.googleusercontent.com\nLOCAMAIL_OAUTH_CLIENT_SECRET=TODO-LOT-V2-02-not-a-real-secret\n' > "${TMP}/placeholder.env"
OUT="$(LOCAMAIL_SIGNING_DIR="${FAKE}" LOCAMAIL_ENV_FILE="${TMP}/placeholder.env" \
  bash "${ROOT}/scripts/release-local.sh" --dry-run 2>&1)" && ko "release-local.sh a accepté un client OAuth placeholder"
echo "${OUT}" | grep -q 'placeholder de développement' || ko "message placeholder absent : ${OUT}"
[[ ! -e "${KEYCHAIN}" ]] || ko "un trousseau a été créé avant le contrôle OAuth"
ok "release-local.sh refuse le client OAuth placeholder avant tout trousseau"

# 4. échec provoqué APRÈS la création du trousseau : .p12 invalide.
printf 'LOCAMAIL_OAUTH_CLIENT_ID=test-client.apps.googleusercontent.com\nLOCAMAIL_OAUTH_CLIENT_SECRET=test-secret-value\n' > "${TMP}/test.env"
OUT="$(LOCAMAIL_SIGNING_DIR="${FAKE}" LOCAMAIL_ENV_FILE="${TMP}/test.env" \
  bash "${ROOT}/scripts/release-local.sh" --dry-run 2>&1)" && ko "release-local.sh a réussi avec un .p12 invalide"
echo "${OUT}"
echo "${OUT}" | grep -q 'import du .p12 dans le trousseau jetable refusé' || ko "l'échec attendu (import) n'a pas eu lieu"
echo "${OUT}" | grep -q 'trousseau jetable retiré de la liste et supprimé' || ko "le nettoyage n'a pas été exécuté"
[[ ! -e "${KEYCHAIN}" ]] || ko "le trousseau jetable subsiste après l'échec"
AFTER="$(snapshot)"
[[ "${BEFORE}" == "${AFTER}" ]] || ko "la liste des trousseaux a changé : avant=${BEFORE} après=${AFTER}"
ok "échec provoqué : trousseau jetable supprimé, liste des trousseaux identique"

# Argument inconnu : code 2, aucun effet.
set +e
bash "${ROOT}/scripts/release-local.sh" --publish >/dev/null 2>&1
RC=$?
set -e
[[ "${RC}" -eq 2 ]] || ko "argument inconnu : code ${RC} au lieu de 2"
ok "release-local.sh refuse un argument inconnu (code 2)"

echo "Trousseaux de l'utilisateur (identiques avant et après) :"
echo "${AFTER}"
echo "RÉSULTAT : ${PASS} contrôles passés"
