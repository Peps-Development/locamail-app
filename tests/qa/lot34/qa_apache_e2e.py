#!/usr/bin/env python3
"""LOT-34 QA (AC-085, AC-086, AC-087) : épreuve ALTCHA de bout en bout derrière un VRAI
Apache 2.4 + PHP-FPM, avec un solveur et un client écrits à part de ceux du builder
(Python, `hashlib`/`hmac`, aucune ligne de `solve.php`).

    python3 -I tests/qa/lot34/qa_apache_e2e.py <dossier-paquet> [port-de-base]

<dossier-paquet> : sortie de scripts/build-site-ovh.sh (contient site/). Tout tourne sur
127.0.0.1, dans un dossier temporaire supprimé en sortie ; aucun appel réseau externe.
Code de sortie 0 seulement si tous les contrôles passent (utilisé par qa_mutate.py).
"""
from __future__ import annotations

import base64
import hashlib
import hmac
import http.client
import json
import os
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import threading
import time

PKG = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else sys.exit("usage: qa_apache_e2e.py <paquet> [port]")
BASE = int(sys.argv[2]) if len(sys.argv) > 2 else 28000 + (os.getpid() % 500) * 2
DOWNLOAD_URL = "https://github.com/Peps-Development/locamail-app/releases/latest/download/LocaMail.dmg"

HTTPD_PREFIX = subprocess.run(["brew", "--prefix", "httpd"], capture_output=True, text=True).stdout.strip() or "/opt/homebrew/opt/httpd"
PHP_PREFIX = subprocess.run(["brew", "--prefix", "php"], capture_output=True, text=True).stdout.strip() or "/opt/homebrew/opt/php"
BREW = subprocess.run(["brew", "--prefix"], capture_output=True, text=True).stdout.strip() or "/opt/homebrew"

PASS = 0
FAIL = 0


def check(label: str, cond: bool, detail: str = "") -> None:
    global PASS, FAIL
    if cond:
        PASS += 1
        print(f"  ok   {label}")
    else:
        FAIL += 1
        print(f"  FAIL {label}" + (f"  [{detail}]" if detail else ""))


# --------------------------------------------------------------------------- serveurs
T = tempfile.mkdtemp(prefix="locamail-qa34.")
T = os.path.realpath(T)
HOME = os.path.join(T, "home")
SITE = os.path.join(HOME, "locamail-www")
PRIV = os.path.join(HOME, "locamail-private")
procs: list[subprocess.Popen] = []


def cleanup() -> None:
    for p in procs:
        try:
            p.send_signal(signal.SIGTERM)
        except Exception:
            pass
    time.sleep(0.4)
    for p in procs:
        try:
            p.kill()
        except Exception:
            pass
    shutil.rmtree(T, ignore_errors=True)


