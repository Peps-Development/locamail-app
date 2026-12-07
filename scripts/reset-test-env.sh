#!/usr/bin/env bash
# Remet le poste dans l'état « premier lancement » avant une recette complète :
# supprime les données de l'app (modèle IA, base, secrets en fichier, marqueur
# de bascule Trousseau). Les entrées éventuelles du Trousseau ne sont pas
# touchées. À relancer après la recette pour libérer l'espace du modèle.
set -euo pipefail

DATA_DIR="$HOME/Library/Application Support/fr.locamail.app"

if pgrep -x locamail >/dev/null; then
  echo "LocaMail est ouverte : quittez-la (⌘Q) puis relancez ce script." >&2
  exit 1
fi

if [[ ! -e "$DATA_DIR" ]]; then
  echo "Rien à supprimer : $DATA_DIR est absent."
  exit 0
fi

du -sh "$DATA_DIR"
rm -rf "$DATA_DIR"
echo "Données LocaMail supprimées."
df -h / | tail -1
