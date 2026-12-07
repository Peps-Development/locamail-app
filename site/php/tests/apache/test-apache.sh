#!/usr/bin/env bash
# LOT-33 (AC-082, AC-083, AC-084) — Sert le paquet OVH réel derrière un VRAI
# Apache 2.4 (httpd de Homebrew) + PHP-FPM, en reproduisant la disposition d'un
# compte OVH, et contrôle ce que verrait un visiteur : routes de l'application,
# en-têtes de sécurité et CSP, cache, fichiers jamais servis, endpoints PHP.
#
#   bash site/php/tests/apache/test-apache.sh <dossier-paquet> [ports-de-base]
#
# <dossier-paquet> est la sortie de scripts/build-site-ovh.sh (contient public/).
# Prérequis (installation locale, pas de service système) :
#   brew install httpd php
# Tout tourne sur 127.0.0.1 ; un faux `siteverify` (php -S) remplace Cloudflare ;
# aucun appel réseau externe. Arrête et supprime tout en sortie.
set -uo pipefail

PKG="${1:-}"
BASE_PORT="${2:-18080}"
[[ -n "${PKG}" && -d "${PKG}/public" ]] || { echo "usage : $0 <dossier-paquet produit par build-site-ovh.sh>" >&2; exit 2; }
PKG="$(cd "${PKG}" && pwd)"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PHP_ROOT="$(cd "${HERE}/../.." && pwd)"

HTTPD_PREFIX="${HTTPD_PREFIX:-$(brew --prefix httpd 2>/dev/null || echo /opt/homebrew/opt/httpd)}"
PHP_PREFIX="${PHP_PREFIX:-$(brew --prefix php 2>/dev/null || echo /opt/homebrew/opt/php)}"
HTTPD_BIN="${HTTPD_PREFIX}/bin/httpd"
FPM_BIN="${PHP_PREFIX}/sbin/php-fpm"
PHP_BIN="${PHP_PREFIX}/bin/php"
MIME_TYPES="$(brew --prefix 2>/dev/null || echo /opt/homebrew)/etc/httpd/mime.types"
[[ -x "${HTTPD_BIN}" ]] || { echo "httpd introuvable (${HTTPD_BIN}) : brew install httpd" >&2; exit 2; }
[[ -x "${FPM_BIN}" ]] || { echo "php-fpm introuvable (${FPM_BIN}) : brew install php" >&2; exit 2; }

HTTP_PORT="${BASE_PORT}"
FPM_PORT=$((BASE_PORT + 1))
FAKE_PORT=$((BASE_PORT + 2))
T="$(mktemp -d "${TMPDIR:-/tmp}/locamail-apache.XXXXXX")"
PIDS=()

cleanup() {
  for pid in "${PIDS[@]:-}"; do
    [[ -n "${pid}" ]] && kill "${pid}" 2>/dev/null
  done
  sleep 0.3
  rm -rf "${T}"
}
trap cleanup EXIT

# --- Disposition d'un compte OVH : ~/www/locamail (site) et ~/locamail-private (privé)
HOME_DIR="${T}/home"
SITE_DIR="${HOME_DIR}/www/locamail"
PRIV_DIR="${HOME_DIR}/locamail-private"
mkdir -p "${SITE_DIR}" "${PRIV_DIR}" "${T}/fake"
cp -R "${PKG}/public/." "${SITE_DIR}/"
head -c 1500000 /dev/urandom > "${PRIV_DIR}/LocaMail.dmg"
DMG_SHA="$(shasum -a 256 "${PRIV_DIR}/LocaMail.dmg" | cut -d' ' -f1)"
cat > "${PRIV_DIR}/config.php" <<EOF
<?php return [
  'turnstile_secret' => 'secret-de-test-factice',
  'siteverify_url' => 'http://127.0.0.1:${FAKE_PORT}/siteverify',
];
EOF

