#!/usr/bin/env bash
# LOT-34 (AC-086) — Contrôles de scripts/deploy-site.sh, SANS réseau, SANS GitHub, SANS rien
# pousser vers un vrai remote : tout se passe dans des dépôts temporaires et des dépôts nus
# locaux jetables. Les refus avant réseau (arbre sale, mauvais remote, paquet interdit) sont
# rejoués avec GIT_ALLOW_PROTOCOL=file : même si une garde était cassée, git ne pourrait pas
# joindre https ni ssh.
#
# Usage : bash scripts/test-deploy-site.sh
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCRIPT="${DEPLOY_SITE_SCRIPT:-${ROOT}/scripts/deploy-site.sh}" # the override serves mutate-deploy-site.py
T="$(mktemp -d "${TMPDIR:-/tmp}/locamail-deploy-test.XXXXXX")"
T="$(cd "${T}" && pwd -P)"
trap 'rm -rf "${T}"' EXIT
PASS=0
FAIL=0

check() { # check <libellé> <commande...>
  local label=$1
  shift
  if "$@" > /dev/null 2>&1; then
    PASS=$((PASS + 1))
    echo "  ok   ${label}"
  else
    FAIL=$((FAIL + 1))
    echo "  FAIL ${label}"
  fi
}
eq() { [[ "$1" == "$2" ]]; }
has() { [[ "$1" == *"$2"* ]]; }
hasnt() { [[ "$1" != *"$2"* ]]; }

export GIT_ALLOW_PROTOCOL=file
export GIT_CONFIG_GLOBAL=/dev/null
export GIT_CONFIG_SYSTEM=/dev/null
export GIT_TERMINAL_PROMPT=0
export GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=test@example.invalid GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=test@example.invalid

new_repo() { # new_repo <nom> : dépôt source propre avec une copie du script
  local r="${T}/$1"
  mkdir -p "${r}/scripts"
  cp "${SCRIPT}" "${r}/scripts/deploy-site.sh"
  # Stand-in for the real build: the package it "builds" is the valid minimal one.
  cat > "${r}/scripts/build-site-ovh.sh" <<'STUB'
#!/usr/bin/env bash
out="$1"
mkdir -p "${out}/site/_lib"
printf '<div id="root"></div>\n' > "${out}/site/index.html"
printf 'Options -Indexes\n' > "${out}/site/.htaccess"
printf '<?php // altcha\n' > "${out}/site/altcha.php"
printf '<?php // ping\n' > "${out}/site/install-ping.php"
printf '<?php // common\n' > "${out}/site/_lib/common.php"
printf '<?php // lib\n' > "${out}/site/_lib/altcha.php"
printf 'Require all denied\n' > "${out}/site/_lib/.htaccess"
STUB
  printf 'dist-ovh/\n' > "${r}/.gitignore"
  git -C "${r}" init --quiet -b main
  printf 'source\n' > "${r}/README"
  git -C "${r}" add -A
  git -C "${r}" commit --quiet -m "source"
  printf '%s' "${r}"
}
new_package() { # new_package <dossier> : paquet minimal valide
  local p=$1
  mkdir -p "${p}/_lib" "${p}/assets"
  printf '<div id="root"></div>\n' > "${p}/index.html"
  printf 'Options -Indexes\n' > "${p}/.htaccess"
  printf '<?php // altcha\n' > "${p}/altcha.php"
  printf '<?php // ping\n' > "${p}/install-ping.php"
  printf '<?php // common\n' > "${p}/_lib/common.php"
  printf '<?php // lib\n' > "${p}/_lib/altcha.php"
  printf 'Require all denied\n' > "${p}/_lib/.htaccess"
  printf 'body{}\n' > "${p}/assets/app-abc.css"
  printf 'Content-Security-Policy: default-src self\n' > "${p}/_headers"
}
run() { # run <repo> <args...> : sortie et code dans OUT / RC
  local repo=$1
  shift
  OUT="$(cd "${repo}" && bash scripts/deploy-site.sh "$@" 2>&1)"
  RC=$?
}
tip_of() { git -C "$1" rev-parse -q --verify "refs/heads/locamail" 2> /dev/null || true; }

