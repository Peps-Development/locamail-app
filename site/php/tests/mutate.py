#!/usr/bin/env python3
"""Mutations du PHP du site (LOT-34, AC-085 / AC-086 / AC-083).

Pour chaque mutation : copie fraîche de `site/php` dans un dossier temporaire,
un remplacement exact dans un fichier, puis `tests/run-tests.php` de la copie.
KILLED = la suite échoue (code de sortie non nul) ; SURVIVED = elle reste verte.
Une mutation qui ne trouve pas son texte exactement une fois est une erreur du
script (NOMATCH), jamais un succès silencieux.

    python3 -I site/php/tests/mutate.py [--only ID ...] [--log FICHIER]

Code de sortie : 0 si toute mutation non marquée « équivalente » est tuée et
qu'aucune n'est en NOMATCH ; 1 sinon. Aucun accès réseau (les tests ne parlent
qu'à 127.0.0.1) ; TMPDIR est redirigé dans le dossier de travail pour que les
fichiers d'une mutation qui écrirait hors de sa place y restent.
"""

import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.dirname(HERE)  # site/php

# (id, fichier, ancien, nouveau, description, équivalente ?)
MUTATIONS = [
    # --- altcha.php : le point d'entrée
    ("A1", "altcha.php", "$used = lm_altcha_consume($dir, $solution['challenge'], $expires, $now);", "$used = 'ok';", "anti-rejeu supprimé", False),
    ("A2", "altcha.php", "if ($used === 'rejouee') {", "if (false) {", "épreuve rejouée non refusée", False),
    ("A3", "altcha.php", "if ($used !== 'ok') {", "if (false) {", "registre inutilisable non refusé (fail-open)", False),
    ("A4", "altcha.php", "if ($verdict === 'expiree') {", "if (false) {", "épreuve expirée signalée comme solution invalide (mauvais code)", False),
    ("A5", "altcha.php", "if ($verdict !== 'ok') {", "if (false) {", "verdict de la vérification ignoré", False),
    ("A6", "altcha.php", "lm_require_method(['GET', 'POST'])", "lm_require_method(['GET', 'POST', 'PUT'])", "PUT accepté", False),
    ("A7", "altcha.php", "const LM_MAX_BODY_BYTES = 8192;", "const LM_MAX_BODY_BYTES = 80000000;", "plafond du corps relevé", False),
    ("A8", "altcha.php", "strlen($payload) > LM_MAX_PAYLOAD_LENGTH", "false", "plafond de la charge supprimé", False),
    ("A9", "altcha.php", "echo json_encode(['url' => LM_DOWNLOAD_URL], JSON_UNESCAPED_SLASHES);", "echo json_encode(['url' => LM_DOWNLOAD_URL, 'cle' => $key], JSON_UNESCAPED_SLASHES);", "clé HMAC servie avec la réponse", False),
    ("A10", "altcha.php", "'https://github.com/Peps-Development/locamail-app/releases/latest/download/LocaMail.dmg'", "'http://github.com/Peps-Development/locamail-app/releases/latest/download/LocaMail.dmg'", "URL en HTTP", False),
    ("A11", "altcha.php", "echo json_encode(lm_altcha_create($key, time()), JSON_UNESCAPED_SLASHES);", "echo json_encode(lm_altcha_create($key, time()) + ['cle' => $key], JSON_UNESCAPED_SLASHES);", "clé HMAC servie avec l'épreuve", False),
    ("A12", "altcha.php", "if ($dir === null || $key === null) {", "if ($dir === null) {", "clé absente non refusée", False),
    ("A13", "altcha.php", "    header('Cache-Control: no-store');\n    echo json_encode(['url'", "    echo json_encode(['url'", "Cache-Control du succès supprimé", False),
    ("A14", "altcha.php", "    $dir = lm_ensure_private_dir();", "    $dir = lm_private_dir();", "dossier privé non créé par l'endpoint", False),
    ("A15", "altcha.php", "$body = json_decode($raw, false, 16);\n    if (json_last_error() !== JSON_ERROR_NONE) {\n        lm_json_error(400, 'corps_invalide', 'Requête invalide.');\n    }", "$body = json_decode($raw, false, 16);", "JSON invalide non refusé", False),
    # --- _lib/altcha.php : le protocole
    ("L1", "_lib/altcha.php", "const LM_ALTCHA_TTL_S = 300;", "const LM_ALTCHA_TTL_S = 3000000;", "durée de vie de l'épreuve démesurée", False),
    ("L2", "_lib/altcha.php", "const LM_ALTCHA_MAX_NUMBER = 200000;", "const LM_ALTCHA_MAX_NUMBER = 2000000;", "nombre maximal relevé", False),
    ("L3", "_lib/altcha.php", "$key = bin2hex(random_bytes(32));", "$key = bin2hex(random_bytes(8)) . str_repeat('0', 48);", "clé de 8 octets d'entropie seulement", False),
    ("L4", "_lib/altcha.php", "    $previous = umask(0077);\n    $handle = @fopen($file, 'c+');", "    $previous = umask(0000);\n    $handle = @fopen($file, 'c+');", "fichiers privés créés lisibles par tous", False),
    ("L5", "_lib/altcha.php", "if (!hash_equals(lm_altcha_sign($key, $solution['salt'], $solution['challenge']), $solution['signature'])) {", "if (false) {", "signature HMAC non vérifiée", False),
    ("L6", "_lib/altcha.php", "if (!hash_equals($solution['challenge'], hash('sha256', $solution['salt'] . $solution['number']))) {", "if (false) {", "solution non vérifiée", False),
    ("L7", "_lib/altcha.php", "if ($now >= $expires) {", "if ($now > $expires) {", "échéance acceptée jusqu'à la seconde incluse", False),
    ("L8", "_lib/altcha.php", "return hash_hmac('sha256', $salt . \"\\n\" . $challenge, $key);", "return hash_hmac('sha256', $challenge, $key);", "signature qui ne couvre plus le sel (donc l'échéance)", False),
    ("L9", "_lib/altcha.php", "&& (int) $parts[2] > $now) {", "&& (int) $parts[2] > 0) {", "entrées échues jamais purgées", False),
    ("L10", "_lib/altcha.php", "        if (!flock($handle, LOCK_EX)) {\n            return 'erreur';\n        }\n        $entries = [];", "        $entries = [];", "verrou du registre supprimé", False),
    ("L11", "_lib/altcha.php", "if ($solution['algorithm'] !== LM_ALTCHA_ALGORITHM) {", "if (false) {", "algorithme non vérifié", False),
    ("L12", "_lib/altcha.php", "            @chmod($file, 0600); // droits trop larges", "            // droits trop larges", "droits d'une clé trop large non corrigés", False),
    ("L13", "_lib/altcha.php", "|| !is_int($number) ||", "|| !is_numeric($number) ||", "nombre non entier accepté", False),
    ("L14", "_lib/altcha.php", "if (count($entries) >= LM_ALTCHA_MAX_USED) {", "if (false) {", "plafond du registre supprimé", False),
    ("L15", "_lib/altcha.php", "$entries[$parts[1]] = (int) $parts[2];", "$entries[$parts[1]] = (int) $parts[2]; unset($entries[$parts[1]]);", "registre qui oublie tout (rejeu possible)", False),
    ("L16", "_lib/altcha.php", "'signature' => lm_altcha_sign($key, $salt, $challenge),", "'signature' => lm_altcha_sign($key, $salt, $challenge), 'number' => $number,", "nombre à retrouver publié dans l'épreuve", False),
    ("L17", "_lib/altcha.php", "$salt = bin2hex(random_bytes(12)) . '?expires=' . ($now + LM_ALTCHA_TTL_S);", "$salt = bin2hex(random_bytes(12)) . '?expires=' . ($now + LM_ALTCHA_TTL_S) . '&x=1';", "sel de forme inattendue", False),
    ("L18", "_lib/altcha.php", "preg_match('/\\A[0-9a-f]{64}\\z/', $solution['signature']) !== 1\n        || $solution['number'] < 0", "preg_match('/\\A[0-9a-f]{64}\\z/', $solution['signature']) !== 1\n        || false", "nombre négatif accepté par la forme (le hachage le refuse de toute façon)", True),
    # --- _lib/common.php : dossier privé
    ("C1", "_lib/common.php", "return dirname(__DIR__, 2) . '/locamail-private';", "return dirname(__DIR__, 3) . '/locamail-private';", "dossier privé au-dessus du compte (le défaut d'origine)", False),
    ("C2", "_lib/common.php", "@mkdir($dir, 0700, true);", "@mkdir($dir, 0755, true);", "dossier privé créé en 0755 (avec umask 0077 : 0700 quand même)", True),
    ("C3", "_lib/common.php", "    $previous = umask(0077);\n        @mkdir($dir, 0700, true);", "    $previous = umask(0000);\n        @mkdir($dir, 0755, true);", "dossier privé créé en 0755", False),
    ("C4", "_lib/common.php", "if (is_string($fromEnv) && $fromEnv !== '') {", "if (false) {", "LOCAMAIL_PRIVATE_DIR ignoré", False),
    ("C5", "_lib/common.php", "if (!in_array($method, $allowed, true)) {", "if (false) {", "méthode non vérifiée", False),
    ("C6", "_lib/common.php", "    header('Cache-Control: no-store');\n    foreach ($extraHeaders", "    foreach ($extraHeaders", "no-store des erreurs supprimé", False),
    ("C7", "_lib/common.php", "    header_remove('X-Powered-By');", "", "X-Powered-By conservé", False),
    ("C8", "_lib/common.php", "return strlen($data) > $maxBytes ? null : $data;", "return $data;", "plafond du corps non appliqué", False),
    ("C9", "_lib/common.php", "stream_get_contents($stream, $maxBytes + 1)", "stream_get_contents($stream, $maxBytes)", "lecture bornée décalée de 1", False),
    ("C10", "_lib/common.php", "return is_dir($dir) && is_writable($dir) ? $dir : null;", "return $dir;", "dossier privé non inscriptible non détecté (le refus vient ensuite de l'ouverture du fichier)", True),
    # --- install-ping.php : le compteur (AC-083, ne doit pas régresser)
    ("I1", "install-ping.php", "if (!flock($handle, LOCK_EX)) {", "if (false) {", "verrou du compteur supprimé", False),
    ("I2", "install-ping.php", "count($fields) !== 1 ||", "count($fields) < 1 ||", "champs en plus acceptés", False),
    ("I3", "install-ping.php", "return $fields['v'] === 1 || $fields['v'] === 1.0;", "return $fields['v'] >= 1;", "v >= 1 accepté", False),
    ("I4", "install-ping.php", "    lm_require_post();\n\n    $body", "    $body", "méthode non vérifiée", False),
    ("I5", "install-ping.php", "const LM_MAX_PING_BODY_BYTES = 64;", "const LM_MAX_PING_BODY_BYTES = 4096;", "plafond 64 relevé à 4096", False),
    ("I6", "install-ping.php", "(string) ($count + 1) . \"\\n\"", "(string) ($count + 1) . ' ' . ($_SERVER['REMOTE_ADDR'] ?? '') . \"\\n\"", "IP écrite dans le compteur", False),
    ("I7", "install-ping.php", "(string) ($count + 1)", "(string) ($count + 2)", "incrément de 2", False),
    ("I8", "install-ping.php", "http_response_code(204);", "http_response_code(200);", "204 devenu 200", False),
    ("I9", "install-ping.php", "if (!lm_is_exact_ping($body)) {\n        lm_json_error(400, 'corps_invalide');\n    }", "", "validation du corps supprimée", False),
    ("I10", "install-ping.php", "if ($body === null) {\n        lm_json_error(413, 'corps_trop_gros');\n    }", "", "413 supprimé", False),
    ("I11", "install-ping.php", "$dir = lm_ensure_private_dir();", "$dir = lm_private_dir();", "dossier privé non créé par le ping", False),
    ("I12", "install-ping.php", "if ($dir === null) {\n        error_log('install-ping: dossier privé introuvable ou non inscriptible — ping non compté');\n        lm_json_error(503, 'compteur_non_configure');\n    }", "", "refus du dossier privé impossible supprimé (le refus vient ensuite de l'écriture du compteur, en 503 compteur_indisponible)", False),
]


