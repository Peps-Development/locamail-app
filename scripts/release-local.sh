#!/usr/bin/env bash
# LOT-32 (avenant D-026, REQ-032, AC-081) — Chaîne de publication LOCALE :
# build signé Developer ID, notarisation, .dmg signé + agrafé, SHA-256.
# C'est la procédure qui a réussi le 2026-12-07 (D-025), devenue un script.
#
# Usage :
#   bash scripts/release-local.sh [--dry-run]
#   --dry-run : fait tout SAUF les échanges avec Apple (aucun `notarytool
#               submit`, aucun `stapler staple`) : build signé, .dmg
#               construit puis signé, `codesign --verify` ; le .dmg est écrit
#               dans dist/LocaMail-dry-run.dmg (non notarisé, à ne pas
#               distribuer).
#
# Ce que le script lit (rien n'est copié dans le dépôt) :
#   $LOCAMAIL_SIGNING_DIR (défaut ~/.config/locamail-signing) :
#     developer-id-application.p12        certificat + clé privée Developer ID
#     developer-id-application.p12.pass   mot de passe du .p12
#     notary.env                          APPLE_SIGNING_IDENTITY,
#                                         APPLE_API_KEY_ID, APPLE_API_ISSUER,
#                                         APPLE_API_KEY_PATH (chemin du .p8)
#   $LOCAMAIL_ENV_FILE (défaut : .env à la racine du projet) :
#     LOCAMAIL_OAUTH_CLIENT_ID / LOCAMAIL_OAUTH_CLIENT_SECRET : client OAuth
#     figé dans le binaire par src-tauri/build.rs (jamais le placeholder).
#
# Garanties :
#   - Le certificat est importé dans un trousseau JETABLE (mot de passe
#     aléatoire), JAMAIS dans le Trousseau de session (login.keychain-db).
#     Il reste déverrouillé pendant toute la chaîne (la signature du .dmg
#     arrive après le build). À la sortie — succès, échec ou interruption —
#     la liste de recherche des trousseaux est restaurée à l'identique et le
#     trousseau jetable est supprimé (trap EXIT).
#   - Les variables de notarisation ne sont exportées QUE vers notarize.sh,
#     jamais pendant `tauri build` (voir l'en-tête de notarize.sh).
#   - Aucun secret n'est affiché : pas de `set -x`, ni mot de passe, ni
#     chemin de clé .p8, ni valeur du client OAuth dans la sortie.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SIGNING_DIR="${LOCAMAIL_SIGNING_DIR:-${HOME}/.config/locamail-signing}"
ENV_FILE="${LOCAMAIL_ENV_FILE:-${ROOT}/.env}"
P12="${SIGNING_DIR}/developer-id-application.p12"
P12_PASS_FILE="${SIGNING_DIR}/developer-id-application.p12.pass"
NOTARY_ENV="${SIGNING_DIR}/notary.env"
KEYCHAIN="${HOME}/Library/Keychains/locamail-release-tmp.keychain-db"
APP_PATH="${ROOT}/src-tauri/target/release/bundle/macos/LocaMail.app"

DRY_RUN=0
case "${1:-}" in
  "") ;;
  --dry-run) DRY_RUN=1 ;;
  -h | --help)
    sed -n '2,/^set -euo/p' "${BASH_SOURCE[0]}" | sed '$d' | sed 's/^# \{0,1\}//'
    exit 0
    ;;
  *)
    echo "ERREUR release-local.sh : argument inconnu « $1 » (seul --dry-run existe)." >&2
    exit 2
    ;;
