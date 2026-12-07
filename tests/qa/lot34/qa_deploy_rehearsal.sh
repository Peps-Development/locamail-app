#!/usr/bin/env bash
# LOT-34 QA (AC-086) — Répétition de scripts/deploy-site.sh sur un dépôt nu LOCAL jetable qui
# imite le cas réel de D-033 : la branche orpheline `locamail` EXISTE DÉJÀ dans
# peps-site-internet avec un commit de page d'attente, et d'autres branches de sites voisins
# y vivent. La publication doit s'ajouter par-dessus (avance rapide), sans forcer.
#
#   bash tests/qa/lot34/qa_deploy_rehearsal.sh
#
# Exige un arbre propre (le script de publication le refuse sinon). Aucun push réel : tout le
# transport est limité au protocole `file` (GIT_ALLOW_PROTOCOL=file), donc tout accès https
# ou ssh échouerait. Le dépôt de travail n'est jamais modifié (pas de remote ajouté).
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd -P)"
DEPLOY="${ROOT}/scripts/deploy-site.sh"
W="$(mktemp -d "${TMPDIR:-/tmp}/locamail-qa-deploy.XXXXXX")"
W="$(cd "${W}" && pwd -P)"
trap 'rm -rf "${W}"' EXIT
export GIT_ALLOW_PROTOCOL=file
export GIT_TERMINAL_PROMPT=0

PASS=0
FAIL=0
check() { # check <libellé> <commande...>
  local label="$1"; shift
  if "$@" >/dev/null 2>&1; then PASS=$((PASS + 1)); echo "  ok   ${label}"; else FAIL=$((FAIL + 1)); echo "  FAIL ${label}"; fi
}
eq() { [[ "$1" == "$2" ]] || { echo "obtenu '$1', attendu '$2'" >&2; return 1; }; }
has() { [[ "$1" == *"$2"* ]]; }
hasnt() { [[ "$1" != *"$2"* ]]; }

echo "== État de départ du dépôt de travail"
check "arbre propre (condition de la répétition)" bash -c "[[ -z \"\$(git -C '${ROOT}' status --porcelain --untracked-files=normal)\" ]]"
REMOTES_BEFORE="$(git -C "${ROOT}" remote -v)"
HEAD_SHA="$(git -C "${ROOT}" rev-parse HEAD)"
echo "  commit source : ${HEAD_SHA}"

echo "== Dépôt nu jeté qui imite peps-site-internet (D-033)"
BARE="${W}/peps-site-internet.git"
git init --bare --quiet -b main "${BARE}"
SEED="${W}/seed"
git init --quiet -b locamail "${SEED}"
git -C "${SEED}" config user.name "Seed"; git -C "${SEED}" config user.email "seed@example.invalid"
cat > "${SEED}/index.html" <<'EOF'
<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="robots" content="noindex"><title>LocaMail</title></head><body><p>Le site arrive très bientôt</p></body></html>
EOF
printf 'User-agent: *\nDisallow: /\n' > "${SEED}/robots.txt"
git -C "${SEED}" add -A && git -C "${SEED}" commit --quiet -m "Page d'attente (commit de D-033)"
WAIT_SHA="$(git -C "${SEED}" rev-parse HEAD)"
git -C "${SEED}" push --quiet "${BARE}" locamail:locamail
# une branche d'un autre site du même dépôt : ne doit jamais bouger
git -C "${SEED}" checkout --quiet --orphan chloe
git -C "${SEED}" rm -rfq . && echo "autre site" > "${SEED}/index.html"
git -C "${SEED}" add -A && git -C "${SEED}" commit --quiet -m "autre site"
OTHER_SHA="$(git -C "${SEED}" rev-parse HEAD)"
git -C "${SEED}" push --quiet "${BARE}" chloe:chloe
# garde-fou côté « serveur » : journal de chaque envoi + refus de toute non-avance rapide
cat > "${BARE}/hooks/pre-receive" <<'EOF'
#!/bin/sh
while read old new ref; do
  echo "$old $new $ref" >> "$GIT_DIR/push-log.txt"
  if [ "$old" != "0000000000000000000000000000000000000000" ] && ! git merge-base --is-ancestor "$old" "$new"; then
    echo "REFUS serveur : non avance rapide sur $ref" >&2
    exit 1
  fi
