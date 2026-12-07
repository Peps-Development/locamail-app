#!/bin/bash
# recette-dev.sh — Lance LocaMail en build debug avec les modes recette.
#
#   LOCAMAIL_DEV_FILE_SECRETS=1   secrets en fichiers 0600 au lieu du Trousseau
#                                 (pas de popup Trousseau à chaque recompilation)
#   LOCAMAIL_DEV_NO_HD_HINT=1     Google ne filtre pas les comptes par domaine
#   LOCAMAIL_DEV_ALLOW_CONSUMER=1 un compte @gmail.com est accepté (checkpoint 4,
#                                 en attendant un compte Workspace — LOT-21)
#
# Ces trois modes n'existent qu'en build debug : jamais compilés en release.
#
# Usage : scripts/recette-dev.sh            (les trois modes)
#         scripts/recette-dev.sh --strict   (sans ALLOW_CONSUMER : un @gmail.com
#                                            est refusé, comme au checkpoint 3)
set -euo pipefail
cd "$(dirname "$0")/.."

export LOCAMAIL_DEV_FILE_SECRETS=1
export LOCAMAIL_DEV_NO_HD_HINT=1
if [ "${1:-}" != "--strict" ]; then
  export LOCAMAIL_DEV_ALLOW_CONSUMER=1
fi

echo "LocaMail — recette dev (debug)"
echo "  secrets fichiers : oui | indice hd : retiré | compte gmail.com : ${LOCAMAIL_DEV_ALLOW_CONSUMER:+accepté}${LOCAMAIL_DEV_ALLOW_CONSUMER:-refusé}"
exec npm run tauri dev
