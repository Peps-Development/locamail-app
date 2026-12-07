#!/usr/bin/env bash
# LOT-33 (AC-083, AC-084), adapté au LOT-34 (AC-085, AC-086, AC-087) — Sert le paquet
# réel derrière un VRAI Apache 2.4 (httpd de Homebrew) + PHP-FPM, en reproduisant la
# disposition d'un compte OVH avec l'intégration Git (le contenu de la branche `locamail`
# est la racine du site), et contrôle ce que verrait un visiteur : routes de
# l'application, en-têtes de sécurité et CSP (sans aucun tiers), cache, fichiers jamais
# servis, épreuve de calcul `/altcha` (émission, solution valide, fausse, expirée,
# rejouée, concurrente), dossier privé créé par le PHP à côté du site, compteur.
#
#   bash site/php/tests/apache/test-apache.sh <dossier-paquet> [port-de-base]
#
# <dossier-paquet> est la sortie de scripts/build-site-ovh.sh (contient site/).
# Prérequis (installation locale, pas de service système) :
#   brew install httpd php
# Tout tourne sur 127.0.0.1 ; aucun appel réseau externe. Arrête et supprime tout en sortie.
set -uo pipefail

PKG="${1:-}"
BASE_PORT="${2:-18080}"
[[ -n "${PKG}" && -d "${PKG}/site" ]] || { echo "usage : $0 <dossier-paquet produit par build-site-ovh.sh>" >&2; exit 2; }
PKG="$(cd "${PKG}" && pwd -P)"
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
T="$(mktemp -d "${TMPDIR:-/tmp}/locamail-apache.XXXXXX")"
T="$(cd "${T}" && pwd -P)"
PIDS=()

cleanup() {
  for pid in "${PIDS[@]:-}"; do
    [[ -n "${pid}" ]] && kill "${pid}" 2>/dev/null
  done
  sleep 0.3
  rm -rf "${T}"
}
trap cleanup EXIT

# --- Disposition d'un compte OVH (multisite + intégration Git) : ~/locamail-www est la racine
# du site (le contenu de la branche), ~/locamail-private le dossier privé, son voisin. Il est
# ABSENT au départ : c'est le PHP qui doit le créer (AC-086).
HOME_DIR="${T}/home"
SITE_DIR="${HOME_DIR}/locamail-www"
PRIV_DIR="${HOME_DIR}/locamail-private"
mkdir -p "${SITE_DIR}"
cp -R "${PKG}/site/." "${SITE_DIR}/"
head -c 1500000 /dev/urandom > "${T}/LocaMail.dmg"

# --- PHP-FPM (aucune variable LOCAMAIL_PRIVATE_DIR : la résolution par défaut est testée)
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
clear_env = yes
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
LoadModule autoindex_module ${MOD}/mod_autoindex.so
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
mode_of() { stat -f '%Lp' "$1" 2>/dev/null || stat -c '%a' "$1"; }
solve() { "${PHP_BIN}" "${HERE}/solve.php" "$@"; }
post_json() { # post_json <json> : code HTTP de POST /altcha
  status -X POST -H 'content-type: application/json' -d "$1" "${URL}/altcha"
}
body_json() { curl -s -X POST -H 'content-type: application/json' -d "$1" "${URL}/altcha"; }
DOWNLOAD_URL='https://github.com/Peps-Development/locamail-app/releases/latest/download/LocaMail.dmg'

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