echo "== Fonctions pures (adresse du dépôt de publication, nettoyage des identifiants)"
# shellcheck disable=SC1090
source "${SCRIPT}"
set +e +u +o pipefail # the sourced script sets strict mode; the test reports its own failures
for u in \
  "https://github.com/Peps-Development/peps-site-internet.git" \
  "https://github.com/Peps-Development/peps-site-internet" \
  "https://github.com/Peps-Development/peps-site-internet.git/" \
  "https://x-access-token:abc123@github.com/Peps-Development/peps-site-internet.git" \
  "https://user@github.com/Peps-Development/peps-site-internet.git" \
  "git@github.com:Peps-Development/peps-site-internet.git" \
  "ssh://git@github.com/Peps-Development/peps-site-internet.git"; do
  check "adresse acceptée : $(printf '%s' "${u}" | url_scrub)" is_site_remote_url "${u}"
done
for u in \
  "" \
  "https://github.com/Peps-Development/locamail-app.git" \
  "https://github.com/Peps-Development/peps-site-internet-2.git" \
  "https://github.com/Peps-Development/peps-site-internet.git.evil.example/x" \
  "https://github.com/Peps-Development/peps-site-internet.git/extra" \
  "https://github.com/other/peps-site-internet.git" \
  "https://github.com.evil.example/Peps-Development/peps-site-internet.git" \
  "https://evil.example/github.com/Peps-Development/peps-site-internet.git" \
  "http://github.com/Peps-Development/peps-site-internet.git" \
  "https://gitlab.com/Peps-Development/peps-site-internet.git" \
  "https://github.com/peps-development/peps-site-internet.git" \
  "git@github.com:other/peps-site-internet.git" \
  "git@evil.example:Peps-Development/peps-site-internet.git" \
  "/tmp/peps-site-internet.git" \
  "file:///tmp/peps-site-internet.git" \
  "https://a@b@github.com/Peps-Development/peps-site-internet.git" \
  "evil-https://github.com/Peps-Development/peps-site-internet.git" \
  "ftp://h/https://github.com/Peps-Development/peps-site-internet.git" \
  "evil-git@github.com:Peps-Development/peps-site-internet.git"; do
  check "adresse refusée : ${u:-<vide>}" bash -c "! (source '${SCRIPT}'; is_site_remote_url '${u}')"
done
SCRUBBED="$(printf 'fatal: unable to access https://user:ghp_secretsecretsecret123@github.com/x.git/ et git push https://tok@github.com/y' | url_scrub)"
check "url_scrub retire user:jeton@ de toute adresse" bash -c "[[ '${SCRUBBED}' != *ghp_secret* && '${SCRUBBED}' != *tok@* && '${SCRUBBED}' == *'https://github.com/x.git/'* ]]"
check "le script ne contient aucune option de force (--force, -f, +refs, --mirror, --delete)" bash -c "! grep -vE '^\\s*#' '${SCRIPT}' | grep -E -- '(--force|--mirror|--delete|push[^|]* -f |[\" ]\\+refs|\\+HEAD)'"
check "aucun refspec du script ne commence par + (envoi forcé), push ni essai d'envoi" bash -c "! grep -vE '^\\s*#' '${SCRIPT}' | grep -E 'push' | grep -E '[\" =]\\+'"
check "le script lance git push une seule fois, sans option de force" bash -c "[[ \$(grep -vE '^\\s*#' '${SCRIPT}' | grep -c 'push --quiet') == 1 ]]"
check "bash -n sur deploy-site.sh" bash -n "${SCRIPT}"