done
EOF
chmod +x "${BARE}/hooks/pre-receive"
check "le dépôt nu a bien la branche locamail à son commit d'attente" eq "$(git -C "${BARE}" rev-parse refs/heads/locamail)" "${WAIT_SHA}"
check "le commit d'attente est une racine (orphelin)" eq "$(git -C "${BARE}" rev-list --max-parents=0 refs/heads/locamail)" "${WAIT_SHA}"

echo "== Première publication : par-dessus la branche existante, sans forcer"
export LOCAMAIL_REHEARSE_REPO="${BARE}"
GIT_TRACE="${W}/run1.trace" bash "${DEPLOY}" --rehearse > "${W}/run1.out" 2> "${W}/run1.err"
RC=$?
check "deploy-site.sh --rehearse : code de sortie 0" eq "${RC}" "0"
TIP1="$(git -C "${BARE}" rev-parse refs/heads/locamail)"
check "la branche a avancé (nouveau commit)" bash -c "[[ '${TIP1}' != '${WAIT_SHA}' ]]"
check "le commit de publication a pour UNIQUE parent le commit d'attente" eq "$(git -C "${BARE}" log -1 --format=%P "${TIP1}")" "${WAIT_SHA}"
check "le commit d'attente est un ancêtre du sommet (avance rapide, histoire conservée)" git -C "${BARE}" merge-base --is-ancestor "${WAIT_SHA}" "${TIP1}"
check "la branche compte 2 commits, une seule racine : le commit d'attente" bash -c "[[ \"\$(git -C '${BARE}' rev-list --count refs/heads/locamail)\" == 2 && \"\$(git -C '${BARE}' rev-list --max-parents=0 refs/heads/locamail)\" == '${WAIT_SHA}' ]]"
check "la branche d'un autre site n'a pas bougé" eq "$(git -C "${BARE}" rev-parse refs/heads/chloe)" "${OTHER_SHA}"
MSG="$(git -C "${BARE}" log -1 --format=%B "${TIP1}")"
check "le message porte la trace « Source-Commit: <sha complet> » du commit source" has "${MSG}" "Source-Commit: ${HEAD_SHA}"
check "le serveur n'a reçu qu'un envoi : de l'ancien sommet vers le nouveau, sur refs/heads/locamail" eq "$(cat "${BARE}/push-log.txt")" "${WAIT_SHA} ${TIP1} refs/heads/locamail"
check "aucune option de force dans les commandes git tracées (--force, -f, +refspec, --mirror, --delete)" bash -c "! grep -E 'git.* push' '${W}/run1.trace' | grep -qE -- '(--force|--force-with-lease| -f |\\+refs|\\+[0-9a-f]{7,}:|--mirror|--delete)'"
check "la trace montre bien un push (le contrôle ci-dessus n'est pas vide)" bash -c "grep -E 'git.* push' '${W}/run1.trace' | grep -q 'refs/heads/locamail'"

