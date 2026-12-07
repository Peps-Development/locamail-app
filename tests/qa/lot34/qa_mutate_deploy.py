#!/usr/bin/env python3
"""LOT-34 QA : mutations de QA de scripts/deploy-site.sh, jouées contre
`qa_deploy_rehearsal.sh` (répétition sur dépôt nu avec branche `locamail` déjà présente).

    python3 -I tests/qa/lot34/qa_mutate_deploy.py

Chaque mutation est appliquée à un CLONE jetable du dépôt de travail (commité, donc arbre propre),
jamais au script d'origine. TUÉE = la suite de QA échoue ; SURVIVANTE = elle reste verte.
Aucun réseau (GIT_ALLOW_PROTOCOL=file), aucun push ; `npm ci` n'est utilisé que si site/node_modules manque.
"""
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))

M = [
    ("Q01", "args+=(-p \"${TIP}\")", "args+=(-p HEAD)",
     "le parent du commit de publication est le commit SOURCE (histoire du code mêlée à la branche)"),
    ("Q02", "  git_run \"récupération de la branche ${PUBLISH_BRANCH}\" fetch --quiet \"${TARGET}\" \"refs/heads/${PUBLISH_BRANCH}\"\n",
     "", "les objets de la branche existante ne sont pas récupérés (le parent est introuvable)"),
    ("Q03", "Source-Commit: %s' \"${sha:0:12}\" \"${sha}\")", "Source-Commit: %s' \"${sha:0:12}\" \"${sha:0:12}\")",
     "trace Source-Commit tronquée à 12 caractères"),
    ("Q04", "-name '*.dmg' -o ", "-maxdepth 1 -name '*.dmg' -o ",
     "refus du .dmg limité à la racine du paquet (un .dmg dans assets/ passerait)"),
    ("Q05", "  if [[ -n \"$(find \"${dir}\" \\( -name '*.dmg'", "  if [[ -n \"$(find \"${dir}\" -maxdepth 1 \\( -name '*.dmg'",
     "tous les refus de fichiers limités à la racine du paquet"),
    ("Q06", "if grep -rIiqE 'cloudflare|turnstile|siteverify' \"${dir}\"; then", "if grep -IiqE 'cloudflare|turnstile|siteverify' \"${dir}\"/* 2>/dev/null; then",
     "mention de Cloudflare cherchée seulement à la racine du paquet"),
    ("Q07", "[[ \"${url}\" =~ ^git@github\\.com:Peps-Development", "[[ \"${url}\" =~ git@github\\.com:Peps-Development",
     "adresse ssh scp-like non ancrée au début"),
    ("Q08", "peps-site-internet(\\.git)?/?$ ]] && return 0\n  [[ \"${url}\" =~ ^ssh", "peps-site-internet ]] && return 0\n  [[ \"${url}\" =~ ^ssh",
     "adresse https non ancrée à la fin (peps-site-internet.git.evil accepté)"),
    ("Q09", "  [[ -t 0 && -t 1 ]] || refuse", "  true || refuse", "le contrôle de terminal interactif retiré"),
    ("Q10", "  [[ \"${answer}\" == \"publier\" ]] || refuse \"publication annulée : rien n'est envoyé.\" 1", "  true",
     "la réponse « publier » n'est plus exigée (équivalent seul tant que le terminal est exigé)"),
    ("Q11", "  git_run \"envoi normal (jamais forcé) vers ${PUBLISH_BRANCH}\" push --quiet \"${TARGET}\" \"${COMMIT}:refs/heads/${PUBLISH_BRANCH}\"",
     "  git_run \"envoi normal (jamais forcé) vers ${PUBLISH_BRANCH}\" push --quiet \"${TARGET}\" \"${COMMIT}:refs/heads/${PUBLISH_BRANCH}\" \"${COMMIT}:refs/heads/chloe\"",
     "le même envoi touche aussi la branche d'un autre site"),
    ("Q12", "  git_run \"envoi normal (jamais forcé) vers ${PUBLISH_BRANCH}\" push --quiet \"${TARGET}\" \"${COMMIT}:refs/heads/${PUBLISH_BRANCH}\"",
     "  git_run \"envoi normal (jamais forcé) vers ${PUBLISH_BRANCH}\" push --quiet -f \"${TARGET}\" \"${COMMIT}:refs/heads/${PUBLISH_BRANCH}\"",
     "-f ajouté au push (le crochet du serveur accepte une avance rapide : seule la trace git le voit)"),
    ("Q13", "  mkdir \"${WORK}/tree\"\n  cp -R \"${pkg}/.\" \"${WORK}/tree/\"", "  mkdir \"${WORK}/tree\"\n  cp -R \"${pkg}/.\" \"${WORK}/tree/\"\n  echo qa > \"${WORK}/tree/qa-intrus.txt\"",
     "un fichier hors paquet ajouté à l'arbre publié"),
    ("Q14", "  for f in ${PUBLISH_EXCLUDED}; do find \"${WORK}/tree\" -name \"${f}\" -type f -delete; done\n", "",
     "_headers et .DS_Store publiés"),
    ("Q15", "    refuse \"la branche ${PUBLISH_BRANCH} du remote partage son historique", "    true || refuse \"la branche ${PUBLISH_BRANCH} du remote partage son historique",
     "branche issue du code source acceptée"),
    ("Q16", "  [[ \"${CAPTURED}\" == \"${TIP}\" ]] || refuse \"la branche ${PUBLISH_BRANCH} a bougé", "  true || refuse \"la branche ${PUBLISH_BRANCH} a bougé",
     "branche qui bouge pendant la lecture non détectée (non observable ici : équivalent probable)"),
]