# --- Faux siteverify (réponse pilotée par le fichier scenario.json)
FAKE_SITEVERIFY_DIR="${T}/fake" "${PHP_BIN}" -S "127.0.0.1:${FAKE_PORT}" -t "${PHP_ROOT}/tests" "${PHP_ROOT}/tests/fake-siteverify.php" >"${T}/fake.log" 2>&1 &
PIDS+=("$!")
fake_set() { printf '{"status":200,"body":%s}' "$(printf '%s' "$1" | "${PHP_BIN}" -r 'echo json_encode(stream_get_contents(STDIN));')" > "${T}/fake/scenario.json"; }

# --- PHP-FPM
cat > "${T}/fpm.conf" <<EOF
[global]
pid = ${T}/fpm.pid
error_log = ${T}/fpm-error.log
daemonize = no
[www]
listen = 127.0.0.1:${FPM_PORT}
pm = static
pm.max_children = 8
catch_workers_output = yes
php_admin_value[error_log] = ${T}/php-error.log
php_admin_flag[log_errors] = on
EOF
"${FPM_BIN}" --fpm-config "${T}/fpm.conf" --nodaemonize >"${T}/fpm.log" 2>&1 &
PIDS+=("$!")

# --- Apache 2.4 (modules usuels d'un hébergement mutualisé ; .htaccess honoré)
MOD="${HTTPD_PREFIX}/lib/httpd/modules"
cat > "${T}/httpd.conf" <<EOF
ServerRoot "${HTTPD_PREFIX}"
Listen 127.0.0.1:${HTTP_PORT}
ServerName localhost
PidFile "${T}/httpd.pid"
ErrorLog "${T}/httpd-error.log"
LogLevel warn
LoadModule mpm_event_module ${MOD}/mod_mpm_event.so
LoadModule unixd_module ${MOD}/mod_unixd.so
LoadModule authz_core_module ${MOD}/mod_authz_core.so
LoadModule authz_host_module ${MOD}/mod_authz_host.so
LoadModule mime_module ${MOD}/mod_mime.so
LoadModule dir_module ${MOD}/mod_dir.so
LoadModule alias_module ${MOD}/mod_alias.so
LoadModule headers_module ${MOD}/mod_headers.so
LoadModule rewrite_module ${MOD}/mod_rewrite.so
LoadModule expires_module ${MOD}/mod_expires.so
LoadModule deflate_module ${MOD}/mod_deflate.so
LoadModule env_module ${MOD}/mod_env.so
LoadModule setenvif_module ${MOD}/mod_setenvif.so
LoadModule proxy_module ${MOD}/mod_proxy.so
LoadModule proxy_fcgi_module ${MOD}/mod_proxy_fcgi.so
TypesConfig "${MIME_TYPES}"
DocumentRoot "${SITE_DIR}"
<Directory />
  AllowOverride None
  Require all denied
</Directory>
<Directory "${SITE_DIR}">
  AllowOverride All
  Require all granted
</Directory>
<FilesMatch "\.php$">
  SetHandler "proxy:fcgi://127.0.0.1:${FPM_PORT}"
</FilesMatch>
EOF
"${HTTPD_BIN}" -f "${T}/httpd.conf" -t >"${T}/httpd-syntax.log" 2>&1 || { cat "${T}/httpd-syntax.log" >&2; exit 2; }
"${HTTPD_BIN}" -f "${T}/httpd.conf" -D FOREGROUND >"${T}/httpd.log" 2>&1 &
PIDS+=("$!")

URL="http://127.0.0.1:${HTTP_PORT}"
for _ in $(seq 1 100); do
  curl -s -o /dev/null "${URL}/" && break
  sleep 0.1
done
curl -s -o /dev/null "${URL}/" || { echo "Apache ne répond pas" >&2; cat "${T}/httpd-error.log" >&2; exit 2; }

