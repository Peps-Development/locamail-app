#!/usr/bin/env python3
"""Mutations de scripts/deploy-site.sh (LOT-34, AC-086).

Chaque mutation modifie UNE ligne d'une copie du script, puis rejoue
`scripts/test-deploy-site.sh` dessus (variable DEPLOY_SITE_SCRIPT) : KILLED = la suite
échoue ; SURVIVED = elle reste verte. Un texte introuvable exactement une fois est une
erreur du script (NOMATCH). Aucun réseau, aucun push : la suite n'utilise que des dépôts
temporaires et GIT_ALLOW_PROTOCOL=file.

    python3 -I scripts/mutate-deploy-site.py
"""

import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "deploy-site.sh")
TEST = os.path.join(HERE, "test-deploy-site.sh")

MUTATIONS = [
    ("D1", "  check_clean_tree\n  if ((rehearse)); then", "  if ((rehearse)); then", "arbre non propre accepté"),
    ("D2", 'status="$(git -C "${ROOT}" status --porcelain --untracked-files=normal)"', 'status="$(git -C "${ROOT}" status --porcelain --untracked-files=no)"', "fichiers non suivis ignorés"),
    ("D3", "    check_remote\n    TARGET=", "    TARGET=", "remote jamais contrôlé"),
    ("D4", "[[ \"${url}\" =~ ^https://([^/@[:space:]]+@)?github", "[[ \"${url}\" =~ https://([^/@[:space:]]+@)?github", "adresse https non ancrée au début"),
    ("D5", "github\\.com/Peps-Development/peps-site-internet(\\.git)?/?$ ]] && return 0\n  [[ \"${url}\" =~ ^ssh", "github\\.com/Peps-Development/peps-site-internet ]] && return 0\n  [[ \"${url}\" =~ ^ssh", "adresse https non ancrée à la fin"),
    ("D6", "    is_site_remote_url \"${url}\" || refuse \"l'adresse d'envoi", "    true || refuse \"l'adresse d'envoi", "adresse d'envoi non contrôlée"),
    ("D7", "-name '*.dmg' -o ", "", ".dmg non refusé"),
    ("D8", "-name '.env' -o -name '.env.*' -o ", "", ".env non refusé"),
    ("D9", "-name '*.key' -o -name '*.pem' -o -name '*.p12' -o ", "", "clés non refusées"),
    ("D10", "-name 'config.php' -o ", "", "config.php non refusé"),
    ("D11", "-name '.git' -o -name '.gitmodules' -o ", "", "dépôt imbriqué non refusé"),
    ("D12", "-----BEGIN [A-Z ]*PRIVATE KEY-----|", "", "bloc de clé privée non détecté"),
    ("D13", "|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}'", "'", "jeton d'accès non détecté"),
    ("D14", "  if grep -rIiqE 'cloudflare|turnstile|siteverify' \"${dir}\"; then", "  if false; then", "mention de Cloudflare non détectée"),
    ("D15", "  [[ -n \"${TIP}\" ]] && args+=(-p \"${TIP}\")\n", "", "le commit n'a jamais de parent (historique réécrit)"),
    ("D16", "Publish %s\\n\\nSource-Commit: %s", "Publish %s\\n\\nSource: %s", "trace Source-Commit absente"),
    ("D17", 'PUBLISH_EXCLUDED="_headers .DS_Store"', 'PUBLISH_EXCLUDED=".DS_Store"', "_headers publié"),
    ("D18", '  if [[ -n "${TIP_TREE}" && "${TIP_TREE}" == "${treeid}" ]]; then', '  if false; then', "paquet identique republié"),
    ("D19", '"${COMMIT}:refs/heads/${PUBLISH_BRANCH}"\n  git_capture "relecture', '"+${COMMIT}:refs/heads/${PUBLISH_BRANCH}"\n  git_capture "relecture', "push forcé (+ref)"),
    ("D20", "  ((rehearse)) || confirm_real_publication # asked before any read of the remote\n", "", "confirmation de la publication réelle supprimée"),
    ("D21", '  [[ -z "${package}" || "${rehearse}" == 1 ]] || refuse "--package', '  [[ -z "${package}" || "${rehearse}" == 1 || true ]] || refuse "--package', "--package accepté en publication réelle"),
    ("D22", "url_scrub() { sed -E 's#(://)[^/@[:space:]]+@#\\1#g'; }", "url_scrub() { cat; }", "identifiants non nettoyés"),
    ("D23", '  if [[ -n "$(git -C "${ROOT}" merge-base HEAD "${TIP}" 2> /dev/null || true)" ]]; then', '  if false; then', "branche distante qui partage l'historique du code source acceptée"),
    ("D24", 'git_run "envoi normal (jamais forcé) vers ${PUBLISH_BRANCH}" push --quiet "${TARGET}" "${COMMIT}:refs/heads/${PUBLISH_BRANCH}"', 'git_run "envoi normal (jamais forcé) vers ${PUBLISH_BRANCH}" push --quiet --force "${TARGET}" "${COMMIT}:refs/heads/${PUBLISH_BRANCH}"', "--force ajouté au push"),
    ("D25", "core.safecrlf=false add -f -A", "core.safecrlf=false add -A", "git add sans -f (un .gitignore du paquet écarterait des fichiers)"),
    ("D26", 'PUBLISH_BRANCH="locamail"', 'PUBLISH_BRANCH="main"', "mauvaise branche de publication"),
    ("D27", "      TARGET=\"${WORK}/peps-site-internet.git\"\n      git init --bare --quiet \"${TARGET}\"", "      TARGET=\"${PUBLISH_REMOTE_NAME}\"", "la répétition vise le vrai remote (aucun dépôt jetable)"),
]
EXPLAINED = {}


