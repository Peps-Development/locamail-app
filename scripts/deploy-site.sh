#!/usr/bin/env bash
# LOT-34 (D-032, AC-086) — Publishes the locamail.fr package to the orphan branch
# `locamail` of the private repository Peps-Development/peps-site-internet, which OVH
# pulls (Git integration of the multisite). Modeled on the publication of another
# project of the owner: a plumbing commit whose root is the package, a
# `Source-Commit: <sha>` trailer, a normal push that is never forced, and no
# credential ever written to a log.
#
# Usage:
#   bash scripts/deploy-site.sh --rehearse    full run on a throwaway LOCAL bare repository:
#                                             nothing is pushed, no network, remotes untouched
#   bash scripts/deploy-site.sh               real publication (needs a terminal and the remote
#                                             `site` = the GitHub repository peps-site-internet)
#
# Options (rehearsal only, for tests): --package DIR  publish an already built package
#   instead of running scripts/build-site-ovh.sh; env LOCAMAIL_REHEARSE_REPO=<bare repo>
#   reuses a local bare repository so that several publications can be chained.
#
# Guards (each one is a refusal, exit 65, before anything is written to a remote):
#   - the source tree must be clean (no change, no untracked file);
#   - the remote `site` must be Peps-Development/peps-site-internet on github.com, for
#     fetch AND push addresses (real mode);
#   - the package must hold no .dmg, no .env, no key, no config.php, no registry or counter
#     file, no nested repository, no private-key block or access token, and nothing
#     mentioning Cloudflare or Turnstile (D-032).
#
# One-time setup (human, see site/README.md): `git remote add site
# https://github.com/Peps-Development/peps-site-internet.git` with a credential that can
# write to that repository, then association of the branch `locamail` in the OVH Manager.
set -euo pipefail

SCRIPT_NAME="deploy-site.sh"
PUBLISH_BRANCH="locamail"
PUBLISH_REMOTE_NAME="site"
# Files of the package that are never published (static-host header file: .htaccess carries the policy).
PUBLISH_EXCLUDED="_headers .DS_Store"

refuse() { # <message> [code]
  echo "${SCRIPT_NAME}: $1" >&2
  exit "${2:-65}"
}

# Removes `user:token@` from any address, so that no credential reaches a log or the screen.
url_scrub() { sed -E 's#(://)[^/@[:space:]]+@#\1#g'; }

