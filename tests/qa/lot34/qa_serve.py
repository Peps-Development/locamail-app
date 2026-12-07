#!/usr/bin/env python3
"""LOT-34 QA : sert le paquet derrière Apache 2.4 + PHP-FPM (même disposition qu'un compte OVH que
`qa_apache_e2e.py`, dont il réutilise le démarrage) puis attend, pour qu'un navigateur le visite.

    python3 -I tests/qa/lot34/qa_serve.py <dossier-paquet> <port> -- <commande...>

Lance <commande...> une fois le serveur prêt (la variable QA_URL contient l'adresse), puis arrête
tout et reprend le code de sortie de la commande. 127.0.0.1 seulement.
"""
import importlib.util
import sys
sys.dont_write_bytecode = True
import os
import subprocess
import sys

here = os.path.dirname(os.path.abspath(__file__))
sep = sys.argv.index("--")
pkg, port, cmd = sys.argv[1], sys.argv[2], sys.argv[sep + 1:]
sys.argv = [sys.argv[0], pkg, port]
spec = importlib.util.spec_from_file_location("qa_apache_e2e", os.path.join(here, "qa_apache_e2e.py"))
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)  # définit les fonctions ; main() n'est pas lancé (garde __main__)
rc = 1
try:
    mod.start_servers()
    env = dict(os.environ, QA_URL=f"http://127.0.0.1:{port}")
    rc = subprocess.run([c.replace("$QA_URL", env["QA_URL"]) for c in cmd], env=env).returncode
finally:
    mod.cleanup()
sys.exit(rc)