def main():
    rows = []
    for mid, old, new, description in MUTATIONS:
        with open(SCRIPT, encoding="utf-8") as handle:
            text = handle.read()
        if text.count(old) != 1:
            rows.append((mid, "NOMATCH(%d)" % text.count(old), description, ""))
            print("%-4s %-10s %s" % (mid, rows[-1][1], description), flush=True)
            continue
        work = tempfile.mkdtemp(prefix="locamail-mutdeploy-")
        mutated = os.path.join(work, "deploy-site.sh")
        with open(mutated, "w", encoding="utf-8") as handle:
            handle.write(text.replace(old, new))
        try:
            result = subprocess.run(
                ["bash", TEST], capture_output=True, text=True, timeout=400,
                env={"PATH": os.environ.get("PATH", ""), "HOME": os.environ.get("HOME", ""), "TMPDIR": work, "DEPLOY_SITE_SCRIPT": mutated},
            )
            verdict = "SURVIVED" if result.returncode == 0 else "KILLED"
            first = next((line.strip() for line in result.stdout.splitlines() if line.startswith("  FAIL")), "")
        except subprocess.TimeoutExpired:
            verdict, first = "KILLED", "délai dépassé"
        rows.append((mid, verdict, description, first))
        print("%-4s %-10s %-62s %s" % (mid, verdict, description[:62], ("— " + first[:70]) if first else ""), flush=True)
        subprocess.run(["rm", "-rf", work])
    survivors = [r for r in rows if r[1] != "KILLED"]
    unexplained = [r for r in survivors if r[0] not in EXPLAINED or r[1].startswith("NOMATCH")]
    print("\n%d mutations : %d tuées, %d survivantes (%d expliquées)" % (len(rows), len(rows) - len(survivors), len(survivors), len(survivors) - len(unexplained)))
    for r in survivors:
        print("  %s %s : %s — %s" % (r[0], r[1], r[2], "À CORRIGER" if r in unexplained else EXPLAINED[r[0]]))
    return 1 if unexplained else 0


if __name__ == "__main__":
    sys.exit(main())