if [[ -n "${LOCAMAIL_TEST_HOLD:-}" ]]; then echo "HOLD URL=${URL}"; sleep "${LOCAMAIL_TEST_HOLD}"; fi
# --- Assertions
PASS=0
FAIL=0
check() { # check <libellé> <commande...> : réussit si la commande réussit
  local label="$1"; shift; LAST=""
  if "$@" >/dev/null 2>&1; then
    PASS=$((PASS + 1)); echo "  ok   ${label}"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL ${label}${LAST}"
  fi
}
LAST=""
eq() { [[ "$1" == "$2" ]] || { LAST=" (obtenu '$1', attendu '$2')"; return 1; }; }
contains() { [[ "$1" == *"$2"* ]]; }
status() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
header() { # header <nom> <curl args...> : valeur du premier en-tête de réponse (sans CR)
  local name="$1"; shift
  curl -s -D - -o /dev/null "$@" | tr -d '\r' | awk -v n="$(printf '%s' "${name}" | tr 'A-Z' 'a-z')" 'BEGIN{FS=": "} tolower($1)==n {sub(/^[^:]*: /,""); print; exit}'
}
count_header() {
  local name="$1"; shift
  curl -s -D - -o /dev/null "$@" | tr -d '\r' | awk -v n="$(printf '%s' "${name}" | tr 'A-Z' 'a-z')" 'BEGIN{FS=":"} tolower($1)==n {c++} END{print c+0}'
}

EXPECTED_CSP="$(grep -E '^[[:space:]]+Content-Security-Policy:' "${PHP_ROOT}/../public/_headers" | sed -E 's/^[[:space:]]+Content-Security-Policy: //')"
[[ -n "${EXPECTED_CSP}" ]] || { echo "CSP de référence introuvable dans site/public/_headers" >&2; exit 2; }

echo "== Routes de l'application à page unique (AC-084)"
for route in / /telechargement /confidentialite /mentions-legales /une-route-qui-n-existe-pas /telechargement/; do
  check "GET ${route} → 200 index.html" eq "$(status "${URL}${route}")" "200"
  check "GET ${route} sert la coquille de l'application" contains "$(curl -s "${URL}${route}")" '<div id="root">'
done
check "Content-Type HTML en UTF-8" contains "$(header content-type "${URL}/telechargement")" "text/html; charset=UTF-8"
check "asset introuvable → vrai 404 (pas index.html)" eq "$(status "${URL}/assets/inexistant-123.js")" "404"
check "fichier à extension introuvable → 404" eq "$(status "${URL}/robots.txt")" "404"
check "pas de listing de dossier (/assets/ : refusé ou introuvable)" bash -c "[[ '$(status "${URL}/assets/")' == 403 || '$(status "${URL}/assets/")' == 404 ]]"
check "pas de listing de dossier : aucun « Index of »" bash -c "! curl -s '${URL}/assets/' | grep -qi 'Index of'"

echo "== En-têtes de sécurité équivalents à _headers (AC-084)"
for path in / /telechargement /assets/inexistant-123.js /verify-turnstile; do
  check "CSP identique à _headers sur ${path}" eq "$(header content-security-policy "${URL}${path}")" "${EXPECTED_CSP}"
  check "CSP présente une seule fois sur ${path}" eq "$(count_header content-security-policy "${URL}${path}")" "1"
  check "X-Frame-Options DENY sur ${path}" eq "$(header x-frame-options "${URL}${path}")" "DENY"
  check "X-Content-Type-Options nosniff sur ${path}" eq "$(header x-content-type-options "${URL}${path}")" "nosniff"
  check "Referrer-Policy sur ${path}" eq "$(header referrer-policy "${URL}${path}")" "strict-origin-when-cross-origin"
  check "Strict-Transport-Security sur ${path}" eq "$(header strict-transport-security "${URL}${path}")" "max-age=31536000"
done