echo "== Contenu de la branche = le paquet, rien de l'ancien contenu, rien d'interdit"
rm -rf "${W}/tip1" && mkdir "${W}/tip1" && git -C "${BARE}" archive "${TIP1}" | tar -x -C "${W}/tip1"
PKG="${ROOT}/dist-ovh/site"
check "le paquet construit existe" test -f "${PKG}/index.html"
check "même liste de fichiers que le paquet (hors _headers, non publié)" bash -c "diff <(cd '${W}/tip1' && find . -type f | sort) <(cd '${PKG}' && find . -type f ! -name _headers ! -name .DS_Store | sort)"
check "même contenu octet pour octet" bash -c "diff -r -x _headers -x .DS_Store '${W}/tip1' '${PKG}'"
check "racine de la branche = racine du site : index.html, .htaccess, altcha.php, install-ping.php, _lib/ à plat" bash -c "cd '${W}/tip1' && test -f index.html && test -f .htaccess && test -f altcha.php && test -f install-ping.php && test -f _lib/common.php && test -f _lib/altcha.php && test -f _lib/.htaccess && ! test -d site"
check "la page d'attente a disparu (robots.txt d'attente supprimé)" bash -c "! test -e '${W}/tip1/robots.txt' && ! grep -rq 'Le site arrive' '${W}/tip1'"
check "aucun .dmg, .env, clé, config.php, registre, compteur, dépôt imbriqué" bash -c "[[ -z \"\$(find '${W}/tip1' \\( -name '*.dmg' -o -name '.env*' -o -name '*.key' -o -name '*.pem' -o -name 'config*.php' -o -name 'altcha-used.txt' -o -name 'install-count.txt' -o -name '.git*' \\))\" ]]"
check "aucune mention de Cloudflare, Turnstile, siteverify dans la branche" bash -c "! grep -rIiE 'cloudflare|turnstile|siteverify' '${W}/tip1'"
check "aucune clé privée ni jeton GitHub dans la branche" bash -c "! grep -rIE -- '-----BEGIN [A-Z ]*PRIVATE KEY|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_' '${W}/tip1'"
check "le fichier .dmg n'est pas dans l'historique de la branche (aucun blob > 5 Mo)" bash -c "[[ -z \"\$(git -C '${BARE}' rev-list --objects refs/heads/locamail | git -C '${BARE}' cat-file --batch-check='%(objectsize) %(rest)' | awk '\$1 > 5000000')\" ]]"
check "les remotes du dépôt de travail sont inchangés (aucun remote ajouté, aucun push)" eq "$(git -C "${ROOT}" remote -v)" "${REMOTES_BEFORE}"
check "le dépôt de travail n'a pas bougé (HEAD identique, arbre propre)" bash -c "[[ \"\$(git -C '${ROOT}' rev-parse HEAD)\" == '${HEAD_SHA}' && -z \"\$(git -C '${ROOT}' status --porcelain --untracked-files=normal)\" ]]"
check "le rapport de répétition annonce l'identité avec le paquet" has "$(cat "${W}/run1.out")" "identiques au paquet"

echo "== Deuxième passage identique : rien à publier"
bash "${DEPLOY}" --rehearse > "${W}/run2.out" 2>&1; RC=$?
check "code 0" eq "${RC}" "0"
check "« Rien à publier »" has "$(cat "${W}/run2.out")" "Rien à publier"
check "la branche n'a pas bougé et le serveur n'a reçu aucun nouvel envoi" bash -c "[[ \"\$(git -C '${BARE}' rev-parse refs/heads/locamail)\" == '${TIP1}' && \"\$(wc -l < '${BARE}/push-log.txt' | tr -d ' ')\" == 1 ]]"

echo "== Paquet modifié : une deuxième publication s'empile (3 commits, toujours en avance rapide)"
cp -R "${PKG}" "${W}/pkg2" && echo "ajout QA" > "${W}/pkg2/humans.txt"
bash "${DEPLOY}" --rehearse --package "${W}/pkg2" > "${W}/run3.out" 2>&1; RC=$?
check "code 0" eq "${RC}" "0"
TIP3="$(git -C "${BARE}" rev-parse refs/heads/locamail)"
check "le nouveau sommet a pour parent la première publication" eq "$(git -C "${BARE}" log -1 --format=%P "${TIP3}")" "${TIP1}"
check "la branche compte 3 commits, toujours une seule racine (le commit d'attente)" bash -c "[[ \"\$(git -C '${BARE}' rev-list --count refs/heads/locamail)\" == 3 && \"\$(git -C '${BARE}' rev-list --max-parents=0 refs/heads/locamail)\" == '${WAIT_SHA}' ]]"
check "le fichier ajouté est publié" bash -c "git -C '${BARE}' cat-file -e '${TIP3}:humans.txt'"
check "le serveur (qui refuse toute non-avance rapide) a accepté les deux envois" eq "$(wc -l < "${BARE}/push-log.txt" | tr -d ' ')" "2"