esac
[[ $# -le 1 ]] || { echo "ERREUR release-local.sh : trop d'arguments." >&2; exit 2; }

if [[ "${DRY_RUN}" -eq 1 ]]; then
  DMG_PATH="${ROOT}/dist/LocaMail-dry-run.dmg"
else
  DMG_PATH="${ROOT}/dist/LocaMail.dmg"
fi

log() { echo "release-local.sh : $*"; }
fail() {
  echo "ERREUR release-local.sh : $1" >&2
  exit 1
}

# --- 1. Contrôles préalables (avant tout trousseau) -------------------------
[[ "$(uname -s)" == "Darwin" ]] || fail "macOS requis."
for tool in security codesign openssl npx xcrun shasum hdiutil; do
  command -v "${tool}" >/dev/null 2>&1 || fail "${tool} introuvable."
done
[[ -f "${P12}" ]] || fail "certificat .p12 introuvable dans ${SIGNING_DIR} (developer-id-application.p12)."
[[ -f "${P12_PASS_FILE}" ]] || fail "mot de passe du .p12 introuvable dans ${SIGNING_DIR} (developer-id-application.p12.pass)."
[[ -f "${NOTARY_ENV}" ]] || fail "notary.env introuvable dans ${SIGNING_DIR}."
[[ -f "${ENV_FILE}" ]] || fail "fichier d'environnement OAuth introuvable (${ENV_FILE}) ; définir LOCAMAIL_ENV_FILE."

# Lit UNE variable d'un fichier KEY=VALUE sans le sourcer (le reste du fichier
# n'entre jamais dans l'environnement). Retire « export », espaces, guillemets
# et un éventuel commentaire en fin de ligne.
read_var() {
  local file="$1" key="$2" line value
  line="$(grep -E "^[[:space:]]*(export[[:space:]]+)?${key}[[:space:]]*=" "${file}" | tail -n1 || true)"
  value="${line#*=}"
  value="${value#"${value%%[![:space:]]*}"}"
  case "${value}" in
    \"*) value="${value#\"}"; value="${value%%\"*}" ;;
    \'*) value="${value#\'}"; value="${value%%\'*}" ;;
    *) value="${value%%[[:space:]]#*}"; value="${value%"${value##*[![:space:]]}"}" ;;
  esac
  printf '%s' "${value}"
}

# Identité de signature : lue dans notary.env par un sous-shell, pour ne pas
# faire entrer les variables de notarisation dans l'environnement du build.
APPLE_SIGNING_IDENTITY="$(
  # shellcheck disable=SC1090
  . "${NOTARY_ENV}" >/dev/null 2>&1
  printf '%s' "${APPLE_SIGNING_IDENTITY:-}"
)"
[[ -n "${APPLE_SIGNING_IDENTITY}" ]] || fail "APPLE_SIGNING_IDENTITY absent de notary.env."

OAUTH_ID="$(read_var "${ENV_FILE}" LOCAMAIL_OAUTH_CLIENT_ID)"
OAUTH_SECRET="$(read_var "${ENV_FILE}" LOCAMAIL_OAUTH_CLIENT_SECRET)"
# Contrôle du client OAuth : jamais le placeholder de build.rs, jamais vide.
if [[ -z "${OAUTH_ID}" || -z "${OAUTH_SECRET}" ]]; then
  fail "LOCAMAIL_OAUTH_CLIENT_ID et/ou LOCAMAIL_OAUTH_CLIENT_SECRET absents ou vides dans ${ENV_FILE}."
fi
case "${OAUTH_ID}" in
  TODO-* | *TODO-LOT-V2-02*) fail "LOCAMAIL_OAUTH_CLIENT_ID est le placeholder de développement : un build publié ne doit pas le contenir." ;;
esac
case "${OAUTH_SECRET}" in
  TODO-* | *not-a-real-secret*) fail "LOCAMAIL_OAUTH_CLIENT_SECRET est le placeholder de développement : un build publié ne doit pas le contenir." ;;
esac
log "client OAuth présent et différent du placeholder (valeurs non affichées)."

# --- 2. Trousseau jetable ----------------------------------------------------
# Liste de recherche d'origine, une entrée par ligne, sans guillemets.
ORIG_LIST=()
while IFS= read -r line; do
  line="${line#"${line%%[![:space:]]*}"}"
  line="${line%\"}"
  line="${line#\"}"
  [[ -n "${line}" ]] && ORIG_LIST+=("${line}")