def start_servers() -> None:
    os.makedirs(SITE)
    shutil.copytree(os.path.join(PKG, "site"), SITE, dirs_exist_ok=True, symlinks=True)
    http_port, fpm_port = BASE, BASE + 1
    with open(os.path.join(T, "fpm.conf"), "w") as f:
        f.write(f"""[global]
pid = {T}/fpm.pid
error_log = {T}/fpm-error.log
daemonize = no
[www]
listen = 127.0.0.1:{fpm_port}
pm = static
pm.max_children = 8
catch_workers_output = yes
clear_env = yes
php_admin_value[error_log] = {T}/php-error.log
php_admin_flag[log_errors] = on
""")
    procs.append(subprocess.Popen([f"{PHP_PREFIX}/sbin/php-fpm", "--fpm-config", f"{T}/fpm.conf", "--nodaemonize"],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
    mod = f"{HTTPD_PREFIX}/lib/httpd/modules"
    mods = ["mpm_event", "unixd", "authz_core", "authz_host", "mime", "dir", "autoindex", "alias", "headers",
            "rewrite", "expires", "deflate", "env", "setenvif", "proxy", "proxy_fcgi"]
    load = "\n".join(f"LoadModule {m}_module {mod}/mod_{m}.so" for m in mods)
    with open(os.path.join(T, "httpd.conf"), "w") as f:
        f.write(f"""ServerRoot "{HTTPD_PREFIX}"
Listen 127.0.0.1:{http_port}
ServerName localhost
PidFile "{T}/httpd.pid"
ErrorLog "{T}/httpd-error.log"
LogLevel warn
{load}
TypesConfig "{BREW}/etc/httpd/mime.types"
DocumentRoot "{SITE}"
<Directory />
  AllowOverride None
  Require all denied
</Directory>
<Directory "{SITE}">
  AllowOverride All
  Require all granted
</Directory>
<FilesMatch "\\.php$">
  SetHandler "proxy:fcgi://127.0.0.1:{fpm_port}"
</FilesMatch>
""")
    subprocess.run([f"{HTTPD_PREFIX}/bin/httpd", "-f", f"{T}/httpd.conf", "-t"], check=True, capture_output=True)
    procs.append(subprocess.Popen([f"{HTTPD_PREFIX}/bin/httpd", "-f", f"{T}/httpd.conf", "-D", "FOREGROUND"],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
    for _ in range(100):
        try:
            http("GET", "/")
            return
        except OSError:
            time.sleep(0.1)
    sys.exit("Apache ne répond pas")


def http(method: str, path: str, body: bytes | str | None = None, headers: dict | None = None):
    c = http.client.HTTPConnection("127.0.0.1", BASE, timeout=20) if False else None  # noqa
    conn = __import__("http.client").client.HTTPConnection("127.0.0.1", BASE, timeout=20)
    try:
        if isinstance(body, str):
            body = body.encode()
        conn.request(method, path, body=body, headers=headers or {})
        r = conn.getresponse()
        data = r.read()
        return r.status, {k.lower(): v for k, v in r.getheaders()}, data
    finally:
        conn.close()


# --------------------------------------------------------------------------- client ALTCHA indépendant
def get_challenge() -> dict:
    s, h, b = http("GET", "/altcha")
    assert s == 200, (s, b)
    return json.loads(b)


def solve(ch: dict) -> int:
    salt = ch["salt"].encode()
    for n in range(ch["maxnumber"] + 1):
        if hashlib.sha256(salt + str(n).encode()).hexdigest() == ch["challenge"]:
            return n
    raise AssertionError("épreuve sans solution dans [0, maxnumber]")


def payload(ch: dict, number, **over) -> str:
    d = {"algorithm": ch["algorithm"], "challenge": ch["challenge"], "number": number,
         "salt": ch["salt"], "signature": ch["signature"], "took": 5}
    d.update(over)
    return base64.b64encode(json.dumps(d).encode()).decode()


def post(p: str | None = None, raw: bytes | str | None = None, method: str = "POST"):
    body = raw if raw is not None else json.dumps({"payload": p})
    s, h, b = http(method, "/altcha", body, {"Content-Type": "application/json"})
    try:
        j = json.loads(b)
    except Exception:
        j = None
    return s, h, j, b


def key_hex() -> str:
    with open(os.path.join(PRIV, "altcha.key")) as f:
        return f.read().strip()


def mint(key: str, expires: int, number: int, sig_key: str | None = None, salt_hex: str | None = None) -> dict:
    """Une épreuve valablement signée avec la clé du serveur (lue dans MON dossier jetable)."""
    salt = (salt_hex or os.urandom(12).hex()) + f"?expires={expires}"
    challenge = hashlib.sha256((salt + str(number)).encode()).hexdigest()
    sig = hmac.new((sig_key or key).encode(), (salt + "\n" + challenge).encode(), hashlib.sha256).hexdigest()
    return {"algorithm": "SHA-256", "challenge": challenge, "maxnumber": 200000, "salt": salt, "signature": sig}


def mode(path: str) -> int:
    return stat.S_IMODE(os.stat(path).st_mode)


def err_shape(j) -> bool:
    return isinstance(j, dict) and isinstance(j.get("error"), str) and isinstance(j.get("message"), str) and j["message"] != ""


# --------------------------------------------------------------------------- scénarios
def main() -> None:
    start_servers()

    print("== Dossier privé et clé : absents au départ, créés par le PHP (AC-085, AC-086)")
    check("au départ, ~/locamail-private n'existe pas", not os.path.exists(PRIV))
    s, h, b = http("GET", "/altcha")
    ch = json.loads(b)
    check("GET /altcha → 200 JSON", s == 200 and h.get("content-type", "").startswith("application/json"))
    check("GET /altcha : Cache-Control no-store", "no-store" in h.get("cache-control", ""))
    check("épreuve : algorithme SHA-256, six champs attendus", ch.get("algorithm") == "SHA-256" and
          set(ch) == {"algorithm", "challenge", "maxnumber", "salt", "signature"}, str(ch))
    check("épreuve : défi et signature en SHA-256 hexadécimal", bool(re.fullmatch(r"[0-9a-f]{64}", ch["challenge"])) and
          bool(re.fullmatch(r"[0-9a-f]{64}", ch["signature"])))
    check("épreuve : le nombre à retrouver n'est pas dans la réponse", "number" not in ch)
    check("épreuve : maxnumber raisonnable (1 000 à 1 000 000)", 1000 <= ch["maxnumber"] <= 1_000_000, str(ch["maxnumber"]))
    m = re.fullmatch(r"([0-9a-f]{24})\?expires=(\d+)", ch["salt"])
    check("sel : 24 hex aléatoires + échéance", m is not None, ch["salt"])
    ttl = int(m.group(2)) - int(time.time()) if m else -1
    check("échéance courte : dans les 5 minutes (expiration courte dans le sel)", 0 < ttl <= 305, f"ttl={ttl}")
    check("deux épreuves successives diffèrent (sel aléatoire)", get_challenge()["salt"] != ch["salt"])
    check("le PHP a créé ~/locamail-private, voisin de ~/locamail-www", os.path.isdir(PRIV) and os.path.dirname(PRIV) == os.path.dirname(SITE))
    check("le dossier privé n'est PAS dans la racine web", not os.path.realpath(PRIV).startswith(SITE + os.sep))
    check("le dossier privé créé est en 0700", mode(PRIV) == 0o700, oct(mode(PRIV)))
    kp = os.path.join(PRIV, "altcha.key")
    check("la clé a été générée à la première utilisation", os.path.isfile(kp))
    check("la clé est en 0600", mode(kp) == 0o600, oct(mode(kp)))
    key = key_hex()
    check("la clé : 32 octets aléatoires en hexadécimal", bool(re.fullmatch(r"[0-9a-f]{64}", key)))
    check("la clé est stable entre deux requêtes", (get_challenge(), key_hex() == key)[1])
    check("la signature émise = HMAC-SHA256(clé, sel\\ndéfi) (vérifiée avec ma propre implémentation)",
          ch["signature"] == hmac.new(key.encode(), (ch["salt"] + "\n" + ch["challenge"]).encode(), hashlib.sha256).hexdigest())

    print("== Solution valide (AC-085)")
    ch = get_challenge()
    n = solve(ch)
    good = payload(ch, n)
    s, h, j, b = post(good)
    check("solution valide → 200", s == 200, f"{s} {b!r}")
    check("la réponse porte l'URL de la Release GitHub, exactement", j == {"url": DOWNLOAD_URL}, str(j))
    check("la réponse n'est pas mise en cache", "no-store" in h.get("cache-control", ""))
    check("aucun .dmg n'est servi par le site : la réponse n'est pas un flux", "octet" not in h.get("content-type", "") and "dmg" not in h.get("content-disposition", ""))

    print("== Solution rejouée")
    s, h, j, b = post(good)
    check("même solution rejouée → 403", s == 403, f"{s} {b!r}")
    check("rejeu : corps {error,message} (message en français affichable)", err_shape(j) and j["error"] == "epreuve_deja_utilisee", str(j))
    s2, _, j2, _ = post(good)
    check("rejeu une troisième fois → toujours 403", s2 == 403)
    used = os.path.join(PRIV, "altcha-used.txt")
    check("registre des épreuves utilisées créé dans le dossier privé, en 0600", os.path.isfile(used) and mode(used) == 0o600)
    lines = [l for l in open(used).read().split("\n") if l]
    check("le registre ne contient que des empreintes de 64 hex et des échéances", bool(lines) and all(re.fullmatch(r"[0-9a-f]{64} \d{1,12}", l) for l in lines), str(lines[:2]))
    check("le registre ne contient ni sel, ni nombre, ni signature, ni adresse IP", not any(x in open(used).read() for x in (ch["salt"], ch["signature"], "127.0.0.1")))

    print("== Solution fausse")
    ch = get_challenge()
    n = solve(ch)
    for label, wrong in (("n+1", n + 1), ("0 (sauf si juste)", 0 if n != 0 else 1), ("maxnumber", ch["maxnumber"] if n != ch["maxnumber"] else 0)):
        s, _, j, b = post(payload(ch, wrong))
        check(f"mauvais nombre ({label}) → 403 solution_invalide", s == 403 and err_shape(j) and j["error"] == "solution_invalide", f"{s} {b!r}")
    s, _, j, b = post(payload(ch, n))
    check("la bonne solution du même défi passe encore après trois fausses (une fausse ne brûle pas l'épreuve)", s == 200, f"{s} {b!r}")

    print("== Signature altérée / sel altéré / défi substitué")
    ch = get_challenge()
    n = solve(ch)
    sig = ch["signature"]
    flipped = sig[:-1] + ("0" if sig[-1] != "0" else "1")
    s, _, j, b = post(payload(ch, n, signature=flipped))
    check("dernier caractère de la signature changé → 403 solution_invalide", s == 403 and j and j["error"] == "solution_invalide", f"{s} {b!r}")
    s, _, j, b = post(payload(ch, n, signature=sig.upper()))
    check("signature en majuscules → refusée", s in (400, 403), f"{s}")
    s, _, j, b = post(payload(ch, n, signature="0" * 64))
    check("signature nulle → 403", s == 403)
    # prolongation de l'échéance sans re-signer : le sel est couvert par la signature
    longer = re.sub(r"expires=\d+", f"expires={int(time.time()) + 86400}", ch["salt"])
    chl = dict(ch, salt=longer, challenge=hashlib.sha256((longer + str(n)).encode()).hexdigest())
    s, _, j, b = post(payload(chl, n))
    check("échéance prolongée de 24 h sans signature valide → 403", s == 403 and j and j["error"] == "solution_invalide", f"{s} {b!r}")
    # défi substitué : l'attaquant choisit N=0 (travail nul) et garde la signature d'une vraie épreuve
    trivial = hashlib.sha256((ch["salt"] + "0").encode()).hexdigest()
    s, _, j, b = post(payload(ch, 0, challenge=trivial))
    check("défi remplacé par celui d'un nombre choisi (contourne le travail) avec l'ancienne signature → 403", s == 403 and j and j["error"] == "solution_invalide", f"{s} {b!r}")
    # sel d'une autre épreuve + défi/ signature d'une autre
    ch_b = get_challenge()
    s, _, j, b = post(payload(ch, n, salt=ch_b["salt"]))
    check("sel d'une autre épreuve → 403", s == 403)
    s, _, j, b = post(payload(ch, n, algorithm="SHA-1"))
    check("algorithme SHA-1 annoncé → refusé", s == 403 and j and j["error"] == "solution_invalide", f"{s} {b!r}")
    s, _, j, b = post(payload(ch, n, algorithm="SHA-512"))
    check("algorithme SHA-512 annoncé → refusé", s == 403)
    s, _, j, b = post(payload(ch, n))
    check("l'épreuve intacte passe encore après toutes ces tentatives", s == 200, f"{s} {b!r}")

    print("== Épreuve expirée (signée par la clé du serveur, échéance passée)")
    old = mint(key, int(time.time()) - 5, 1234)
    s, _, j, b = post(payload(old, 1234))
    check("épreuve valablement signée mais échue → 403 epreuve_expiree", s == 403 and j and j["error"] == "epreuve_expiree" and err_shape(j), f"{s} {b!r}")
    old2 = mint(key, int(time.time()) - 86400, 77)
    s, _, j, b = post(payload(old2, 77))
    check("échue depuis un jour → 403 epreuve_expiree", s == 403 and j and j["error"] == "epreuve_expiree", f"{s} {b!r}")
    fresh = mint(key, int(time.time()) + 120, 4242)
    s, _, j, b = post(payload(fresh, 4242))
    check("contrôle témoin : même fabrique, échéance future → 200 (la fabrique de QA est fidèle)", s == 200, f"{s} {b!r}")
    big = mint(key, int(time.time()) + 120, 200001)
    s, _, j, b = post(payload(big, 200001))
    check("nombre au-delà de maxnumber, même signé → refusé", s == 403, f"{s} {b!r}")
    s, _, j, b = post(payload(mint(key, int(time.time()) + 120, 5, sig_key="f" * 64), 5))
    check("épreuve signée par une AUTRE clé → 403 solution_invalide", s == 403 and j and j["error"] == "solution_invalide", f"{s} {b!r}")

    print("== Corps hostiles (aucun 500, forme {error,message})")
    cases = {
        "corps vide": b"",
        "JSON invalide": b"{not json",
        "tableau": b"[]",
        "objet sans payload": b"{}",
        "payload null": b'{"payload":null}',
        "payload nombre": b'{"payload":12}',
        "payload objet": b'{"payload":{"a":1}}',
        "payload vide": b'{"payload":""}',
        "payload pas du base64": b'{"payload":"%%%%"}',
        "payload base64 de texte": json.dumps({"payload": base64.b64encode(b"hello").decode()}).encode(),
        "payload de 4097 caractères": json.dumps({"payload": "A" * 4097}).encode(),
        "SQL": json.dumps({"payload": "'; DROP TABLE users;--"}).encode(),
        "script": json.dumps({"payload": "<script>alert(1)</script>"}).encode(),
    }
    for label, raw in cases.items():
        s, _, j, b = post(raw=raw)
        check(f"{label} → 400 avec {{error,message}}", s == 400 and err_shape(j), f"{s} {b!r}")
    s, _, j, b = post(raw=b'{"payload":"' + b"A" * 9000 + b'"}')
    check("corps de 9 ko → 413", s == 413 and err_shape(j), f"{s} {b!r}")
    s, _, j, b = post(raw=b'{"payload":"' + b"A" * 4_000_000 + b'"}')
    check("corps de 4 Mo → 413 (pas de 500, pas de timeout)", s == 413, f"{s}")
    ch = get_challenge()
    n = solve(ch)
    for label, bad in (("nombre texte", str(n)), ("nombre flottant", float(n)), ("nombre négatif", -1), ("nombre null", None), ("nombre booléen", True)):
        s, _, j, b = post(payload(ch, bad))
        check(f"{label} → 400 ou 403, jamais 200 ni 500", s in (400, 403) and err_shape(j), f"{s} {b!r}")
    inj = base64.b64encode(json.dumps({"algorithm": "SHA-256", "challenge": "' OR 1=1 --", "number": 1, "salt": "../../etc/passwd", "signature": "x"}).encode()).decode()
    s, _, j, b = post(inj)
    check("sel avec chemin / défi SQL → 403, pas 500", s == 403 and err_shape(j), f"{s} {b!r}")
    s, _, j, b = post(payload(ch, n, extra="x" * 100))
    check("champ supplémentaire ignoré, solution juste → 200", s == 200, f"{s} {b!r}")
    for meth in ("PUT", "DELETE", "PATCH"):
        s, h, j, b = post(raw=b"{}", method=meth)
        check(f"{meth} /altcha → 405 avec Allow", s == 405 and "GET" in h.get("allow", "") and "POST" in h.get("allow", ""), f"{s} {h.get('allow')}")
    s, _, _ = http("OPTIONS", "/altcha")
    check("OPTIONS /altcha → 405", s == 405, str(s))
    s, h, b = http("HEAD", "/altcha")
    check("HEAD /altcha → pas de 500", s < 500, str(s))
    s, _, b = http("GET", "/altcha?payload=abc&x=" + "A" * 3000)
    check("GET avec paramètres → 200 (ignorés)", s == 200)
    s, _, b = http("GET", "/altcha/")
    check("/altcha/ (barre finale) → 200 JSON", s == 200 and b.startswith(b"{"), f"{s}")
    s, _, b = http("GET", "/altcha.php")
    check("/altcha.php direct → pas de 500", s < 500, str(s))

    print("== Concurrence : une solution lancée 12 fois en parallèle ne passe qu'une fois")
    ch = get_challenge()
    p = payload(ch, solve(ch))
    results: list[int] = []
    lock = threading.Lock()

    def worker(pl: str):
        s, _, j, _ = post(pl)
        with lock:
            results.append(s)

    ths = [threading.Thread(target=worker, args=(p,)) for _ in range(12)]
    [t.start() for t in ths]
    [t.join() for t in ths]
    check("exactement un 200, onze 403, aucun 5xx", sorted(results) == [200] + [403] * 11, str(sorted(results)))

    print("== Concurrence : 12 solutions distinctes en parallèle, puis rejeu de chacune")
    chs = [get_challenge() for _ in range(12)]
    pls = [payload(c, solve(c)) for c in chs]
    results = []
    ths = [threading.Thread(target=worker, args=(pl,)) for pl in pls]
    [t.start() for t in ths]
    [t.join() for t in ths]
    check("les 12 solutions distinctes passent (le verrou ne perd rien, ne bloque rien)", results.count(200) == 12, str(sorted(results)))
    replays = [post(pl)[0] for pl in pls]
    check("le rejeu de chacune des 12 est refusé (aucune mise à jour perdue dans le registre)", replays == [403] * 12, str(replays))

    print("== Clé : régénération, droits, corruption")
    ch_old = get_challenge()
    n_old = solve(ch_old)
    os.chmod(kp, 0o644)
    get_challenge()
    check("clé laissée en 0644 → ramenée à 0600 par le PHP", mode(kp) == 0o600, oct(mode(kp)))
    check("la clé n'a pas changé après réparation des droits", key_hex() == key)
    os.remove(kp)
    s, _, b = http("GET", "/altcha")
    check("clé supprimée → GET régénère une clé et répond 200", s == 200 and os.path.isfile(kp))
    key2 = key_hex()
    check("nouvelle clé différente, en 0600", key2 != key and mode(kp) == 0o600)
    s, _, j, b = post(payload(ch_old, n_old))
    check("épreuve émise avec l'ancienne clé → refusée après changement de clé", s == 403 and j and j["error"] == "solution_invalide", f"{s} {b!r}")
    with open(kp, "w") as f:
        f.write("pas-une-cle\n")
    s, _, b = http("GET", "/altcha")
    key3 = key_hex()
    check("clé corrompue → régénérée (hex 64), pas de 500", s == 200 and re.fullmatch(r"[0-9a-f]{64}", key3) is not None and key3 != "pas-une-cle", f"{s} {key3[:12]}")
    key = key3
    check("l'épreuve émise avec la clé régénérée est acceptée", (lambda c: post(payload(c, solve(c)))[0] == 200)(get_challenge()))

    print("== Clé : jamais servie, aucune fuite")
    secret_urls = ["/altcha.key", "/locamail-private/altcha.key", "/../locamail-private/altcha.key",
                   "/%2e%2e/locamail-private/altcha.key", "/_lib/../altcha.key", "/altcha-used.txt",
                   "/install-count.txt", "/_lib/altcha.php", "/_lib/common.php", "/config.php",
                   "/config.example.php", "/verify-turnstile.php", "/.htaccess", "/_lib/", "/altcha.php.bak"]
    leaks = []
    for u in secret_urls:
        try:
            s, h, b = http("GET", u)
        except Exception as e:  # noqa
            continue
        text = b.decode("utf-8", "replace") + str(h)
        if key in text or "hash_hmac" in text or "random_bytes" in text or "<?php" in text:
            leaks.append((u, s))
    check("aucune de ces URL ne renvoie la clé ni du code PHP", not leaks, str(leaks))
    for u in ("/altcha.key", "/altcha-used.txt", "/install-count.txt", "/config.php", "/_lib/altcha.php", "/_lib/common.php", "/.htaccess"):
        s, _, b = http("GET", u)
        check(f"{u} → 403 ou 404", s in (403, 404), str(s))
    for u in ("/locamail-private/altcha.key", "/../locamail-private/altcha.key"):
        s, _, b = http("GET", u)
        check(f"{u} → 400/403/404 ou la coquille de l'application, jamais la clé", s in (400, 403, 404) or (s == 200 and b'<div id="root">' in b and key.encode() not in b), str(s))
    # parcours exhaustif : chaque fichier du site, demandé tel quel
    served = 0
    leaked = []
    for root, _, files in os.walk(SITE):
        for fn in files:
            rel = "/" + os.path.relpath(os.path.join(root, fn), SITE)
            s, h, b = http("GET", rel)
            served += 1
            if key.encode() in b or key.encode() in str(h).encode():
                leaked.append(rel)
    check(f"parcours des {served} fichiers du site par HTTP : la clé n'apparaît dans aucune réponse", not leaked, str(leaked))
    check("la clé n'est contenue dans aucun fichier du site", subprocess.run(["grep", "-rIl", key, SITE], capture_output=True).returncode == 1)
    # réponses d'erreur et journaux
    all_bodies = b"".join([http("GET", "/altcha")[2], post(raw=b"{")[3], post(payload(mint(key, int(time.time()) - 9, 1), 1))[3]])
    check("ni la clé ni un chemin du disque dans les réponses de l'épreuve", key.encode() not in all_bodies and b"locamail-private" not in all_bodies and HOME.encode() not in all_bodies)
    logtxt = ""
    for fn in ("php-error.log", "fpm-error.log", "httpd-error.log"):
        p = os.path.join(T, fn)
        if os.path.exists(p):
            logtxt += open(p, errors="replace").read()
    check("les journaux PHP/FPM/Apache ne contiennent ni la clé ni une solution", key not in logtxt and "payload" not in logtxt, logtxt[-200:])
    cookies = [http("GET", "/altcha")[1].get("set-cookie"), post(payload(get_challenge(), 0))[1].get("set-cookie")]
    check("aucun cookie posé par /altcha", cookies == [None, None], str(cookies))

    print("== Dossier privé impossible : fail-closed sans fuite")
    os.remove(kp)
    os.chmod(PRIV, 0o500)
    s, h, b = http("GET", "/altcha")
    j = json.loads(b) if b[:1] == b"{" else None
    check("clé impossible à écrire → GET 503 {error,message} (aucune épreuve sans clé)", s == 503 and err_shape(j), f"{s} {b!r}")
    check("la réponse 503 ne cite aucun chemin", b"locamail" not in b and b"/" not in b.replace(b"\\/", b""), b.decode())
    s, _, j, b = post(payload(mint("a" * 64, int(time.time()) + 100, 3), 3))
    check("POST pendant la panne → 503, jamais 200", s == 503, f"{s} {b!r}")
    os.chmod(PRIV, 0o700)
    s, _, b = http("GET", "/altcha")
    check("dossier réparé → le service reprend (200)", s == 200)
    key = key_hex()

    print("== Registre : purge des échues, et fail-closed s'il est inutilisable")
    # une entrée échue est retirée dès la prochaine consommation (le registre ne grossit pas indéfiniment)
    ghost = hashlib.sha256(b"fantome-qa").hexdigest()
    with open(used, "a") as f:
        f.write(f"{ghost} {int(time.time()) - 100}\n")
    ch = get_challenge()
    post(payload(ch, solve(ch)))
    check("une entrée échue du registre est purgée à la consommation suivante", ghost not in open(used).read())
    ch = get_challenge()
    p_ro = payload(ch, solve(ch))
    os.chmod(used, 0o400)
    s, _, j, b = post(p_ro)
    check("registre illisible en écriture → POST 503 (fail-closed), jamais 200", s == 503 and err_shape(j), f"{s} {b!r}")
    os.chmod(used, 0o600)
    s, _, j, b = post(p_ro)
    check("registre réparé → la même solution, jamais consommée, passe (200)", s == 200, f"{s} {b!r}")

    print("== Fichiers déposés par erreur dans la racine web : jamais servis (défense en profondeur)")
    for fn in ("altcha.key", "altcha-used.txt", "install-count.txt", "config.php", "LocaMail.dmg", ".env"):
        with open(os.path.join(SITE, fn), "w") as f:
            f.write("ne-doit-jamais-sortir")
        s, _, b = http("GET", "/" + fn)
        check(f"{fn} déposé dans la racine web → 403", s == 403 and b"ne-doit-jamais-sortir" not in b, str(s))
        os.remove(os.path.join(SITE, fn))
    s, _, b = http("GET", "/assets/")
    check("/assets/ : pas de listing de dossier", b"Index of" not in b and s in (403, 404), str(s))
    s, _, b = http("GET", "/_lib/altcha.php")
    check("/_lib/altcha.php → 403 (le code PHP interne n'est ni exécuté ni servi)", s == 403 and b"<?php" not in b, str(s))

    print("== Compteur d'installations : inchangé (AC-083, pas de régression)")
    s, _, b = http("POST", "/install-ping", b'{"v":1}', {"Content-Type": "application/json"})
    check('POST /install-ping {"v":1} → 204', s == 204, f"{s} {b!r}")
    cnt = os.path.join(PRIV, "install-count.txt")
    check("le compteur est dans le dossier privé voisin (0700, hors racine web)", os.path.isfile(cnt) and mode(PRIV) == 0o700)
    print(f"  info le compteur est en {oct(mode(cnt))} (comportement du LOT-33, sans secret ; le dossier est en 0700)")
    s, _, b = http("POST", "/install-ping", b'{"v":2}', {"Content-Type": "application/json"})
    check("version inconnue → 400", s == 400, str(s))

    print("== Aucun tiers, aucun Cloudflare dans ce que reçoit le visiteur (AC-087)")
    r = subprocess.run(["grep", "-rIiE", "cloudflare|turnstile|siteverify|challenges\\.", SITE], capture_output=True, text=True)
    check("aucun fichier servi ne mentionne Cloudflare, Turnstile, siteverify", r.returncode == 1, r.stdout[:300])
    s, h, b = http("GET", "/")
    csp = h.get("content-security-policy", "")
    check("CSP servie : aucune origine externe (http:/https:)", csp != "" and not re.search(r"https?:", csp), csp)
    check("CSP servie : script-src 'self'; worker-src 'self'; pas de blob:, unsafe-eval", "script-src 'self';" in csp and "worker-src 'self';" in csp and "blob:" not in csp and "unsafe-eval" not in csp)
    s, h2, b = http("GET", "/altcha")
    check("la CSP couvre aussi /altcha", h2.get("content-security-policy") == csp)


if __name__ == "__main__":
    try:
        main()
    except Exception as e:  # noqa
        FAIL += 1
        import traceback
        traceback.print_exc()
        print(f"  FAIL exception : {e!r}")
    finally:
        cleanup()
    print()
    print(f"{'PASS' if FAIL == 0 else 'FAIL'} — {PASS} contrôles réussis, {FAIL} échec(s)")
    sys.exit(0 if FAIL == 0 else 1)