echo "== Cache et types MIME"
ASSET_CSS="$(cd "${SITE_DIR}/assets" && ls ./*.css | head -1 | sed 's|^\./||')"
ASSET_FONT="$(cd "${SITE_DIR}/assets" && ls ./*.woff2 | head -1 | sed 's|^\./||')"
check "asset à empreinte : Cache-Control immutable 1 an" eq "$(header cache-control "${URL}/assets/${ASSET_CSS}")" "public, max-age=31536000, immutable"
check "feuille de style : text/css" contains "$(header content-type "${URL}/assets/${ASSET_CSS}")" "text/css"
check "police : font/woff2" eq "$(header content-type "${URL}/assets/${ASSET_FONT}")" "font/woff2"
check "index.html jamais figé (no-cache)" eq "$(header cache-control "${URL}/")" "no-cache"
check "route d'application jamais figée (no-cache)" eq "$(header cache-control "${URL}/confidentialite")" "no-cache"
check "theme-init.js jamais figé (no-cache)" eq "$(header cache-control "${URL}/theme-init.js")" "no-cache"
check "type MIME du .dmg déclaré dans .htaccess" grep -q 'AddType application/x-apple-diskimage .dmg' "${SITE_DIR}/.htaccess"

echo "== Fichiers jamais servis"
check ".htaccess → 403" eq "$(status "${URL}/.htaccess")" "403"
check "_lib/common.php → 403" eq "$(status "${URL}/_lib/common.php")" "403"
check "_lib/ → 403" eq "$(status "${URL}/_lib/")" "403"
cp "${PRIV_DIR}/LocaMail.dmg" "${SITE_DIR}/LocaMail.dmg"
check ".dmg déposé par erreur dans la racine web → 403 (contournerait Turnstile)" eq "$(status "${URL}/LocaMail.dmg")" "403"
rm -f "${SITE_DIR}/LocaMail.dmg"
check "config.php privé hors de la racine web, inaccessible" eq "$(status --path-as-is "${URL}/../locamail-private/config.php")" "400"
check "le secret n'apparaît dans aucun fichier du site servi" bash -c "! grep -rq 'secret-de-test-factice' '${SITE_DIR}'"
check "aucun config.php ni .dmg dans la racine web" bash -c "[[ -z \"\$(find '${SITE_DIR}' -name 'config.php' -o -name '*.dmg')\" ]]"

echo "== /verify-turnstile derrière Apache + PHP-FPM (AC-082)"
fake_set '{"success":true,"hostname":"127.0.0.1","action":"download"}'
curl -s -o "${T}/download.bin" -D "${T}/download.hdr" -X POST -H 'content-type: application/json' -d '{"token":"un-jeton"}' "${URL}/verify-turnstile"
check "jeton valide → 200" contains "$(head -1 "${T}/download.hdr")" " 200"
check "le .dmg reçu est identique au fichier privé (sha256)" eq "$(shasum -a 256 "${T}/download.bin" | cut -d' ' -f1)" "${DMG_SHA}"
check "Content-Disposition attachment; filename=LocaMail.dmg" contains "$(tr -d '\r' < "${T}/download.hdr")" 'attachment; filename="LocaMail.dmg"'
check "la CSP accompagne aussi le téléchargement" contains "$(tr -d '\r' < "${T}/download.hdr")" "Content-Security-Policy"
check "chemin trailing slash /verify-turnstile/ accepté" eq "$(status -X POST -H 'content-type: application/json' -d '{"token":"un-jeton"}' -o /dev/null "${URL}/verify-turnstile/")" "200"
fake_set '{"success":false,"error-codes":["invalid-input-response"]}'
check "jeton refusé par Cloudflare → 403" eq "$(status -X POST -H 'content-type: application/json' -d '{"token":"un-jeton"}' "${URL}/verify-turnstile")" "403"
check "refus : corps JSON jeton_invalide" contains "$(curl -s -X POST -H 'content-type: application/json' -d '{"token":"un-jeton"}' "${URL}/verify-turnstile")" '"error":"jeton_invalide"'
check "jeton absent → 400" eq "$(status -X POST -H 'content-type: application/json' -d '{}' "${URL}/verify-turnstile")" "400"
check "GET /verify-turnstile → 405" eq "$(status "${URL}/verify-turnstile")" "405"
mv "${PRIV_DIR}/config.php" "${PRIV_DIR}/config.off"
check "secret absent → 503 fail-closed" eq "$(status -X POST -H 'content-type: application/json' -d '{"token":"un-jeton"}' "${URL}/verify-turnstile")" "503"
printf '<?php this is not php' > "${PRIV_DIR}/config.php"
BROKEN="$(curl -s -X POST -H 'content-type: application/json' -d '{"token":"un-jeton"}' "${URL}/verify-turnstile")"
check "config cassé → 500 générique, sans détail PHP" bash -c "[[ '${BROKEN}' == *erreur_interne* && '${BROKEN}' != *Parse* && '${BROKEN}' != *config.php* ]]"
rm -f "${PRIV_DIR}/config.php"; mv "${PRIV_DIR}/config.off" "${PRIV_DIR}/config.php"