def run_mutation(work_root, mid, filename, old, new, description):
    work = os.path.join(work_root, mid)
    os.makedirs(work)
    target = os.path.join(work, "php")
    shutil.copytree(SRC, target, ignore=shutil.ignore_patterns("__pycache__", "mutate.py"))
    path = os.path.join(target, filename)
    with open(path, encoding="utf-8") as handle:
        text = handle.read()
    if text.count(old) != 1:
        return "NOMATCH(%d)" % text.count(old), ""
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text.replace(old, new))
    tmp = os.path.join(work, "tmp")
    os.makedirs(tmp)
    env = {"PATH": os.environ.get("PATH", ""), "HOME": os.environ.get("HOME", ""), "TMPDIR": tmp}
    try:
        result = subprocess.run(
            ["php", os.path.join(target, "tests", "run-tests.php")],
            env=env, capture_output=True, text=True, timeout=180,
        )
    except subprocess.TimeoutExpired:
        return "KILLED", "délai dépassé"
    failed = [line.strip() for line in result.stdout.splitlines() if line.startswith("  FAIL") or line.startswith("  - ")]
    return ("SURVIVED" if result.returncode == 0 else "KILLED"), (failed[0] if failed else "")


def main(argv):
    only = set()
    log = None
    args = list(argv)
    while args:
        arg = args.pop(0)
        if arg == "--only":
            while args and not args[0].startswith("--"):
                only.add(args.pop(0))
        elif arg == "--log":
            log = args.pop(0)
        else:
            print("option inconnue :", arg, file=sys.stderr)
            return 2
    work_root = tempfile.mkdtemp(prefix="locamail-mutations-")
    rows = []
    try:
        for mid, filename, old, new, description, equivalent in MUTATIONS:
            if only and mid not in only:
                continue
            verdict, detail = run_mutation(work_root, mid, filename, old, new, description)
            rows.append((mid, filename, description, verdict, detail, equivalent))
            line = "%-4s %-8s %-60s %s" % (mid, verdict, description[:60], ("— " + detail[:90]) if detail else "")
            print(line, flush=True)
    finally:
        shutil.rmtree(work_root, ignore_errors=True)
    killed = sum(1 for r in rows if r[3] == "KILLED")
    survivors = [r for r in rows if r[3] == "SURVIVED"]
    bad = [r for r in rows if r[3].startswith("NOMATCH") or (r[3] == "SURVIVED" and not r[5])]
    summary = "\n%d mutations : %d tuées, %d survivantes (%d déclarées équivalentes), %d en erreur de script" % (
        len(rows), killed, len(survivors), sum(1 for r in survivors if r[5]), sum(1 for r in rows if r[3].startswith("NOMATCH")))
    print(summary)
    for r in survivors:
        print("  survivante %s (%s) : %s%s" % (r[0], r[1], r[2], " [équivalente]" if r[5] else " [À CORRIGER]"))
    if log:
        with open(log, "w", encoding="utf-8") as handle:
            handle.write("\n".join("%-4s %-8s %-18s %s %s" % (r[0], r[3], r[1], r[2], ("— " + r[4]) if r[4] else "") for r in rows))
            handle.write(summary + "\n")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