echo "== Répétition : première publication sur un dépôt nu jetable (AC-086)"
R="$(new_repo r1)"
new_package "${T}/pkg1"
BARE="${T}/bare1.git"
git init --bare --quiet "${BARE}"
SHA1="$(git -C "${R}" rev-parse HEAD)"
run "${R}" --rehearse --package "${T}/pkg1"
FIRST_OUT=$OUT
check "--rehearse sur un arbre propre → code 0" eq "${RC}" "0"
LOCAMAIL_REHEARSE_REPO="${BARE}" run "${R}" --rehearse --package "${T}/pkg1"
check "avec un dépôt nu fourni → code 0" eq "${RC}" "0"
TIP1="$(tip_of "${BARE}")"
check "la branche locamail existe dans le dépôt nu" bash -c "[[ -n '${TIP1}' ]]"
check "le premier commit est orphelin (aucun parent)" eq "$(git -C "${BARE}" rev-list --parents -n 1 "${TIP1}" | wc -w | tr -d ' ')" "1"
check "le message porte la trace Source-Commit: <sha du commit source>" has "$(git -C "${BARE}" log -1 --format=%B "${TIP1}")" "Source-Commit: ${SHA1}"
check "la trace se lit comme un trailer git" eq "$(git -C "${BARE}" log -1 --format='%(trailers:key=Source-Commit,valueonly=true)' "${TIP1}" | tr -d '\n ')" "${SHA1}"
mkdir "${T}/export1"
git -C "${BARE}" archive "${TIP1}" | tar -x -C "${T}/export1"
check "la racine de la branche est exactement le contenu du paquet (hors _headers)" eq "$(diff -r "${T}/export1" "${T}/pkg1")" "Only in ${T}/pkg1: _headers"
check "index.html, .htaccess, altcha.php, install-ping.php, _lib/ sont à la racine" bash -c "cd '${T}/export1' && [[ -f index.html && -f .htaccess && -f altcha.php && -f install-ping.php && -f _lib/common.php && -f _lib/altcha.php && -f _lib/.htaccess ]]"
check "_headers (fichier d'hébergeur statique) n'est pas publié" bash -c "[[ ! -e '${T}/export1/_headers' ]]"
check "aucun répertoire de premier niveau en trop (pas de site/, public/)" bash -c "[[ \"\$(ls -A '${T}/export1' | LC_ALL=C sort | tr '\n' ' ')\" == '.htaccess _lib altcha.php assets index.html install-ping.php ' ]]"
check "le rapport de répétition annonce la branche orpheline" has "${FIRST_OUT}" "orpheline"
check "le rapport de répétition annonce le contenu identique au paquet" has "${FIRST_OUT}" "identiques au paquet"
check "le dépôt source n'a reçu aucun remote ni aucun changement" bash -c "[[ -z \"\$(git -C '${R}' remote)\" && -z \"\$(git -C '${R}' status --porcelain)\" ]]"

echo "== Répétition : même paquet une seconde fois → rien à publier"
LOCAMAIL_REHEARSE_REPO="${BARE}" run "${R}" --rehearse --package "${T}/pkg1"
check "code 0" eq "${RC}" "0"
check "message « Rien à publier »" has "${OUT}" "Rien à publier"
check "le sommet de la branche n'a pas bougé" eq "$(tip_of "${BARE}")" "${TIP1}"

echo "== Répétition : paquet modifié et nouveau commit source → un commit de plus, jamais forcé"
printf 'body{color:red}\n' > "${T}/pkg1/assets/app-def.css"
git -C "${R}" commit --quiet --allow-empty -m "second"
SHA2="$(git -C "${R}" rev-parse HEAD)"
LOCAMAIL_REHEARSE_REPO="${BARE}" run "${R}" --rehearse --package "${T}/pkg1"
check "code 0" eq "${RC}" "0"
TIP2="$(tip_of "${BARE}")"
check "la branche a avancé" bash -c "[[ '${TIP2}' != '${TIP1}' ]]"
check "le nouveau commit a pour seul parent l'ancien sommet (avance rapide)" eq "$(git -C "${BARE}" rev-list --parents -n 1 "${TIP2}" | cut -d' ' -f2-)" "${TIP1}"
check "l'ancien commit est toujours un ancêtre (historique conservé)" git -C "${BARE}" merge-base --is-ancestor "${TIP1}" "${TIP2}"
check "la trace Source-Commit du second commit est le nouveau commit source" eq "$(git -C "${BARE}" log -1 --format='%(trailers:key=Source-Commit,valueonly=true)' "${TIP2}" | tr -d '\n ')" "${SHA2}"
check "la branche compte deux commits, un seul orphelin" bash -c "[[ \$(git -C '${BARE}' rev-list --count '${TIP2}') == 2 && \$(git -C '${BARE}' rev-list --max-parents=0 '${TIP2}' | wc -l | tr -d ' ') == 1 ]]"

echo "== Répétition : le dépôt distant a déjà une autre histoire sur locamail → on s'y ajoute sans la réécrire"
R2="$(new_repo r2)"
BARE2="${T}/bare2.git"
git init --bare --quiet "${BARE2}"
PRE="${T}/pre"
git init --quiet -b locamail "${PRE}"
printf 'ancien\n' > "${PRE}/index.html"
git -C "${PRE}" add -A
git -C "${PRE}" commit --quiet -m "publication précédente"
git -C "${PRE}" push --quiet "${BARE2}" locamail:locamail
PRE_TIP="$(tip_of "${BARE2}")"
LOCAMAIL_REHEARSE_REPO="${BARE2}" run "${R2}" --rehearse --package "${T}/pkg1"
check "code 0" eq "${RC}" "0"
check "l'histoire préexistante est conservée : l'ancien sommet est un ancêtre" git -C "${BARE2}" merge-base --is-ancestor "${PRE_TIP}" "$(tip_of "${BARE2}")"
check "le nouveau commit est directement au-dessus de l'ancien sommet" eq "$(git -C "${BARE2}" rev-list --parents -n 1 "$(tip_of "${BARE2}")" | cut -d' ' -f2-)" "${PRE_TIP}"