echo "== Fichiers d'hébergeur statique (_headers) et .DS_Store : jamais publiés, même présents dans le paquet"
rm -rf "${W}/pkg3" && cp -R "${W}/pkg2" "${W}/pkg3" && echo "/*" > "${W}/pkg3/_headers" && echo x > "${W}/pkg3/.DS_Store" && echo x > "${W}/pkg3/assets/.DS_Store"
bash "${DEPLOY}" --rehearse --package "${W}/pkg3" > "${W}/run4.out" 2>&1; RC=$?
check "paquet avec _headers et .DS_Store : code 0" eq "${RC}" "0"
check "…ils sont écartés : l'arbre est celui déjà publié (« Rien à publier »), la branche n'a pas bougé" bash -c "grep -q 'Rien à publier' '${W}/run4.out' && [[ \"\$(git -C '${BARE}' rev-parse refs/heads/locamail)\" == '${TIP3}' ]]"
check "…et la branche ne contient ni _headers ni .DS_Store" bash -c "! git -C '${BARE}' ls-tree -r --name-only refs/heads/locamail | grep -qE '(^|/)(_headers|\.DS_Store)\$'"

echo "== Refus : rien n'est écrit sur le dépôt distant dans chacun de ces cas"
refuse_case() { # refuse_case <libellé> <code attendu> <motif du message> <commande...>
  local label="$1" want="$2" pat="$3"; shift 3
  local before out rc
  before="$(git -C "${BARE}" for-each-ref --format='%(refname) %(objectname)' | sort)"
  out="$("$@" 2>&1)"; rc=$?
  check "${label} : code ${want}" eq "${rc}" "${want}"
  check "${label} : message « ${pat} »" has "${out}" "${pat}"
  check "${label} : le dépôt distant n'a pas changé" eq "$(git -C "${BARE}" for-each-ref --format='%(refname) %(objectname)' | sort)" "${before}"
}
touch "${ROOT}/QA-FICHIER-NON-SUIVI.tmp"
refuse_case "fichier non suivi dans l'arbre source" 65 "pas propre" bash "${DEPLOY}" --rehearse
rm -f "${ROOT}/QA-FICHIER-NON-SUIVI.tmp"
for bad in "LocaMail.dmg" ".env" "altcha.key" "config.php" "altcha-used.txt" "install-count.txt" "id_rsa" "assets/LocaMail.dmg" "assets/.env" "_lib/config.php" "_lib/altcha.key" "assets/secret.pem"; do
  rm -rf "${W}/pkgbad" && cp -R "${PKG}" "${W}/pkgbad" && echo "x" > "${W}/pkgbad/${bad}"
  refuse_case "paquet contenant ${bad}" 65 "ne doit jamais être publié" bash "${DEPLOY}" --rehearse --package "${W}/pkgbad"
done
rm -rf "${W}/pkgbad" && cp -R "${PKG}" "${W}/pkgbad" && echo "https://challenges.cloudflare.com/turnstile/v0/api.js" > "${W}/pkgbad/assets/note-QA.txt"
refuse_case "paquet mentionnant Cloudflare" 65 "Cloudflare" bash "${DEPLOY}" --rehearse --package "${W}/pkgbad"
rm -rf "${W}/pkgbad" && cp -R "${PKG}" "${W}/pkgbad" && printf -- '-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n' > "${W}/pkgbad/notes.txt"
refuse_case "paquet contenant une clé privée" 65 "clé privée" bash "${DEPLOY}" --rehearse --package "${W}/pkgbad"
rm -rf "${W}/pkgbad" && cp -R "${PKG}" "${W}/pkgbad" && rm "${W}/pkgbad/altcha.php"
refuse_case "paquet incomplet (altcha.php absent)" 65 "incomplet" bash "${DEPLOY}" --rehearse --package "${W}/pkgbad"
rm -rf "${W}/pkgbad" && cp -R "${PKG}" "${W}/pkgbad" && mkdir "${W}/pkgbad/.git"
refuse_case "paquet contenant un dépôt imbriqué (.git)" 65 "ne doit jamais être publié" bash "${DEPLOY}" --rehearse --package "${W}/pkgbad"
refuse_case "--package sans --rehearse" 2 "--package n'existe qu'avec --rehearse" bash "${DEPLOY}" --package "${PKG}"
refuse_case "option de force inconnue" 2 "option inconnue" bash "${DEPLOY}" --force
refuse_case "option --force-with-lease inconnue" 2 "option inconnue" bash "${DEPLOY}" --rehearse --force-with-lease

