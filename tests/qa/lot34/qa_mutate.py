#!/usr/bin/env python3
"""LOT-34 QA : mutations de QA (écrites à part de celles du builder) du PHP, du .htaccess et
de la configuration, jouées contre `qa_apache_e2e.py` sur un VRAI Apache + PHP-FPM.

    python3 -I tests/qa/lot34/qa_mutate.py <dossier-paquet> [port-de-base]

Chaque mutation est appliquée à une COPIE du paquet (le paquet d'origine n'est jamais modifié) ;
le motif doit exister exactement une fois (sinon la mutation est signalée « motif absent » : la
suite ne peut pas conclure). Une mutation est TUÉE si la suite de QA échoue ; elle SURVIT si
elle passe. Code de sortie 0 seulement si toutes les mutations non équivalentes sont tuées.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile

PKG = os.path.abspath(sys.argv[1])
BASE = int(sys.argv[2]) if len(sys.argv) > 2 else 29000
HERE = os.path.dirname(os.path.abspath(__file__))
E2E = os.path.join(HERE, "qa_apache_e2e.py")

# (id, fichier, motif, remplacement, ce que la mutation casse)
M = [
    ("M01", "altcha.php", "if ($verdict !== 'ok') {", "if (false) {",
     "verdict ignoré : toute solution passe"),
    ("M02", "_lib/altcha.php", "if ($now >= $expires) {", "if (false) {",
     "expiration jamais appliquée"),
    ("M03", "_lib/altcha.php", "return $written ? 'ok' : 'erreur';", "return 'ok';",
     "écriture du registre non vérifiée (equivalent probable : succès d'écriture)"),
    ("M04", "_lib/altcha.php", "if (isset($entries[$id])) {", "if (false) {",
     "anti-rejeu supprimé"),
    ("M05", "_lib/altcha.php", "return hash_hmac('sha256', $salt . \"\\n\" . $challenge, $key);",
     "return hash_hmac('sha256', $salt, $key);",
     "signature qui ne couvre plus le défi : l'attaquant choisit son nombre (travail nul)"),
    ("M06", "_lib/altcha.php", "return hash_hmac('sha256', $salt . \"\\n\" . $challenge, $key);",
     "return hash_hmac('sha256', $challenge, $key);",
     "signature qui ne couvre plus le sel (donc l'échéance) : échéance prolongeable"),
    ("M07", "_lib/altcha.php", "|| $solution['number'] > LM_ALTCHA_MAX_NUMBER)", ")",
     "plafond du nombre retiré"),
    ("M08", "_lib/altcha.php", "if (!hash_equals($solution['challenge'], hash('sha256', $solution['salt'] . $solution['number']))) {",
     "if (false) {", "preuve de travail non vérifiée"),
    ("M09", "_lib/altcha.php", "if (!hash_equals(lm_altcha_sign($key, $solution['salt'], $solution['challenge']), $solution['signature'])) {",
     "if (false) {", "signature non vérifiée"),
    ("M10", "_lib/altcha.php", "@chmod($file, 0600);\n        flock($handle, LOCK_UN);", "@chmod($file, 0644);\n        flock($handle, LOCK_UN);",
     "clé écrite en 0644"),
    ("M11", "_lib/altcha.php", "$previous = umask(0077);\n    $handle = @fopen($file, 'c+');", "$previous = umask(0000);\n    $handle = @fopen($file, 'c+');",
     "umask ouvert : fichiers privés en 0666 (équivalent probable : le chmod 0600 suit pour la clé ; le registre, lui, resterait en 0666)"),
    ("M12", "_lib/altcha.php", "const LM_ALTCHA_TTL_S = 300;", "const LM_ALTCHA_TTL_S = 86400;",
     "durée de vie de l'épreuve : 24 h"),
    ("M13", "_lib/altcha.php", "$key = bin2hex(random_bytes(32));", "$key = str_repeat('a', 64);",
     "clé constante, devinable"),
    ("M14", "_lib/altcha.php", "if (!flock($handle, LOCK_EX)) {\n            return 'erreur';\n        }\n        $entries",
     "if (false) {\n            return 'erreur';\n        }\n        $entries",
     "verrou du registre retiré (rejeu concurrent)"),
    ("M15", "_lib/altcha.php", "(int) $parts[2] > $now) {", "(int) $parts[2] > 0) {",
     "purge des échues retirée (équivalent fonctionnel : le registre grossit seulement)"),
    ("M16", "_lib/altcha.php", "$salt = bin2hex(random_bytes(12))", "$salt = str_repeat('0', 24)",
     "sel constant (épreuves prévisibles)"),
    ("M17", "altcha.php", "'url' => LM_DOWNLOAD_URL", "'url' => 'https://challenges.cloudflare.com/x'",
     "l'URL renvoyée pointe ailleurs"),
    ("M18", "altcha.php", "lm_require_method(['GET', 'POST'])", "lm_require_method(['GET', 'POST', 'PUT'])",
     "méthode PUT acceptée"),
    ("M19", "altcha.php", "const LM_MAX_BODY_BYTES = 8192;", "const LM_MAX_BODY_BYTES = 80000000;",
     "plafond du corps relevé à 80 Mo"),
    ("M20", "altcha.php", "header('Cache-Control: no-store');\n        echo json_encode(lm_altcha_create",
     "echo json_encode(lm_altcha_create", "Cache-Control retiré de l'émission"),
    ("M21", "altcha.php", "if ($used === 'rejouee') {\n        lm_json_error(403, 'epreuve_deja_utilisee', LM_MESSAGE_EPREUVE_DEJA_UTILISEE);\n    }",
     "if ($used === 'rejouee') {\n        lm_json_error(200, 'epreuve_deja_utilisee', LM_MESSAGE_EPREUVE_DEJA_UTILISEE);\n    }",
     "rejeu répondu avec le code 200"),
    ("M22", "altcha.php", "if ($used !== 'ok') {", "if (false) {",
     "registre inutilisable : ne refuse plus (fail-open)"),
    ("M23", "altcha.php", "if ($dir === null || $key === null) {", "if (false) {",
     "dossier ou clé inutilisable : ne refuse plus"),
    ("M24", "_lib/common.php", "return dirname(__DIR__, 2) . '/locamail-private';", "return dirname(__DIR__, 1) . '/locamail-private';",
     "dossier privé DANS la racine web"),
    ("M25", "_lib/common.php", "return dirname(__DIR__, 2) . '/locamail-private';", "return dirname(__DIR__, 3) . '/locamail-private';",
     "dossier privé au-dessus du compte (le défaut que le brief demandait de corriger)"),
    ("M26", "_lib/common.php", "@mkdir($dir, 0700, true);", "@mkdir($dir, 0777, true);",
     "dossier privé créé en 0777 (umask 0077 le ramène à 0700 : équivalent)"),
    ("M27", "_lib/common.php", "$previous = umask(0077);\n        @mkdir", "$previous = umask(0000);\n        @mkdir",
     "umask ouvert à la création du dossier privé (0700 devient 0777 avec mkdir 0700 ? non : 0700 reste) "),
    ("M28", "_lib/altcha.php", "preg_match(LM_ALTCHA_SALT_PATTERN, $solution['salt'], $parts) !== 1\n        || ",
     "false\n        || ", "forme du sel non contrôlée (le motif attrape les sels hors format)"),
    (  "M29", ".htaccess", "<FilesMatch \"^(altcha\\.key|altcha-used\\.txt|install-count\\.txt|config\\.php)$\">\n  Require all denied\n</FilesMatch>",
     "", "refus des fichiers privés déposés par erreur dans la racine web retiré"),
    ("M30", ".htaccess", "<FilesMatch \"\\.dmg$\">\n  Require all denied\n</FilesMatch>", "",
     "refus d'un .dmg déposé dans la racine web retiré (non couvert par ma suite e2e : voir test-apache.sh du builder)"),
    ("M31", ".htaccess", "RewriteRule ^_lib(/|$) - [F,L]", "", "règle de refus de _lib/ retirée (le .htaccess de _lib/ la double)"),
    ("M32", ".htaccess", "script-src 'self';", "script-src 'self' https://challenges.cloudflare.com;",
     "domaine Cloudflare dans la CSP"),
    ("M33", ".htaccess", "worker-src 'self';", "worker-src 'self' blob:;", "blob: autorisé pour les workers"),
    ("M34", ".htaccess", "RewriteRule ^altcha/?$ altcha.php [L]", "", "route /altcha retirée"),
    ("M35", ".htaccess", "Options -Indexes -MultiViews", "Options +Indexes -MultiViews", "listing de dossier réactivé"),
    ("M36", "_lib/.htaccess", "Require all denied", "Require all granted",
     "le .htaccess de _lib/ ouvert (la règle de réécriture du site le double : équivalent seul)"),
    ("M37", [(".htaccess", "RewriteRule ^_lib(/|$) - [F,L]", ""), ("_lib/.htaccess", "Require all denied", "Require all granted")], None, None,
     "les DEUX protections de _lib/ retirées : le code PHP interne devient atteignable"),
    ("M38", "altcha.php", "$key = $dir === null ? null : lm_altcha_key($dir);", "$key = 'a' . str_repeat('b', 63);",
     "clé constante en dur dans le code, jamais lue du dossier privé"),
]


def run(pkg: str, port: int) -> tuple[int, str]:
    r = subprocess.run([sys.executable, "-I", E2E, pkg, str(port)], capture_output=True, text=True, timeout=600)
    return r.returncode, r.stdout


def main() -> int:
    work = tempfile.mkdtemp(prefix="locamail-qamut.")
    survivors: list[str] = []
    killed = 0
    absent = 0
    try:
        print("== Témoin : la suite passe sur le paquet non modifié")
        rc, out = run(PKG, BASE)
        print(f"  témoin : {'PASS' if rc == 0 else 'FAIL'}")
        if rc != 0:
            print(out[-1500:])
            return 2
        for i, (mid, rel, pat, rep, what) in enumerate(M):
            copy = os.path.join(work, mid)
            shutil.copytree(PKG, copy, symlinks=True)
            edits = rel if isinstance(rel, list) else [(rel, pat, rep)]
            bad = None
            for r_, p_, n_ in edits:
                path = os.path.join(copy, "site", r_)
                src = open(path).read()
                if src.count(p_) != 1:
                    bad = f"{r_}: {src.count(p_)} occurrence(s)"
                    break
                open(path, "w").write(src.replace(p_, n_))
            if bad:
                print(f"  {mid} MOTIF ABSENT ({bad}) — {what}")
                absent += 1
                shutil.rmtree(copy, ignore_errors=True)
                continue
            rc, out = run(copy, BASE + 2 * (i % 40) + 2)
            fails = [l.strip() for l in out.splitlines() if l.strip().startswith("FAIL ") and "contrôles" not in l]
            if rc != 0:
                killed += 1
                print(f"  {mid} TUÉE      {what}\n           ← {fails[0][:150] if fails else 'exception'}")
            else:
                survivors.append(mid)
                print(f"  {mid} SURVIVANTE {what}")
            shutil.rmtree(copy, ignore_errors=True)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print()
    print(f"{killed} tuées sur {len(M) - absent} appliquées ; survivantes : {', '.join(survivors) or 'aucune'} ; motifs absents : {absent}")
    return 0 if not survivors and absent == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
