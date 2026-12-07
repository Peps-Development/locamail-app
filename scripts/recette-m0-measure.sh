#!/usr/bin/env bash
# recette-m0-measure.sh — Aide OPTIONNELLE et en LECTURE SEULE pour la recette
# matérielle LOT-21 (docs/recette-m0.md).
#
# Ce script ne fait AUCUNE action sur l'app ni sur Gmail : il lit
# /api/ps du moteur Ollama embarqué LocaMail déjà lancé (via l'app elle-même,
# étape 1 de la recette) et quelques informations machine, puis affiche un
# tableau Markdown à coller tel quel dans le rapport de recette.
#
# À lancer APRÈS la recette (l'app tourne, le test d'inférence / la
# mini-simulation ont déjà été faits dans l'app — voir docs/recette-m0.md).
# La recette elle-même ne demande jamais d'ouvrir un terminal ; ce script
# est un outil d'appoint pour l'éditeur/recetteur, pas une étape du
# parcours utilisateur final.
#
# Usage : bash scripts/recette-m0-measure.sh
#
# Dépendances : outils macOS standard (sw_vers, sysctl, lsof, curl) + python3
# (déjà présent sur tout Mac avec Xcode Command Line Tools installés, requis
# pour builder LocaMail — voir README.md § Prérequis). Aucune dépendance
# supplémentaire.
set -uo pipefail

bold() { printf '\033[1m%s\033[0m\n' "$1"; }
warn() { printf '⚠️  %s\n' "$1" >&2; }

echo "LocaMail — mesures recette M0 (lecture seule)"
echo "================================================"
echo

# ---------------------------------------------------------------------------
# 1) Informations machine (indépendant du moteur)
# ---------------------------------------------------------------------------
MACOS_VERSION="$(sw_vers -productVersion 2>/dev/null || echo 'inconnue')"
MACOS_BUILD="$(sw_vers -buildVersion 2>/dev/null || echo 'inconnu')"
CHIP="$(sysctl -n machdep.cpu.brand_string 2>/dev/null || echo 'inconnue')"
MODEL_ID="$(sysctl -n hw.model 2>/dev/null || echo 'inconnu')"
RAM_BYTES="$(sysctl -n hw.memsize 2>/dev/null || echo 0)"
RAM_GB="$(python3 -c "print(round(${RAM_BYTES} / (1024**3)))" 2>/dev/null || echo '?')"

bold "Machine"
echo "- macOS          : ${MACOS_VERSION} (build ${MACOS_BUILD})"
echo "- Puce           : ${CHIP:-inconnue} (${MODEL_ID})"
echo "- RAM            : ${RAM_GB} Go"
echo

# ---------------------------------------------------------------------------
# 2) Port du moteur Ollama embarqué LocaMail
#
# Le port est choisi aléatoirement par l'OS à chaque lancement (voir
# src-tauri/src/engine/process.rs) : il n'y a pas de port fixe à interroger,
# et il n'est pas exposé par une commande IPC de l'app. On le retrouve en
# cherchant le processus "ollama" lancé par l'app (ressource bundlée) et en
# lisant le port TCP en écoute avec lsof — outil standard macOS, lecture
# seule, aucune action sur le processus.
# ---------------------------------------------------------------------------
bold "Moteur Ollama (LocaMail)"

OLLAMA_PID="$(pgrep -x ollama 2>/dev/null | head -n1)"
if [ -z "${OLLAMA_PID:-}" ]; then
  warn "Aucun processus 'ollama' trouvé."
  echo "- Statut         : MOTEUR NON DÉMARRÉ"
  echo
  echo "→ Lancez l'app LocaMail et terminez au moins l'étape 1 de la recette"
  echo "  (installation / test d'inférence) avant de relancer ce script."
  echo "  Si l'app est bien ouverte et que ce message persiste, le moteur a"
  echo "  pu s'arrêter (voir le journal de l'app, export via le bouton"
  echo "  « Exporter les journaux » de LocaMail) — ce n'est pas une panne de"
  echo "  ce script, seule l'app peut relancer le moteur."
  echo
  OLLAMA_PORT=""