def main() -> int:
    only = set(sys.argv[1].split(",")) if len(sys.argv) > 1 else None
    work = tempfile.mkdtemp(prefix="locamail-qamutdeploy.")
    env = dict(os.environ, GIT_ALLOW_PROTOCOL="file", GIT_TERMINAL_PROMPT="0")
    survivors, killed, absent = [], 0, 0
    try:
        for mid, old, new, what in M:
            if only and mid not in only:
                continue
            clone = os.path.join(work, mid)
            subprocess.run(["git", "clone", "--quiet", ROOT, clone], check=True, env=env, capture_output=True)
            nm = os.path.join(ROOT, "site", "node_modules")
            if os.path.isdir(nm):
                subprocess.run(["cp", "-Rc", nm, os.path.join(clone, "site", "node_modules")], check=False)
            path = os.path.join(clone, "scripts", "deploy-site.sh")
            src = open(path).read()
            if src.count(old) != 1:
                print(f"  {mid} MOTIF ABSENT ({src.count(old)}) — {what}")
                absent += 1
                shutil.rmtree(clone, ignore_errors=True)
                continue
            open(path, "w").write(src.replace(old, new))
            subprocess.run(["git", "-C", clone, "-c", "user.name=qa", "-c", "user.email=qa@example.invalid", "commit", "-q", "-am", f"mutation {mid}"],
                           check=True, env=env, capture_output=True)
            r = subprocess.run(["bash", os.path.join(clone, "tests", "qa", "lot34", "qa_deploy_rehearsal.sh")],
                               capture_output=True, text=True, env=env, timeout=900)
            fails = [l.strip() for l in r.stdout.splitlines() if l.strip().startswith("FAIL")]
            if r.returncode != 0:
                killed += 1
                print(f"  {mid} TUÉE      {what}\n           ← {fails[0][:170] if fails else r.stderr[-200:]}")
            else:
                survivors.append(mid)
                print(f"  {mid} SURVIVANTE {what}")
            shutil.rmtree(clone, ignore_errors=True)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"\n{killed} tuées sur {len(M) - absent} appliquées ; survivantes : {', '.join(survivors) or 'aucune'} ; motifs absents : {absent}")
    return 0 if not survivors and not absent else 1


if __name__ == "__main__":
    sys.exit(main())