echo "== Répétition : un .gitignore du paquet n'écarte aucun fichier publié"
R6="$(new_repo r6)"
new_package "${T}/pkg6"
printf 'assets/*.css\n' > "${T}/pkg6/.gitignore"
BARE6="${T}/bare6.git"
git init --bare --quiet "${BARE6}"
LOCAMAIL_REHEARSE_REPO="${BARE6}" run "${R6}" --rehearse --package "${T}/pkg6"
check "code 0" eq "${RC}" "0"
check "le fichier ignoré par le paquet est publié" bash -c "git -C '${BARE6}' ls-tree -r --name-only locamail | grep -qx 'assets/app-abc.css'"

echo "== Garde-fous : une branche distante qui porte l'historique du code source est refusée"
R7="$(new_repo r7)"
BARE7="${T}/bare7.git"
git init --bare --quiet "${BARE7}"
git -C "${R7}" push --quiet "${BARE7}" main:locamail
SRC_TIP="$(tip_of "${BARE7}")"
LOCAMAIL_REHEARSE_REPO="${BARE7}" run "${R7}" --rehearse --package "${T}/pkg1"
check "branche = historique du code source → refus (code 65)" eq "${RC}" "65"
check "  … message : partage son historique" has "${OUT}" "partage son historique"
check "  … la branche distante n'a pas bougé" eq "$(tip_of "${BARE7}")" "${SRC_TIP}"

echo "== Garde-fous : rien n'est publié dans les cas interdits (AC-086)"
refused() { # refused <libellé> <attendu dans le message> : après un run déjà fait
  check "$1 → refus (code 65)" eq "${RC}" "65"
  check "$1 → message : $2" has "${OUT}" "$2"
}
R3="$(new_repo r3)"
new_package "${T}/pkg3"
BARE3="${T}/bare3.git"
git init --bare --quiet "${BARE3}"
reh() { LOCAMAIL_REHEARSE_REPO="${BARE3}" run "${R3}" --rehearse --package "${1:-${T}/pkg3}"; }
nothing_published() { check "$1 → aucune branche créée dans le dépôt nu" eq "$(tip_of "${BARE3}")" ""; }

printf 'modif\n' >> "${R3}/README"
reh
refused "arbre source avec une modification non commitée" "n'est pas propre"
nothing_published "arbre sale"
git -C "${R3}" checkout --quiet -- README
printf 'x\n' > "${R3}/nouveau.txt"
reh
refused "arbre source avec un fichier non suivi" "n'est pas propre"
nothing_published "fichier non suivi"
rm -f "${R3}/nouveau.txt"
git -C "${R3}" status --porcelain | grep -q . && echo "  (arbre pas nettoyé)" >&2

for f in "LocaMail.dmg" ".env" ".env.local" "altcha.key" "cle.pem" "id_rsa" "config.php" "config.example.php" "altcha-used.txt" "install-count.txt" "certificat.p12"; do
  new_package "${T}/pkgx"
  printf 'contenu\n' > "${T}/pkgx/${f}"
  reh "${T}/pkgx"
  refused "paquet contenant ${f}" "ne doit jamais être publié"
  nothing_published "paquet avec ${f}"
  rm -rf "${T}/pkgx"
done
new_package "${T}/pkgx"
mkdir -p "${T}/pkgx/assets/sous" && printf 'x' > "${T}/pkgx/assets/sous/LocaMail.dmg"
reh "${T}/pkgx"
refused "paquet avec un .dmg dans un sous-dossier" "ne doit jamais être publié"
rm -rf "${T}/pkgx"
new_package "${T}/pkgx"
git init --quiet "${T}/pkgx/imbrique"
reh "${T}/pkgx"
refused "paquet avec un dépôt git imbriqué" "ne doit jamais être publié"
rm -rf "${T}/pkgx"
new_package "${T}/pkgx"
printf -- '-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n' > "${T}/pkgx/assets/note.txt"
reh "${T}/pkgx"
refused "paquet avec un bloc de clé privée" "clé privée"
rm -rf "${T}/pkgx"
new_package "${T}/pkgx"
printf 'const t = "ghp_%s";\n' "abcdefghijklmnopqrstuvwxyz0123456789" > "${T}/pkgx/assets/app.js"
reh "${T}/pkgx"
refused "paquet avec un jeton d'accès GitHub" "jeton"
rm -rf "${T}/pkgx"
new_package "${T}/pkgx"
printf 'script-src https://challenges.cloudflare.com\n' > "${T}/pkgx/.htaccess"
reh "${T}/pkgx"
refused "paquet qui mentionne Cloudflare" "Cloudflare"
rm -rf "${T}/pkgx"
new_package "${T}/pkgx"
rm "${T}/pkgx/index.html"
reh "${T}/pkgx"
refused "paquet sans index.html (site non construit)" "incomplet"
rm -rf "${T}/pkgx"
reh "${T}/inexistant"
refused "paquet introuvable" "introuvable"
nothing_published "tous les cas ci-dessus"