echo "== Dossier privé : absent au départ, créé par le PHP à côté du site (AC-086)"
check "au départ, ~/locamail-private n'existe pas" bash -c "[[ ! -e '${PRIV_DIR}' ]]"
check 'POST /install-ping {"v":1} → 204' eq "$(status -X POST -H 'content-type: application/json' -d '{"v":1}' "${URL}/install-ping")" "204"
check "le PHP a créé ~/locamail-private, voisin de ~/locamail-www" bash -c "[[ -d '${PRIV_DIR}' && \"\$(dirname '${PRIV_DIR}')\" == \"\$(dirname '${SITE_DIR}')\" ]]"
check "le dossier privé créé est en 0700" eq "$(mode_of "${PRIV_DIR}")" "700"
check "le compteur y vaut 1" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "1"
check "rien n'a été créé au-dessus du compte ni dans le site" bash -c "[[ ! -e '${HOME_DIR}/../locamail-private' && -z \"\$(find '${SITE_DIR}' -newer '${T}/fpm.conf' -type f)\" ]]"

echo "== En-têtes de sécurité équivalents à _headers, aucun tiers dans la CSP (AC-084, AC-087)"
for path in / /telechargement /assets/inexistant-123.js /altcha /install-ping; do
  check "CSP identique à _headers sur ${path}" eq "$(header content-security-policy "${URL}${path}")" "${EXPECTED_CSP}"
  check "CSP présente une seule fois sur ${path}" eq "$(count_header content-security-policy "${URL}${path}")" "1"
  check "X-Frame-Options DENY sur ${path}" eq "$(header x-frame-options "${URL}${path}")" "DENY"
  check "X-Content-Type-Options nosniff sur ${path}" eq "$(header x-content-type-options "${URL}${path}")" "nosniff"
  check "Referrer-Policy sur ${path}" eq "$(header referrer-policy "${URL}${path}")" "strict-origin-when-cross-origin"
  check "Strict-Transport-Security sur ${path}" eq "$(header strict-transport-security "${URL}${path}")" "max-age=31536000"
done
header content-security-policy "${URL}/" > "${T}/csp.txt"
check "la CSP servie ne cite aucune origine externe (aucun http: ni https:)" bash -c "! grep -qE 'https?:' '${T}/csp.txt'"
check "la CSP servie ne cite ni Cloudflare ni Turnstile" bash -c "! grep -qiE 'cloudflare|turnstile' '${T}/csp.txt'"
check "la CSP autorise le worker de calcul du site seulement (worker-src 'self', aucun blob:)" bash -c "grep -qF \"worker-src 'self';\" '${T}/csp.txt' && ! grep -q 'blob:' '${T}/csp.txt'"
check "script-src 'self' seul" bash -c "grep -qF \"script-src 'self';\" '${T}/csp.txt'"

echo "== Cache et types MIME"
ASSET_CSS="$(cd "${SITE_DIR}/assets" && ls ./*.css | head -1 | sed 's|^\./||')"
ASSET_FONT="$(cd "${SITE_DIR}/assets" && ls ./*.woff2 | head -1 | sed 's|^\./||')"
ASSET_WORKER="$(cd "${SITE_DIR}/assets" && grep -l 'self.onmessage\|onmessage' sha-*.js 2>/dev/null | head -1)"
check "asset à empreinte : Cache-Control immutable 1 an" eq "$(header cache-control "${URL}/assets/${ASSET_CSS}")" "public, max-age=31536000, immutable"
check "feuille de style : text/css" contains "$(header content-type "${URL}/assets/${ASSET_CSS}")" "text/css"
check "police : font/woff2" eq "$(header content-type "${URL}/assets/${ASSET_FONT}")" "font/woff2"
check "le worker de calcul est un fichier du site, servi en JavaScript (pas un blob)" bash -c "[[ -n '${ASSET_WORKER}' && '$(header content-type "${URL}/assets/${ASSET_WORKER}")' == *javascript* ]]"
check "index.html jamais figé (no-cache)" eq "$(header cache-control "${URL}/")" "no-cache"
check "route d'application jamais figée (no-cache)" eq "$(header cache-control "${URL}/confidentialite")" "no-cache"
check "theme-init.js jamais figé (no-cache)" eq "$(header cache-control "${URL}/theme-init.js")" "no-cache"
check "type MIME du .dmg déclaré dans .htaccess" grep -q 'AddType application/x-apple-diskimage .dmg' "${SITE_DIR}/.htaccess"