echo "== /install-ping derrière Apache + PHP-FPM (AC-083)"
check 'POST {"v":1} → 204' eq "$(status -X POST -H 'content-type: application/json' -d '{"v":1}' "${URL}/install-ping")" "204"
check "le compteur privé vaut 1" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "1"
check "corps avec champ en plus → 400" eq "$(status -X POST -H 'content-type: application/json' -d '{"v":1,"x":1}' "${URL}/install-ping")" "400"
BIG_PING="{\"v\":1,\"pad\":\"$(head -c 100 /dev/zero | tr '\0' x)\"}"
check "corps trop gros → 413" eq "$(status -X POST -H 'content-type: application/json' -d "${BIG_PING}" "${URL}/install-ping")" "413"
check "GET /install-ping → 405" eq "$(status "${URL}/install-ping")" "405"
check "refus : le compteur n'a pas bougé" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "1"
check "IP / User-Agent / cookie présents : jamais écrits" bash -c "curl -s -o /dev/null -X POST -H 'content-type: application/json' -H 'User-Agent: UA-secret-xyz' -H 'Cookie: sid=cookie-secret-xyz' -H 'X-Forwarded-For: 203.0.113.9' -d '{\"v\":1}' '${URL}/install-ping' && ! grep -q 'secret-xyz\|203.0.113.9\|127.0.0.1' '${PRIV_DIR}/install-count.txt'"
check "le compteur vaut 2 après un second ping valide" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "2"
check "la réponse ne pose aucun cookie" eq "$(count_header set-cookie -X POST -H 'content-type: application/json' -d '{"v":1}' "${URL}/install-ping")" "0"
CONC=40
CURL_PIDS=()
for _ in $(seq 1 "${CONC}"); do
  curl -s -o /dev/null -X POST -H 'content-type: application/json' -d '{"v":1}' "${URL}/install-ping" &
  CURL_PIDS+=("$!")
done
for pid in "${CURL_PIDS[@]}"; do
  wait "${pid}" 2>/dev/null
done
check "${CONC} pings simultanés : aucune mise à jour perdue (3 + ${CONC} = $((3 + CONC)))" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "$((3 + CONC))"

echo
echo "Apache $("${HTTPD_BIN}" -v | head -1 | sed 's/Server version: //') + $("${FPM_BIN}" -v | head -1 | cut -d' ' -f1-2)"
if [[ "${FAIL}" -eq 0 ]]; then
  echo "PASS — ${PASS} contrôles réussis, 0 échec"
  exit 0
fi
echo "FAIL — ${PASS} réussis, ${FAIL} échec(s)"
echo "--- httpd-error.log ---"; tail -20 "${T}/httpd-error.log" 2>/dev/null
exit 1