else
  OLLAMA_PORT="$(lsof -nP -a -p "${OLLAMA_PID}" -iTCP -sTCP:LISTEN 2>/dev/null \
    | awk 'NR>1 {print $9}' | sed -n 's/.*:\([0-9]*\)$/\1/p' | head -n1)"
  if [ -z "${OLLAMA_PORT:-}" ]; then
    warn "Processus ollama trouvé (pid ${OLLAMA_PID}) mais aucun port TCP en écoute détecté."
    echo "- Statut         : PORT INTROUVABLE"
    echo
  else
    echo "- PID            : ${OLLAMA_PID}"
    echo "- Port détecté   : ${OLLAMA_PORT} (loopback 127.0.0.1, port aléatoire — normal)"
    echo
  fi
fi

# ---------------------------------------------------------------------------
# 3) /api/ps — part du modèle résidente en VRAM
# ---------------------------------------------------------------------------
VRAM_LINE="— (moteur non interrogé)"
PS_JSON=""
if [ -n "${OLLAMA_PORT:-}" ]; then
  PS_JSON="$(curl -s --max-time 5 "http://127.0.0.1:${OLLAMA_PORT}/api/ps" 2>/dev/null)"
  if [ -z "${PS_JSON}" ]; then
    warn "/api/ps n'a pas répondu (moteur en cours de démarrage ? pare-feu local ?)."
    VRAM_LINE="— (aucune réponse de /api/ps, réessayez dans quelques secondes)"
  elif [ "${PS_JSON}" = "{}" ] || [ "${PS_JSON}" = '{"models":[]}' ]; then
    warn "/api/ps répond mais ne liste aucun modèle chargé — lancez un test d'inférence ou la mini-simulation dans l'app, puis relancez ce script immédiatement après (le modèle se décharge après un délai d'inactivité)."
    VRAM_LINE="— (aucun modèle chargé en mémoire au moment de la mesure)"
  else
    VRAM_LINE="$(python3 - "${PS_JSON}" <<'PYEOF'
import json, sys
try:
    data = json.loads(sys.argv[1])
except Exception as exc:
    print(f"— (réponse /api/ps illisible : {exc})")
    sys.exit(0)
models = data.get("models") or []
if not models:
    print("— (aucun modèle chargé)")
    sys.exit(0)
lines = []
for m in models:
    name = m.get("name") or m.get("model") or "?"
    size = m.get("size")
    size_vram = m.get("size_vram")
    if isinstance(size, (int, float)) and size > 0 and isinstance(size_vram, (int, float)):
        pct = round(100 * size_vram / size, 1)
        lines.append(f"{name} : {pct} % en VRAM ({size_vram} / {size} octets)")
    else:
        lines.append(f"{name} : tailles indisponibles dans la réponse ({m})")
print(" ; ".join(lines))
PYEOF
)"
  fi
fi
echo "- /api/ps (VRAM) : ${VRAM_LINE}"
echo

# ---------------------------------------------------------------------------
# 4) Sortie Markdown à coller dans docs/recette-m0.md / outputs/quality-gates/recette-m0.md
# ---------------------------------------------------------------------------
bold "— Bloc Markdown à copier-coller dans le rapport —"
echo
cat <<MDEOF
| Champ | Valeur mesurée |
|---|---|
| Date de la mesure | $(date '+%Y-%m-%d %H:%M %Z') |
| macOS | ${MACOS_VERSION} (build ${MACOS_BUILD}) |
| Puce | ${CHIP:-inconnue} (${MODEL_ID}) |
| RAM | ${RAM_GB} Go |
| Port moteur Ollama (aléatoire) | ${OLLAMA_PORT:-non détecté} |
| \`/api/ps\` — part VRAM | ${VRAM_LINE} |
MDEOF
echo
echo "(Ce script ne modifie rien : il ne fait que lire /api/ps et des"
echo "informations machine en local. Aucun appel réseau hors 127.0.0.1.)"