echo "== Aucune référence à un tiers dans ce que le visiteur reçoit (AC-087)"
check "aucun fichier du site ne cite Cloudflare, Turnstile ou siteverify" bash -c "! grep -rIiqE 'cloudflare|turnstile|siteverify' '${SITE_DIR}'"
check "index.html ne charge aucun script, style ni image d'un autre domaine" bash -c "! grep -oE '(src|href)=\"https?://[^\"]*\"' '${SITE_DIR}/index.html' | grep -q ."
check "le paquet ne contient ni .dmg ni clé ni compteur ni config.php" bash -c "[[ -z \"\$(find '${SITE_DIR}' \\( -name '*.dmg' -o -name '*.key' -o -name 'config.php' -o -name 'install-count.txt' -o -name 'altcha-used.txt' \\))\" ]]"

echo "== Fichiers jamais servis"
check ".htaccess → 403" eq "$(status "${URL}/.htaccess")" "403"
check "_lib/common.php → 403" eq "$(status "${URL}/_lib/common.php")" "403"
check "_lib/altcha.php → 403" eq "$(status "${URL}/_lib/altcha.php")" "403"
check "_lib/ → 403" eq "$(status "${URL}/_lib/")" "403"
check "config.example.php → 404 (n'existe plus)" eq "$(status "${URL}/config.example.php")" "404"
check "verify-turnstile.php → 404 (n'existe plus)" eq "$(status "${URL}/verify-turnstile.php")" "404"
check "/verify-turnstile → l'application répond comme pour une route inconnue (200, coquille), pas un script" contains "$(curl -s "${URL}/verify-turnstile")" '<div id="root">'
cp "${T}/LocaMail.dmg" "${SITE_DIR}/LocaMail.dmg"
check ".dmg déposé par erreur dans la racine web → 403 (contournerait l'épreuve)" eq "$(status "${URL}/LocaMail.dmg")" "403"
rm -f "${SITE_DIR}/LocaMail.dmg"
for f in altcha.key altcha-used.txt install-count.txt config.php; do
  printf 'ne-doit-jamais-sortir' > "${SITE_DIR}/${f}"
  check "${f} déposé par erreur dans la racine web → 403" eq "$(status "${URL}/${f}")" "403"
  rm -f "${SITE_DIR}/${f}"
done
check "le dossier privé n'est pas atteignable par remontée de chemin" eq "$(status --path-as-is "${URL}/../locamail-private/altcha.key")" "400"

