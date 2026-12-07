#!/usr/bin/env python3
"""Mutations du paquet servi par Apache (LOT-34, AC-085 / AC-086 / AC-087).

Chaque mutation modifie UN fichier d'une copie du paquet (`scripts/build-site-ovh.sh`)
puis rejoue `test-apache.sh` dessus : KILLED = la suite échoue (code non nul),
SURVIVED = elle reste verte. Une mutation dont le texte n'est pas trouvé exactement
une fois est une erreur du script (NOMATCH), jamais un succès silencieux.

    python3 -I site/php/tests/apache/mutate-apache.py <dossier-paquet> [port-de-base]

Code de sortie : 0 si toutes les mutations sont tuées ; 1 sinon. Réseau : 127.0.0.1 seul.
"""

import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
TEST = os.path.join(HERE, "test-apache.sh")

# (id, fichier du paquet, ancien, nouveau, description)
MUTATIONS = [
    ("H1", "site/.htaccess", "script-src 'self';", "script-src 'self' https://challenges.cloudflare.com;", "domaine Cloudflare remis dans la CSP"),
    ("H2", "site/.htaccess", "script-src 'self';", "script-src 'self' https://cdn.exemple.invalid;", "un autre tiers dans la CSP"),
    ("H3", "site/.htaccess", "worker-src 'self'; ", "worker-src 'self' blob:; ", "blob: autorisé pour les workers"),
    ("H4", "site/.htaccess", "RewriteRule ^altcha/?$ altcha.php [L]\n", "", "route /altcha supprimée"),
    ("H5", "site/.htaccess", 'Header always set X-Frame-Options "DENY"', 'Header always set X-Frame-Options "SAMEORIGIN"', "X-Frame-Options affaibli"),
    ("H6", "site/.htaccess", '<FilesMatch "\\.dmg$">\n  Require all denied\n</FilesMatch>\n', "", ".dmg servi s'il est déposé"),
    ("H7", "site/.htaccess", '<FilesMatch "^(altcha\\.key|altcha-used\\.txt|install-count\\.txt|config\\.php)$">\n  Require all denied\n</FilesMatch>\n', "", "clé, registre et compteur servis s'ils sont déposés"),
    ("H8", "site/.htaccess", "RewriteRule ^_lib(/|$) - [F,L]\n", "", "_lib/ joignable (la 2e protection tient seule : le test doit tout de même passer)"),
    ("H9", "site/.htaccess", "Options -Indexes -MultiViews", "Options +Indexes -MultiViews", "listing de dossier activé"),
    ("H10", "site/.htaccess", "RewriteCond %{REQUEST_URI} !\\.[A-Za-z0-9]+$\n", "", "asset introuvable servi comme page (plus de vrai 404)"),
    ("H11", "site/.htaccess", "  Header set Cache-Control \"public, max-age=31536000, immutable\"", "  Header set Cache-Control \"no-cache\"", "assets à empreinte non mis en cache"),
    ("L1", "site/_lib/.htaccess", "Require all denied", "Require all granted", "_lib/.htaccess retiré seul (la règle du .htaccess racine tient : équivalente)"),
    ("L2", ["site/_lib/.htaccess", "site/.htaccess"], ["Require all denied", "RewriteRule ^_lib(/|$) - [F,L]\n"], ["Require all granted", ""], "_lib/ servi (les deux protections retirées)"),
    ("P1", "site/altcha.php", "$used = lm_altcha_consume($dir, $solution['challenge'], $expires, $now);", "$used = 'ok';", "anti-rejeu supprimé"),
    ("P2", "site/altcha.php", "'https://github.com/Peps-Development/locamail-app/releases/latest/download/LocaMail.dmg'", "'https://exemple.invalid/LocaMail.dmg'", "URL de téléchargement changée"),
    ("P3", "site/_lib/altcha.php", "if (!hash_equals(lm_altcha_sign($key, $solution['salt'], $solution['challenge']), $solution['signature'])) {", "if (false) {", "signature non vérifiée"),
    ("P4", "site/_lib/altcha.php", "if ($now >= $expires) {", "if (false) {", "expiration non vérifiée"),
    ("P5", "site/_lib/altcha.php", "$previous = umask(0077);\n    $handle = @fopen($file, 'c+');", "$previous = umask(0000);\n    $handle = @fopen($file, 'c+');", "fichiers privés créés lisibles par tous"),
    ("P6", "site/_lib/altcha.php", "        if (!flock($handle, LOCK_EX)) {\n            return 'erreur';\n        }\n        $entries = [];", "        $entries = [];", "verrou du registre supprimé"),
    ("P7", "site/_lib/common.php", "return dirname(__DIR__, 2) . '/locamail-private';", "return dirname(__DIR__, 1) . '/locamail-private';", "dossier privé dans la racine web"),
    ("P8", "site/_lib/common.php", "return dirname(__DIR__, 2) . '/locamail-private';", "return dirname(__DIR__, 3) . '/locamail-private';", "dossier privé au-dessus du compte"),
    ("P9", "site/_lib/common.php", "@mkdir($dir, 0700, true);", "@mkdir($dir, 0777, true);", "dossier privé créé en 0777 (l'umask le ramène à 0700 : équivalente)"),
    ("P10", "site/install-ping.php", "(string) ($count + 1)", "(string) ($count + 2)", "compteur incrémenté de 2"),
    ("P11", "site/install-ping.php", "if (!flock($handle, LOCK_EX)) {", "if (false) {", "verrou du compteur supprimé"),
]
# Mutations qui ne changent rien d'observable, ou tuées par une autre suite (expliquées).
EXPLAINED = {
    "H8": "équivalente : _lib/.htaccess protège seul",
    "L1": "équivalente : la règle du .htaccess racine protège seule",
    "P9": "équivalente : umask 0077 ramène 0777 à 0700",
    "P6": "tuée par la suite PHP (run-tests.php : verrou tenu ailleurs, mutation L10 de mutate.py) ; la fenêtre de course est trop courte pour Apache",
}