done < <(security list-keychains -d user)
[[ ${#ORIG_LIST[@]} -gt 0 ]] || fail "liste des trousseaux de l'utilisateur illisible ou vide : abandon (elle ne serait pas restaurable)."

KEYCHAIN_CREATED=0
cleanup() {
  local rc=$?
  trap - EXIT
  if [[ "${KEYCHAIN_CREATED}" -eq 1 ]]; then
    security list-keychains -d user -s "${ORIG_LIST[@]}" || true
    security delete-keychain "${KEYCHAIN}" >/dev/null 2>&1 || true
    log "trousseau jetable retiré de la liste et supprimé."
  fi
  exit "${rc}"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# Reste éventuel d'une exécution tuée net (SIGKILL) : on le retire d'abord.
security delete-keychain "${KEYCHAIN}" >/dev/null 2>&1 || true

KEYCHAIN_PASSWORD="$(openssl rand -hex 24)"
KEYCHAIN_CREATED=1
security create-keychain -p "${KEYCHAIN_PASSWORD}" "${KEYCHAIN}"
# Verrouillage différé de 4 h : la chaîne (build puis signature du .dmg) doit
# rester déverrouillée de bout en bout.
security set-keychain-settings -lut 14400 "${KEYCHAIN}"
security unlock-keychain -p "${KEYCHAIN_PASSWORD}" "${KEYCHAIN}"
# Le mot de passe du .p12 est lu d'un fichier, jamais affiché.
security import "${P12}" -k "${KEYCHAIN}" -P "$(cat "${P12_PASS_FILE}")" -T /usr/bin/codesign -A >/dev/null \
  || fail "import du .p12 dans le trousseau jetable refusé (fichier ou mot de passe invalide)."
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "${KEYCHAIN_PASSWORD}" "${KEYCHAIN}" >/dev/null
security list-keychains -d user -s "${KEYCHAIN}" "${ORIG_LIST[@]}"
security find-identity -v -p codesigning "${KEYCHAIN}" | grep -qF -- "\"${APPLE_SIGNING_IDENTITY}\"" \
  || fail "l'identité de notary.env n'est pas dans le .p12 importé."
log "identité Developer ID disponible dans le trousseau jetable (liste de recherche restaurée à la sortie)."

# --- 3. Ollama figé, puis build signé de l'app seule ------------------------
(cd "${ROOT}" && bash scripts/fetch-ollama.sh)
[[ -d "${ROOT}/node_modules" ]] || fail "node_modules absent : lancer « npm ci » d'abord."

rm -rf "${APP_PATH}"
log "build signé (tauri build --bundles app), sans variable de notarisation…"
(
  cd "${ROOT}"
  # Aucune variable de notarisation ne doit atteindre tauri-bundler (il
  # notariserait lui-même, en double) : on retire tout ce qui pourrait venir
  # de l'environnement de l'appelant.
  # Le client OAuth passe par l'environnement du sous-shell (export), pas par
  # la ligne de commande, où `ps` le montrerait.
  export APPLE_SIGNING_IDENTITY
  export LOCAMAIL_OAUTH_CLIENT_ID="${OAUTH_ID}"
  export LOCAMAIL_OAUTH_CLIENT_SECRET="${OAUTH_SECRET}"
  env -u APPLE_ID -u APPLE_PASSWORD -u APPLE_TEAM_ID \
    -u APPLE_API_KEY -u APPLE_API_KEY_ID -u APPLE_API_ISSUER -u APPLE_API_KEY_PATH \
    -u APPLE_CERTIFICATE -u APPLE_CERTIFICATE_PASSWORD \
    npx tauri build --bundles app
)
[[ -d "${APP_PATH}" ]] || fail "bundle .app introuvable après le build."

# Le client OAuth réel est bien dans le binaire, pas le placeholder.
APP_BIN="${APP_PATH}/Contents/MacOS/locamail"
[[ -f "${APP_BIN}" ]] || APP_BIN="$(find "${APP_PATH}/Contents/MacOS" -type f | head -n1)"
# (Le préfixe « TODO-LOT-V2-02 » seul figure légitimement dans le binaire : c'est
# la constante du détecteur de placeholder de client_config.rs. On cherche donc
# les valeurs complètes du placeholder, et on exige la présence du vrai client.)
if LC_ALL=C grep -qaF -e 'TODO-LOT-V2-02.apps.googleusercontent.com' -e 'TODO-LOT-V2-02-not-a-real-secret' "${APP_BIN}"; then
  fail "le binaire contient les valeurs placeholder du client OAuth : build refusé."
fi
LC_ALL=C grep -qaF -e "${OAUTH_ID}" "${APP_BIN}" \
  || fail "le client OAuth de ${ENV_FILE} est introuvable dans le binaire : build refusé."
log "le binaire embarque le client OAuth réel, pas le placeholder."
codesign --verify --deep --strict "${APP_PATH}" || fail "codesign --verify a échoué sur l'app construite."
codesign -dv --verbose=4 "${APP_PATH}" 2>&1 | grep -E '^(Authority=Developer ID Application|Timestamp|flags=)' || true

# --- 4. Notarisation (ou dry-run) : app, .dmg construit, signé, soumis ------
mkdir -p "${ROOT}/dist"
rm -f "${DMG_PATH}"
NOTARIZE_ARGS=("${APP_PATH}" "${DMG_PATH}")
if [[ "${DRY_RUN}" -eq 1 ]]; then
  NOTARIZE_ARGS=(--dry-run "${NOTARIZE_ARGS[@]}")
  log "mode --dry-run : rien ne sera envoyé à Apple."
else
  log "notarisation (soumissions à Apple, attente)…"
fi
(
  # Les variables de notarisation n'existent que dans ce sous-shell.
  set -a
  # shellcheck disable=SC1090
  . "${NOTARY_ENV}"
  set +a
  export APPLE_SIGNING_IDENTITY
  bash "${ROOT}/scripts/notarize.sh" "${NOTARIZE_ARGS[@]}"
)

# --- 5. Résultat -------------------------------------------------------------
if [[ "${DRY_RUN}" -eq 1 ]]; then
  log "dry-run terminé : .dmg signé mais NON notarisé (${DMG_PATH})."
else
  log "publication prête : ${DMG_PATH}"
fi
shasum -a 256 "${DMG_PATH}"