echo "== /altcha derrière Apache + PHP-FPM : émission (AC-085)"
curl -s -D "${T}/get.hdr" -o "${T}/challenge.json" "${URL}/altcha"
check "GET /altcha → 200" contains "$(head -1 "${T}/get.hdr")" " 200"
check "Content-Type application/json" contains "$(tr -d '\r' < "${T}/get.hdr" | grep -i '^content-type:')" "application/json"
check "Cache-Control no-store (une épreuve n'est jamais mise en cache)" contains "$(tr -d '\r' < "${T}/get.hdr" | grep -i '^cache-control:')" "no-store"
check "aucun cookie posé" eq "$(count_header set-cookie "${URL}/altcha")" "0"
check "l'épreuve a les cinq champs du protocole, SHA-256, sel avec échéance" "${PHP_BIN}" -r '$c=json_decode(file_get_contents($argv[1]),true); exit(array_keys($c)==["algorithm","challenge","maxnumber","salt","signature"] && $c["algorithm"]==="SHA-256" && preg_match("/\A[0-9a-f]{24}\?expires=[0-9]+\z/",$c["salt"]) && $c["maxnumber"]===200000 ? 0 : 1);' "${T}/challenge.json"
check "la clé a été générée par le serveur dans le dossier privé, en 0600" bash -c "[[ -f '${PRIV_DIR}/altcha.key' && \"\$(stat -f '%Lp' '${PRIV_DIR}/altcha.key' 2>/dev/null || stat -c '%a' '${PRIV_DIR}/altcha.key')\" == 600 ]]"
KEY="$(tr -d '\n' < "${PRIV_DIR}/altcha.key")"
check "la clé fait 64 caractères hexadécimaux" bash -c "[[ '${KEY}' =~ ^[0-9a-f]{64}\$ ]]"
check "la clé n'est dans aucune réponse (épreuve, en-têtes)" bash -c "! cat '${T}/challenge.json' '${T}/get.hdr' | grep -q '${KEY}'"
check "le registre des épreuves utilisées est absent tant qu'aucune solution n'a été acceptée, ou en 0600" bash -c "[[ ! -e '${PRIV_DIR}/altcha-used.txt' || \"\$(stat -f '%Lp' '${PRIV_DIR}/altcha-used.txt' 2>/dev/null || stat -c '%a' '${PRIV_DIR}/altcha-used.txt')\" == 600 ]]"
check "deux épreuves successives sont différentes" bash -c "[[ \"\$(curl -s '${URL}/altcha')\" != \"\$(curl -s '${URL}/altcha')\" ]]"
check "/altcha/ (barre finale) répond aussi" eq "$(status "${URL}/altcha/")" "200"
check "altcha.php direct répond de la même façon" eq "$(status "${URL}/altcha.php")" "200"

echo "== /altcha : solution valide, fausse, expirée, rejouée (AC-085)"
solve solve < "${T}/challenge.json" > "${T}/solution.json"
BODY="$(body_json "$(cat "${T}/solution.json")")"
check "solution valide → 200 et l'URL de la Release GitHub du .dmg, rien d'autre" eq "${BODY}" "{\"url\":\"${DOWNLOAD_URL}\"}"
check "succès : Cache-Control no-store" contains "$(header cache-control -X POST -H 'content-type: application/json' -d "$(cat "${T}/solution.json")" "${URL}/altcha")" "no-store"
REPLAY="$(body_json "$(cat "${T}/solution.json")")"
check "la même solution rejouée → refus epreuve_deja_utilisee" contains "${REPLAY}" '"error":"epreuve_deja_utilisee"'
check "rejeu : 403" eq "$(post_json "$(cat "${T}/solution.json")")" "403"
check "le refus ne contient pas l'URL du .dmg" bash -c "! grep -q 'github.com' <<<'${REPLAY}'"
check "le registre des épreuves utilisées existe maintenant, en 0600" bash -c "[[ \"\$(stat -f '%Lp' '${PRIV_DIR}/altcha-used.txt' 2>/dev/null || stat -c '%a' '${PRIV_DIR}/altcha-used.txt')\" == 600 ]]"

curl -s "${URL}/altcha" > "${T}/c2.json"
solve badsig < "${T}/c2.json" > "${T}/s-badsig.json"
check "signature altérée → 403 solution_invalide" contains "$(body_json "$(cat "${T}/s-badsig.json")")" '"error":"solution_invalide"'
solve forged < "${T}/c2.json" > "${T}/s-forged.json"
check "épreuve signée par une autre clé → 403 solution_invalide" eq "$(post_json "$(cat "${T}/s-forged.json")")" "403"
check "l'épreuve altérée n'a pas été consommée : la bonne solution passe encore" eq "$(post_json "$(solve solve < "${T}/c2.json")")" "200"