# The only addresses that count as the publication repository.
is_site_remote_url() { # <url>
  local url=$1
  [[ "${url}" =~ ^https://([^/@[:space:]]+@)?github\.com/Peps-Development/peps-site-internet(\.git)?/?$ ]] && return 0
  [[ "${url}" =~ ^ssh://git@github\.com/Peps-Development/peps-site-internet(\.git)?$ ]] && return 0
  [[ "${url}" =~ ^git@github\.com:Peps-Development/peps-site-internet(\.git)?$ ]] && return 0
  return 1
}

# git_run <label> <args...>: runs git in the source repository, output scrubbed of credentials,
# printed only on failure.
git_run() {
  local label=$1 out rc=0
  shift
  out="$(git -C "${ROOT}" "$@" 2>&1 < /dev/null)" || rc=$?
  if ((rc != 0)); then
    echo "${SCRIPT_NAME}: ECHEC : ${label} (code ${rc})" >&2
    printf '%s\n' "${out}" | url_scrub | sed 's/^/  /' >&2
    exit 1
  fi
  echo "ok: ${label}"
}

# git_capture <label> <args...>: like git_run, the standard output is left in $CAPTURED.
git_capture() {
  local label=$1 err rc=0
  shift
  err="$(mktemp "${WORK}/err.XXXXXX")"
  CAPTURED="$(git -C "${ROOT}" "$@" 2> "${err}" < /dev/null)" || rc=$?
  if ((rc != 0)); then
    echo "${SCRIPT_NAME}: ECHEC : ${label} (code ${rc})" >&2
    url_scrub < "${err}" | sed 's/^/  /' >&2
    exit 1
  fi
}

check_clean_tree() {
  local status
  status="$(git -C "${ROOT}" status --porcelain --untracked-files=normal)"
  [[ -z "${status}" ]] || refuse "l'arbre source n'est pas propre (modifications ou fichiers non suivis) : commitez ou nettoyez avant de publier."
}

check_remote() { # real mode: the remote `site` must be the publication repository, fetch and push
  local fetch_url push_urls url
  fetch_url="$(git -C "${ROOT}" remote get-url "${PUBLISH_REMOTE_NAME}" 2> /dev/null)" \
    || refuse "le dépôt n'a pas de remote nommé « ${PUBLISH_REMOTE_NAME} » : ajoutez-le (voir site/README.md § Publication — OVH par git)."
  is_site_remote_url "${fetch_url}" || refuse "le remote « ${PUBLISH_REMOTE_NAME} » ne vise pas Peps-Development/peps-site-internet (obtenu : $(printf '%s' "${fetch_url}" | url_scrub))."
  push_urls="$(git -C "${ROOT}" remote get-url --push --all "${PUBLISH_REMOTE_NAME}" 2> /dev/null)"
  while IFS= read -r url; do
    is_site_remote_url "${url}" || refuse "l'adresse d'envoi du remote « ${PUBLISH_REMOTE_NAME} » ne vise pas Peps-Development/peps-site-internet (obtenu : $(printf '%s' "${url}" | url_scrub))."
  done <<< "${push_urls}"
}

check_package() { # <dir>
  local dir=$1 f
  [[ -d "${dir}" ]] || refuse "paquet introuvable : ${dir}"
  for f in index.html .htaccess altcha.php install-ping.php _lib/common.php _lib/altcha.php _lib/.htaccess; do
    [[ -f "${dir}/${f}" ]] || refuse "le paquet est incomplet : ${f} absent (le site n'est pas construit, rien n'est publié)."
  done
  if [[ -n "$(find "${dir}" \( -name '*.dmg' -o -name '.env' -o -name '.env.*' -o -name '*.key' -o -name '*.pem' -o -name '*.p12' -o -name 'id_rsa*' -o -name 'id_ed25519*' -o -name 'config.php' -o -name 'config.example.php' -o -name 'altcha-used.txt' -o -name 'install-count.txt' -o -name '.git' -o -name '.gitmodules' -o -name 'node_modules' \) -print -quit)" ]]; then
    refuse "le paquet contient un fichier qui ne doit jamais être publié (.dmg, .env, clé, config.php, registre, compteur, dépôt imbriqué…)."
  fi
  if grep -rIqE -- '-----BEGIN [A-Z ]*PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}' "${dir}"; then
    refuse "le paquet contient ce qui ressemble à une clé privée ou à un jeton d'accès."
  fi
  if grep -rIiqE 'cloudflare|turnstile|siteverify' "${dir}"; then
    refuse "le paquet mentionne encore Cloudflare, Turnstile ou siteverify (D-032)."
  fi
}

# publish_stage <package> : a private copy (0700) of the package as it will be committed, in $WORK/tree.
publish_stage() {
  local pkg=$1 f
  mkdir "${WORK}/tree"
  cp -R "${pkg}/." "${WORK}/tree/"
  for f in ${PUBLISH_EXCLUDED}; do find "${WORK}/tree" -name "${f}" -type f -delete; done
}

# publish_remote_tip : the tip of the publication branch on $TARGET in $TIP (empty while it does not
# exist), its objects fetched so that a commit can be put on top of it. A branch that moves between
# the listing and the fetch is a refusal, not a guess.
publish_remote_tip() {
  git_capture "lecture de la branche ${PUBLISH_BRANCH}" ls-remote "${TARGET}" "refs/heads/${PUBLISH_BRANCH}"
  TIP="$(printf '%s\n' "${CAPTURED}" | awk -v r="refs/heads/${PUBLISH_BRANCH}" '$2 == r { print $1 }')"
  TIP_TREE=""
  [[ -z "${TIP}" ]] && return 0
  git_run "récupération de la branche ${PUBLISH_BRANCH}" fetch --quiet "${TARGET}" "refs/heads/${PUBLISH_BRANCH}"
  git_capture "lecture du sommet récupéré" rev-parse --verify -q 'FETCH_HEAD^{commit}'
  [[ "${CAPTURED}" == "${TIP}" ]] || refuse "la branche ${PUBLISH_BRANCH} a bougé pendant la lecture : rien n'a été publié, relancez." 1
  # The publication branch is orphan: its history must never be the history of the source.
  if [[ -n "$(git -C "${ROOT}" merge-base HEAD "${TIP}" 2> /dev/null || true)" ]]; then
    refuse "la branche ${PUBLISH_BRANCH} du remote partage son historique avec le code source : ce n'est pas la branche de publication, rien n'est publié."
  fi
  git_capture "arbre du sommet" rev-parse "${TIP}^{tree}"
  TIP_TREE="${CAPTURED}"
}

# publish_commit : the commit, in $COMMIT. A private index with the staged folder as work tree
# (`add -f`: no ignore rule of the repository or of the machine leaves a file of the package out).
publish_commit() { # <source sha>
  local sha=$1 gitdir idx treeid args
  gitdir="$(git -C "${ROOT}" rev-parse --absolute-git-dir)"
  idx="${WORK}/index"
  env GIT_DIR="${gitdir}" GIT_WORK_TREE="${WORK}/tree" GIT_INDEX_FILE="${idx}" \
    git -C "${WORK}/tree" -c core.autocrlf=false -c core.safecrlf=false add -f -A . > /dev/null 2>&1 \
    || refuse "git add a échoué sur le paquet." 1
  treeid="$(env GIT_DIR="${gitdir}" GIT_INDEX_FILE="${idx}" git write-tree)"
  if [[ -n "${TIP_TREE}" && "${TIP_TREE}" == "${treeid}" ]]; then
    COMMIT=""
    return 0
  fi
  args=(commit-tree "${treeid}" -m "$(printf 'Publish %s\n\nSource-Commit: %s' "${sha:0:12}" "${sha}")")
  [[ -n "${TIP}" ]] && args+=(-p "${TIP}")
  if [[ -z "$(git -C "${ROOT}" config user.name || true)" || -z "$(git -C "${ROOT}" config user.email || true)" ]]; then
    COMMIT="$(env GIT_AUTHOR_NAME=LocaMail GIT_AUTHOR_EMAIL=noreply@locamail.fr GIT_COMMITTER_NAME=LocaMail GIT_COMMITTER_EMAIL=noreply@locamail.fr git -C "${ROOT}" "${args[@]}")"
  else
    COMMIT="$(git -C "${ROOT}" "${args[@]}")"
  fi
}

# publish_push : a normal push of $COMMIT to the publication branch (never forced: a branch that is
# not an ancestor of the commit is refused by the remote), then a check that the branch now is that commit.
publish_push() {
  git_run "envoi normal (jamais forcé) vers ${PUBLISH_BRANCH}" push --quiet "${TARGET}" "${COMMIT}:refs/heads/${PUBLISH_BRANCH}"
  git_capture "relecture de la branche ${PUBLISH_BRANCH}" ls-remote "${TARGET}" "refs/heads/${PUBLISH_BRANCH}"
  [[ "$(printf '%s\n' "${CAPTURED}" | awk -v r="refs/heads/${PUBLISH_BRANCH}" '$2 == r { print $1 }')" == "${COMMIT}" ]] \
    || refuse "la branche ${PUBLISH_BRANCH} du remote n'est pas le commit envoyé." 1
}

rehearsal_report() { # verifies and prints what the branch of the throwaway repository holds
  local repo=$1 root_commit listing ours theirs
  echo
  echo "== Répétition : contenu de la branche ${PUBLISH_BRANCH} (dépôt jetable, rien n'est poussé)"
  git -C "${repo}" log --format='commit %h  parents: %p%n  %s%n  %(trailers:key=Source-Commit,valueonly=false)' "refs/heads/${PUBLISH_BRANCH}" | sed '/^$/d'
  root_commit="$(git -C "${repo}" rev-list --max-parents=0 "refs/heads/${PUBLISH_BRANCH}" | tail -1)"
  echo "  racine de la branche : ${root_commit:0:12} (orpheline, sans parent)"
  listing="$(git -C "${repo}" ls-tree -r --name-only "refs/heads/${PUBLISH_BRANCH}" | LC_ALL=C sort)"
  ours="$(cd "${WORK}/tree" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)"
  [[ "${listing}" == "${ours}" ]] || refuse "le contenu de la branche diffère du paquet préparé." 1
  mkdir "${WORK}/check"
  git -C "${repo}" archive "refs/heads/${PUBLISH_BRANCH}" | tar -x -C "${WORK}/check"
  if ! diff -r "${WORK}/check" "${WORK}/tree" > /dev/null; then
    refuse "les fichiers de la branche ne sont pas identiques au paquet préparé." 1
  fi
  theirs="$(printf '%s\n' "${listing}" | wc -l | tr -d ' ')"
  echo "  ${theirs} fichiers, identiques au paquet ; racine de la branche = racine du site"
  printf '%s\n' "${listing}" | grep -E '^(index\.html|\.htaccess|altcha\.php|install-ping\.php|_lib/)' | sed 's/^/    /' | head -12
}

confirm_real_publication() {
  [[ -t 0 && -t 1 ]] || refuse "une publication réelle demande un terminal interactif (répondez vous-même à la question) : rien n'est envoyé." 1
  printf 'Publier %s sur la branche %s de peps-site-internet ? Tapez « publier » : ' "${SOURCE_SHA:0:12}" "${PUBLISH_BRANCH}"
  local answer
  read -r answer
  [[ "${answer}" == "publier" ]] || refuse "publication annulée : rien n'est envoyé." 1
}

main() {
  local rehearse=0 package="" repo_override="${LOCAMAIL_REHEARSE_REPO:-}"
  while (($# > 0)); do
    case "$1" in
      --rehearse) rehearse=1 ;;
      --package)
        shift
        package="${1:-}"
        ;;
      -h | --help)
        sed -n '2,29p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
        exit 0
        ;;
      *) refuse "option inconnue : $1 (voir --help)." 2 ;;
    esac
    shift
  done
  ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  git -C "${ROOT}" rev-parse --git-dir > /dev/null 2>&1 || refuse "${ROOT} n'est pas un dépôt git."
  [[ -z "${package}" || "${rehearse}" == 1 ]] || refuse "--package n'existe qu'avec --rehearse : une publication réelle publie toujours le paquet construit depuis le commit courant." 2
  [[ -z "${repo_override}" || "${rehearse}" == 1 ]] || refuse "LOCAMAIL_REHEARSE_REPO n'existe qu'avec --rehearse." 2

  WORK="$(mktemp -d "${TMPDIR:-/tmp}/deploy-site.XXXXXX")"
  chmod 700 "${WORK}"
  trap 'rm -rf "${WORK}"' EXIT

  check_clean_tree
  if ((rehearse)); then
    if [[ -n "${repo_override}" ]]; then
      [[ "${repo_override}" == /* && -d "${repo_override}" ]] || refuse "LOCAMAIL_REHEARSE_REPO doit être le chemin absolu d'un dépôt nu local." 2
      [[ "$(git -C "${repo_override}" rev-parse --is-bare-repository 2> /dev/null)" == "true" ]] || refuse "LOCAMAIL_REHEARSE_REPO n'est pas un dépôt nu." 2
      TARGET="${repo_override}"
    else
      TARGET="${WORK}/peps-site-internet.git"
      git init --bare --quiet "${TARGET}"
    fi
    echo "Répétition : dépôt nu jetable ${TARGET} (aucun remote réel n'est lu, rien n'est poussé)."
  else
    check_remote
    TARGET="${PUBLISH_REMOTE_NAME}"
  fi

  SOURCE_SHA="$(git -C "${ROOT}" rev-parse HEAD)"
  [[ "${SOURCE_SHA}" =~ ^[0-9a-f]{40}$ ]] || refuse "le commit source n'est pas un commit."

  local pkg
  if [[ -n "${package}" ]]; then
    pkg="${package}"
  else
    bash "${ROOT}/scripts/build-site-ovh.sh" "${ROOT}/dist-ovh" > "${WORK}/build.log" 2>&1 \
      || { tail -20 "${WORK}/build.log" >&2; refuse "la construction du paquet a échoué : rien n'est publié." 1; }
    echo "ok: paquet construit"
    pkg="${ROOT}/dist-ovh/site"
  fi
  check_package "${pkg}"
  echo "ok: paquet contrôlé (aucun .dmg, secret, clé, config.php, ni mention de Cloudflare)"

  ((rehearse)) || confirm_real_publication # asked before any read of the remote
  publish_stage "${pkg}"
  publish_remote_tip
  publish_commit "${SOURCE_SHA}"
  if [[ -z "${COMMIT}" ]]; then
    echo "Rien à publier : la branche ${PUBLISH_BRANCH} contient déjà exactement ce paquet."
    ((rehearse)) && rehearsal_report "${TARGET}"
    exit 0
  fi

  ((rehearse)) || git_capture "essai d'envoi (sans effet)" push --dry-run "${TARGET}" "${COMMIT}:refs/heads/${PUBLISH_BRANCH}"
  publish_push
  echo "Publié ${SOURCE_SHA:0:12} en ${COMMIT:0:12} sur ${PUBLISH_BRANCH}$( ((rehearse)) && echo ' (dépôt jetable de répétition)')."
  if ((rehearse)); then
    rehearsal_report "${TARGET}"
  else
    echo "OVH tire la branche ${PUBLISH_BRANCH} : lancez le déploiement depuis le Manager si le déploiement automatique n'est pas activé (site/README.md)."
  fi
}

if [[ "${BASH_SOURCE[0]}" == "${0}" ]]; then
  main "$@"
fi