def run(pkg, port, mid, filename, old, new):
    files = filename if isinstance(filename, list) else [filename]
    olds = old if isinstance(old, list) else [old]
    news = new if isinstance(new, list) else [new]
    work = tempfile.mkdtemp(prefix="locamail-mutapache-")
    try:
        target = os.path.join(work, "pkg")
        shutil.copytree(pkg, target)
        for name, before, after in zip(files, olds, news):
            path = os.path.join(target, name)
            with open(path, encoding="utf-8") as handle:
                text = handle.read()
            if text.count(before) != 1:
                return "NOMATCH(%d)" % text.count(before), ""
            with open(path, "w", encoding="utf-8") as handle:
                handle.write(text.replace(before, after))
        result = subprocess.run(
            ["bash", TEST, target, str(port)],
            capture_output=True, text=True, timeout=240,
            env={"PATH": os.environ.get("PATH", ""), "HOME": os.environ.get("HOME", ""), "TMPDIR": work},
        )
        first = next((line.strip() for line in result.stdout.splitlines() if line.startswith("  FAIL")), "")
        return ("SURVIVED" if result.returncode == 0 else "KILLED"), first
    except subprocess.TimeoutExpired:
        return "KILLED", "délai dépassé"
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main(argv):
    if not argv or not os.path.isdir(os.path.join(argv[0], "site")):
        print("usage : %s <dossier-paquet> [port-de-base]" % sys.argv[0], file=sys.stderr)
        return 2
    pkg = os.path.abspath(argv[0])
    port = int(argv[1]) if len(argv) > 1 else 18200
    rows = []
    for mid, filename, old, new, description in MUTATIONS:
        verdict, detail = run(pkg, port, mid, filename, old, new)
        rows.append((mid, verdict, description))
        print("%-4s %-9s %-62s %s" % (mid, verdict, description[:62], ("— " + detail[:80]) if detail else ""), flush=True)
    survivors = [r for r in rows if r[1] != "KILLED"]
    unexplained = [r for r in survivors if r[0] not in EXPLAINED or r[1].startswith("NOMATCH")]
    print("\n%d mutations : %d tuées, %d survivantes (%d expliquées)" % (
        len(rows), len(rows) - len(survivors), len(survivors), len(survivors) - len(unexplained)))
    for r in survivors:
        print("  %s %s : %s — %s" % (r[0], r[1], r[2], "À CORRIGER" if r in unexplained else EXPLAINED[r[0]]))
    return 1 if unexplained else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