curl -s "${URL}/altcha" > "${T}/c3.json"
BAD_NUMBER="$("${PHP_BIN}" -r '$c=json_decode(file_get_contents($argv[1]),true); $p=["algorithm"=>$c["algorithm"],"challenge"=>$c["challenge"],"number"=>199999,"salt"=>$c["salt"],"signature"=>$c["signature"]]; echo json_encode(["payload"=>base64_encode(json_encode($p))]);' "${T}/c3.json")"
check "nombre faux → 403 solution_invalide" contains "$(body_json "${BAD_NUMBER}")" '"error":"solution_invalide"'
check "épreuve expirée (signée par la clé du serveur) → 403 epreuve_expiree" contains "$(body_json "$(solve expired "${PRIV_DIR}/altcha.key")")" '"error":"epreuve_expiree"'
check "solution absente → 400" eq "$(post_json '{}')" "400"
check "corps non JSON → 400" eq "$(post_json 'pas du json')" "400"
check "charge utile non base64 → 400/403, jamais 200" bash -c "[[ '$(post_json '{"payload":"@@@"}')' =~ ^(400|403)\$ ]]"
BIG="{\"payload\":\"$(head -c 20000 /dev/zero | tr '\0' x)\"}"
check "corps de plus de 8192 octets → 413" eq "$(post_json "${BIG}")" "413"
check "PUT /altcha → 405" eq "$(status -X PUT "${URL}/altcha")" "405"
check "DELETE /altcha → 405" eq "$(status -X DELETE "${URL}/altcha")" "405"
check "405 : en-tête Allow: GET, POST" eq "$(header allow -X PUT "${URL}/altcha")" "GET, POST"
curl -s -X POST -H 'content-type: application/json' -d '{"payload":[]}' "${URL}/altcha" > "${T}/err.json"
check "une erreur de forme ne fuite aucun chemin ni nom de fichier PHP" bash -c "! grep -qE '/Users/|/var/|\\.php' '${T}/err.json'"

echo "== /altcha : solutions simultanées (verrou du registre, AC-085)"
curl -s "${URL}/altcha" > "${T}/c4.json"
solve solve < "${T}/c4.json" > "${T}/s4.json"
CONC=30
CURL_PIDS=()
for i in $(seq 1 "${CONC}"); do
  curl -s -o /dev/null -w '%{http_code}\n' -X POST -H 'content-type: application/json' -d "$(cat "${T}/s4.json")" "${URL}/altcha" > "${T}/conc-${i}.txt" &
  CURL_PIDS+=("$!")
done
for pid in "${CURL_PIDS[@]}"; do
  wait "${pid}" 2>/dev/null
done
OK_COUNT="$(cat "${T}"/conc-*.txt | grep -c '^200$')"
check "${CONC} envois simultanés de la même solution : exactement un 200" eq "${OK_COUNT}" "1"
check "les autres sont tous refusés en 403" eq "$(cat "${T}"/conc-*.txt | grep -c '^403$')" "$((CONC - 1))"

echo "== /altcha : clé absente puis générée, clé aux droits trop larges (AC-085)"
rm -f "${PRIV_DIR}/altcha.key"
curl -s "${URL}/altcha" > "${T}/c5.json"
check "clé supprimée : une nouvelle est générée, en 0600" bash -c "[[ -f '${PRIV_DIR}/altcha.key' && \"\$(stat -f '%Lp' '${PRIV_DIR}/altcha.key' 2>/dev/null || stat -c '%a' '${PRIV_DIR}/altcha.key')\" == 600 ]]"
check "la nouvelle clé est différente de l'ancienne" bash -c "[[ \"\$(tr -d '\n' < '${PRIV_DIR}/altcha.key')\" != '${KEY}' ]]"
check "une épreuve émise avant le changement de clé n'est plus acceptée" contains "$(body_json "$(solve solve < "${T}/c3.json")")" '"error":"solution_invalide"'
check "une épreuve émise avec la nouvelle clé est acceptée" eq "$(post_json "$(solve solve < "${T}/c5.json")")" "200"
chmod 644 "${PRIV_DIR}/altcha.key"
curl -s -o /dev/null "${URL}/altcha"
check "clé en 0644 : ramenée à 0600 au prochain usage" bash -c "[[ \"\$(stat -f '%Lp' '${PRIV_DIR}/altcha.key' 2>/dev/null || stat -c '%a' '${PRIV_DIR}/altcha.key')\" == 600 ]]"
curl -s "${URL}/altcha" > "${T}/c6.json"
solve solve < "${T}/c6.json" > "${T}/s6.json"
chmod 400 "${PRIV_DIR}/altcha-used.txt"
check "registre non inscriptible : solution valide refusée en 503 (fail-closed), jamais 200" eq "$(post_json "$(cat "${T}/s6.json")")" "503"
chmod 600 "${PRIV_DIR}/altcha-used.txt"
check "registre de nouveau inscriptible : la même solution (non consommée) passe" eq "$(post_json "$(cat "${T}/s6.json")")" "200"