echo "== Branche distante qui partage l'histoire du code source : refus"
BARE2="${W}/mauvais.git"
git init --bare --quiet "${BARE2}"
git -C "${ROOT}" push --quiet "${BARE2}" "HEAD:refs/heads/locamail" 2>/dev/null
check "(préparation) le dépôt nu contient une branche locamail issue du code source" eq "$(git -C "${BARE2}" rev-parse refs/heads/locamail)" "${HEAD_SHA}"
OUT="$(LOCAMAIL_REHEARSE_REPO="${BARE2}" bash "${DEPLOY}" --rehearse 2>&1)"; RC=$?
check "branche non orpheline : code 65 et message explicite" bash -c "[[ ${RC} == 65 ]]"
check "branche non orpheline : le dépôt distant n'a pas changé" eq "$(git -C "${BARE2}" rev-parse refs/heads/locamail)" "${HEAD_SHA}"
has "${OUT}" "partage son historique" && PASS=$((PASS + 1)) && echo "  ok   message « partage son historique »" || { FAIL=$((FAIL + 1)); echo "  FAIL message « partage son historique »"; }

unset LOCAMAIL_REHEARSE_REPO
echo "== Mode réel (sur un CLONE local jetable, pour poser un remote « site » sans toucher la config du dépôt de travail)"
CL="${W}/clone"
git clone --quiet "${ROOT}" "${CL}" 2>/dev/null
D2="${CL}/scripts/deploy-site.sh"
[[ -d "${ROOT}/site/node_modules" ]] && cp -Rc "${ROOT}/site/node_modules" "${CL}/site/node_modules" 2>/dev/null
check "(préparation) le clone est au même commit, arbre propre" bash -c "[[ \"\$(git -C '${CL}' rev-parse HEAD)\" == '${HEAD_SHA}' && -z \"\$(git -C '${CL}' status --porcelain --untracked-files=normal)\" ]]"
real() { bash "${D2}" < /dev/null 2>&1; }
OUT="$(real)"; RC=$?
check "sans remote « site » : code 65" eq "${RC}" "65"
check "sans remote « site » : le message nomme le remote manquant" has "${OUT}" "remote nommé « site »"
git -C "${CL}" remote add site "https://github.com/Peps-Development/peps-site-internet.git"
for evil in "https://github.com/autre-org/peps-site-internet.git" "https://github.com/Peps-Development/locamail.git" "https://github.com/Peps-Development/peps-site-internet-evil.git" "https://gitlab.com/Peps-Development/peps-site-internet.git" "http://github.com/Peps-Development/peps-site-internet.git" "https://github.com.evil.example/Peps-Development/peps-site-internet.git" "git@github.com:Peps-Development/locamail.git" "${W}/peps-site-internet.git" "https://evil.example/?u=https://github.com/Peps-Development/peps-site-internet.git" "https://github.com/Peps-Development/peps-site-internet.git.evil" "xgit@github.com:Peps-Development/peps-site-internet.git"; do
  git -C "${CL}" remote set-url site "${evil}"
  OUT="$(real)"; RC=$?
  check "remote site=${evil} : code 65 avec « ne vise pas »" bash -c "[[ ${RC} == 65 && \"\$1\" == *'ne vise pas'* ]]" _ "${OUT}"
