#!/usr/bin/env bash
# LOT-33 (D-030) — Produit le paquet à téléverser sur l'hébergement mutualisé OVH
# (Apache, PHP 8) : le site construit + les deux endpoints PHP + .htaccess.
# Ne déploie RIEN et ne fait aucun appel réseau (hors `npm ci` si les
# dépendances du site manquent).
#
# Usage :
#   VITE_TURNSTILE_SITE_KEY=<clé de site Turnstile> bash scripts/build-site-ovh.sh [DOSSIER_DE_SORTIE]
#
# Sortie (défaut : dist-ovh/, ignoré par git) :
#   <sortie>/public/    → à téléverser dans le dossier du site locamail.fr (ex. www/locamail/)
#   <sortie>/private/   → modèle du dossier PRIVÉ, à créer À CÔTÉ de www/ (jamais dans www/) :
#                          config.example.php à copier en config.php ; le .dmg y est déposé.
#
# La clé de SITE Turnstile est publique (lue côté navigateur) : sans elle, le
# build de production élimine tout le flux Turnstile et le téléchargement
# échouerait en fail-closed. Le script refuse donc de construire sans elle, sauf
# LOCAMAIL_ALLOW_NO_SITE_KEY=1 (vérifications locales uniquement).
# Le secret Turnstile, lui, n'entre JAMAIS dans ce paquet : il se saisit sur le
# serveur, dans <privé>/config.php.
set -euo pipefail

fail() {
  echo "ERREUR build-site-ovh.sh : $1" >&2
  exit 1
}

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SITE="${ROOT}/site"
OUT="${1:-${ROOT}/dist-ovh}"

[[ -d "${SITE}" && -f "${SITE}/package.json" ]] || fail "dossier site/ introuvable (${SITE})."
[[ -f "${SITE}/php/verify-turnstile.php" && -f "${SITE}/php/install-ping.php" ]] || fail "endpoints PHP introuvables dans site/php/."
[[ -f "${SITE}/public/.htaccess" ]] || fail "site/public/.htaccess introuvable."

if [[ -z "${VITE_TURNSTILE_SITE_KEY:-}" && "${LOCAMAIL_ALLOW_NO_SITE_KEY:-}" != "1" ]]; then
  # Une clé placée dans site/.env (gitignoré) est lue par Vite : on l'accepte aussi.
  if ! grep -qE '^VITE_TURNSTILE_SITE_KEY=.+' "${SITE}/.env" 2>/dev/null; then
    fail "VITE_TURNSTILE_SITE_KEY est vide : sans clé de site, le téléchargement protégé serait inopérant (fail-closed). Renseignez-la (clé PUBLIQUE du widget Turnstile)."
  fi
fi

# Refuse de reconstruire par-dessus un dossier qui n'est pas un paquet à nous.
if [[ -e "${OUT}" ]]; then
  [[ -f "${OUT}/.locamail-site-ovh" ]] || fail "${OUT} existe et n'est pas un paquet produit par ce script ; choisissez un autre dossier ou supprimez-le."
  rm -rf "${OUT}"
fi

if [[ ! -d "${SITE}/node_modules" ]]; then
  (cd "${SITE}" && npm ci --no-audit --no-fund)
fi

# 1. Site statique (tsc + vite build → site/dist)
(cd "${SITE}" && npm run build)
[[ -f "${SITE}/dist/index.html" ]] || fail "le build n'a pas produit site/dist/index.html."
[[ -f "${SITE}/dist/.htaccess" ]] || fail "site/dist/.htaccess absent : Vite n'a pas copié site/public/.htaccess."

# 2. Paquet
mkdir -p "${OUT}/public" "${OUT}/private"
: > "${OUT}/.locamail-site-ovh"
cp -R "${SITE}/dist/." "${OUT}/public/"
rm -f "${OUT}/public/_headers"   # syntaxe Cloudflare Pages : inutile ici, .htaccess la remplace
cp "${SITE}/php/verify-turnstile.php" "${SITE}/php/install-ping.php" "${OUT}/public/"
mkdir -p "${OUT}/public/_lib"
cp "${SITE}/php/_lib/common.php" "${OUT}/public/_lib/common.php"
cp "${SITE}/php/_lib/.htaccess" "${OUT}/public/_lib/.htaccess"
cp "${SITE}/php/config.example.php" "${OUT}/private/config.example.php"

# 3. Contrôles du paquet
if command -v php >/dev/null 2>&1; then
  for f in verify-turnstile.php install-ping.php _lib/common.php; do
    php -l "${OUT}/public/${f}" >/dev/null || fail "erreur de syntaxe PHP dans ${f}."
  done
else
  echo "AVERTISSEMENT : php absent, syntaxe PHP non vérifiée." >&2
fi
for f in index.html .htaccess verify-turnstile.php install-ping.php _lib/common.php _lib/.htaccess; do
  [[ -f "${OUT}/public/${f}" ]] || fail "fichier attendu absent du paquet : public/${f}."
done
[[ -z "$(find "${OUT}/public" \( -name '*.dmg' -o -name 'config.php' -o -name '.env*' -o -name '*.example.php' -o -name '_headers' \))" ]] \
  || fail "le dossier public/ contient un fichier qui ne doit jamais y figurer (.dmg, config.php, .env, exemple, _headers)."
if grep -rqE 'siteverify|TURNSTILE_SECRET_KEY|turnstile_secret' "${OUT}/public/assets" "${OUT}/public/index.html"; then
  fail "le bundle client mentionne siteverify ou un secret Turnstile."
fi

echo "Paquet prêt : ${OUT}"
echo "  - ${OUT}/public  → à téléverser dans le dossier du site (ex. www/locamail/)"
echo "  - ${OUT}/private → modèle du dossier privé (à créer à côté de www/, jamais dedans) ; y ajouter config.php et LocaMail.dmg"
echo "Procédure complète : site/README.md § Déploiement — OVH."