echo "== /install-ping derrière Apache + PHP-FPM (AC-083, inchangé)"
check "le compteur vaut toujours 1 avant les essais ci-dessous" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "1"
check 'POST {"v":1} → 204' eq "$(status -X POST -H 'content-type: application/json' -d '{"v":1}' "${URL}/install-ping")" "204"
check "le compteur vaut 2" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "2"
check "corps avec champ en plus → 400" eq "$(status -X POST -H 'content-type: application/json' -d '{"v":1,"x":1}' "${URL}/install-ping")" "400"
BIG_PING="{\"v\":1,\"pad\":\"$(head -c 100 /dev/zero | tr '\0' x)\"}"
check "corps trop gros → 413" eq "$(status -X POST -H 'content-type: application/json' -d "${BIG_PING}" "${URL}/install-ping")" "413"
check "GET /install-ping → 405" eq "$(status "${URL}/install-ping")" "405"
check "refus : le compteur n'a pas bougé" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "2"
check "IP / User-Agent / cookie présents : jamais écrits" bash -c "curl -s -o /dev/null -X POST -H 'content-type: application/json' -H 'User-Agent: UA-secret-xyz' -H 'Cookie: sid=cookie-secret-xyz' -H 'X-Forwarded-For: 203.0.113.9' -d '{\"v\":1}' '${URL}/install-ping' && ! grep -q 'secret-xyz\|203.0.113.9\|127.0.0.1' '${PRIV_DIR}/install-count.txt'"
check "le compteur vaut 3 après un troisième ping valide" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "3"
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
check "${CONC} pings simultanés : aucune mise à jour perdue (4 + ${CONC} = $((4 + CONC)))" eq "$(tr -d '\n' < "${PRIV_DIR}/install-count.txt")" "$((4 + CONC))"

echo "== Rien de privé n'a fuité dans la racine du site"
check "aucun fichier de la racine du site n'a été créé ni modifié pendant les essais (hors .dmg déposé puis retiré)" bash -c "[[ -z \"\$(find '${SITE_DIR}' -type f -newer '${T}/fpm.conf')\" ]]"
check "la clé n'apparaît dans aucun fichier du site" bash -c "! grep -rIq '$(tr -d '\n' < "${PRIV_DIR}/altcha.key")' '${SITE_DIR}'"
check "le journal PHP ne contient ni la clé ni une solution" bash -c "! grep -qE '$(tr -d '\n' < "${PRIV_DIR}/altcha.key")|payload' '${T}/php-error.log' '${T}/fpm-error.log' 2>/dev/null"

echo
echo "Apache $("${HTTPD_BIN}" -v | head -1 | sed 's/Server version: //') + $("${FPM_BIN}" -v | head -1 | cut -d' ' -f1-2)"
if [[ "${FAIL}" -eq 0 ]]; then
  echo "PASS — ${PASS} contrôles réussis, 0 échec"
  exit 0
fi
echo "FAIL — ${PASS} réussis, ${FAIL} échec(s)"
echo "--- httpd-error.log ---"; tail -20 "${T}/httpd-error.log" 2>/dev/null
exit 1