done
git -C "${CL}" remote set-url site "https://qa-user:SECRET-QA-TOKEN-123@github.com/autre-org/x.git"
OUT="$(real)"; RC=$?
check "remote avec identifiants vers un autre dépôt : refusé (65)" eq "${RC}" "65"
check "…et le jeton du remote n'apparaît pas dans le message (identifiants masqués)" hasnt "${OUT}" "SECRET-QA-TOKEN-123"
git -C "${CL}" remote set-url site "https://github.com/Peps-Development/peps-site-internet.git"
git -C "${CL}" remote set-url --push site "https://github.com/Peps-Development/locamail.git"
OUT="$(real)"; RC=$?
check "adresse d'envoi (pushurl) détournée vers un autre dépôt : code 65 avec « adresse d'envoi »" bash -c "[[ ${RC} == 65 && \"\$1\" == *\"adresse d'envoi\"* ]]" _ "${OUT}"
git -C "${CL}" remote set-url --push site "https://github.com/Peps-Development/peps-site-internet.git"
git -C "${CL}" remote set-url --add --push site "https://github.com/autre-org/second-envoi.git"
OUT="$(real)"; RC=$?
check "deuxième adresse d'envoi détournée : code 65 avec « adresse d'envoi »" bash -c "[[ ${RC} == 65 && \"\$1\" == *\"adresse d'envoi\"* ]]" _ "${OUT}"
git -C "${CL}" remote set-url site "https://github.com/Peps-Development/peps-site-internet.git"
git -C "${CL}" config --unset-all remote.site.pushurl
for good in "https://github.com/Peps-Development/peps-site-internet.git" "git@github.com:Peps-Development/peps-site-internet.git" "ssh://git@github.com/Peps-Development/peps-site-internet.git"; do
  git -C "${CL}" remote set-url site "${good}"
  OUT="$(real)"; RC=$?
  check "bon remote ${good}, sans terminal : code 1 « terminal interactif » (la confirmation précède toute lecture distante)" bash -c "[[ ${RC} == 1 && \"\$1\" == *'terminal interactif'* ]]" _ "${OUT}"
  check "…le script n'a pas tenté de joindre GitHub (aucune erreur de réseau ni d'authentification)" bash -c "[[ \"\$1\" != *'resolve'* && \"\$1\" != *'Permission denied'* && \"\$1\" != *'not allowed'* && \"\$1\" != *'Authentication'* ]]" _ "${OUT}"
done
git -C "${CL}" remote set-url site "https://github.com/Peps-Development/peps-site-internet.git"
cat > "${W}/pty_answer.py" <<'PYEOF'
import os, pty, sys, time, select
answer, script = sys.argv[1], sys.argv[2]
pid, fd = pty.fork()
if pid == 0:
    os.execvp("bash", ["bash", script])
buf = b""
sent = False
deadline = time.time() + 240
while time.time() < deadline:
    r, _, _ = select.select([fd], [], [], 0.5)
    if r:
        try:
            chunk = os.read(fd, 4096)
        except OSError:
            break
        if not chunk:
            break
        buf += chunk
        if not sent and "Tapez".encode() in buf:
            os.write(fd, (answer + "\n").encode())
            sent = True
_, status = os.waitpid(pid, 0)
sys.stdout.write(buf.decode("utf-8", "replace"))
sys.exit(os.waitstatus_to_exitcode(status))
PYEOF
for answer in "non" "" "Publier" "oui" "publié"; do
  OUT="$(python3 -I "${W}/pty_answer.py" "${answer}" "${D2}" 2>&1)"; RC=$?
  check "vraie question posée sur un terminal, réponse « ${answer} » ≠ « publier » : code 1 « annulée », aucun envoi" bash -c "[[ ${RC} == 1 && \"\$1\" == *'publication annulée'* ]]" _ "${OUT}"
done
check "après ces essais : le clone n'a aucune branche locamail distante ni locale, aucun push n'a eu lieu" bash -c "[[ -z \"\$(git -C '${CL}' branch -a --list '*locamail*')\" ]]"
check "les remotes du dépôt de travail sont toujours inchangés" eq "$(git -C "${ROOT}" remote -v)" "${REMOTES_BEFORE}"
check "l'arbre de travail est resté propre" bash -c "[[ -z \"\$(git -C '${ROOT}' status --porcelain --untracked-files=normal)\" ]]"

echo
if ((FAIL == 0)); then echo "PASS — ${PASS} contrôles réussis, 0 échec"; else echo "FAIL — ${PASS} réussis, ${FAIL} échec(s)"; fi
exit $((FAIL == 0 ? 0 : 1))