echo "== Garde-fous du remote (publication réelle, avant tout réseau)"
real() { # real <repo> : lance sans --rehearse, sans terminal
  run "$1"
}
R4="$(new_repo r4)"
real "${R4}"
check "aucun remote « site » → refus" eq "${RC}" "65"
check "message : ajoutez le remote" has "${OUT}" "pas de remote nommé"
for bad in \
  "https://github.com/Peps-Development/locamail-app.git" \
  "https://github.com/evil/peps-site-internet.git" \
  "https://github.com.evil.example/Peps-Development/peps-site-internet.git" \
  "https://user:secrettoken123@github.com/Peps-Development/other.git" \
  "${T}/bare1.git"; do
  git -C "${R4}" remote remove site 2> /dev/null
  git -C "${R4}" remote add site "${bad}"
  real "${R4}"
  check "remote « site » = $(printf '%s' "${bad}" | url_scrub) → refus (code 65)" eq "${RC}" "65"
  check "  … message « ne vise pas Peps-Development/peps-site-internet »" has "${OUT}" "ne vise pas Peps-Development/peps-site-internet"
  check "  … le jeton éventuel n'apparaît pas dans la sortie" hasnt "${OUT}" "secrettoken123"
done
git -C "${R4}" remote remove site
git -C "${R4}" remote add site "https://github.com/Peps-Development/peps-site-internet.git"
git -C "${R4}" remote set-url --push site "https://github.com/Peps-Development/autre-depot.git"
real "${R4}"
check "adresse d'envoi différente de l'adresse de lecture → refus" eq "${RC}" "65"
check "  … message sur l'adresse d'envoi" has "${OUT}" "adresse d'envoi"
git -C "${R4}" remote remove site
git -C "${R4}" remote add site "https://user:tokenxyz789@github.com/Peps-Development/peps-site-internet.git"
real "${R4}"
check "bon remote, sans terminal → arrêt avant le réseau (code 1), rien n'est envoyé" eq "${RC}" "1"
check "  … message : terminal interactif requis" has "${OUT}" "terminal interactif"
check "  … le jeton du remote n'apparaît pas dans la sortie" hasnt "${OUT}" "tokenxyz789"
check "  … aucune lecture du remote n'a eu lieu avant la confirmation" hasnt "${OUT}" "lecture de la branche"
check "  … le paquet construit a bien été contrôlé avant la question" has "${OUT}" "paquet contrôlé"
printf 'sale\n' >> "${R4}/README"
real "${R4}"
check "bon remote mais arbre sale → refus (code 65), avant tout" eq "${RC}" "65"
git -C "${R4}" checkout --quiet -- README

echo "== Options"
real_args() { run "${R4}" "$@"; }
real_args --package "${T}/pkg1"
check "--package sans --rehearse → refus" eq "${RC}" "2"
real_args --inconnue
check "option inconnue → refus" eq "${RC}" "2"
LOCAMAIL_REHEARSE_REPO="${BARE}" run "${R4}"
check "LOCAMAIL_REHEARSE_REPO sans --rehearse → refus" eq "${RC}" "2"
LOCAMAIL_REHEARSE_REPO="relatif.git" run "${R4}" --rehearse --package "${T}/pkg1"
check "dépôt de répétition non absolu → refus" eq "${RC}" "2"
LOCAMAIL_REHEARSE_REPO="${T}" run "${R4}" --rehearse --package "${T}/pkg1"
check "dépôt de répétition qui n'est pas un dépôt nu → refus" eq "${RC}" "2"

echo
if ((FAIL == 0)); then
  echo "PASS — ${PASS} contrôles réussis, 0 échec"
  exit 0
fi
echo "FAIL — ${PASS} réussis, ${FAIL} échec(s)"
exit 1
