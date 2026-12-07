/**
 * Chaînes FR de l'écran Journal : historique des actions, pause globale et
 * liste d'exclusion (REQ-022, REQ-023 — LOT-23.11). Texte brut uniquement.
 */
export const journalStrings = {
  controles: {
    titre: "Contrôles du tri",
  },
  pause: {
    enPauseTitre: "Tri en pause — aucune nouvelle action",
    enPauseTexte: "Aucune action de tri n'est appliquée tant que le tri est en pause.",
    actifTitre: "Tri actif",
    actifTexte: "Toute nouvelle action de tri est appliquée automatiquement.",
    mettreEnPause: "Mettre en pause le tri",
    reprendre: "Reprendre le tri",
    enCours: "Mise à jour…",
  },
  exclusions: {
    titre: "Liste d'exclusion",
    aide: "Les mails correspondants ne sont pas traités par le tri automatique.",
    vide: "Aucune exclusion pour l'instant.",
    typeLabel: "Type",
    valeurLabel: "Valeur",
    valeurPlaceholder: "ex. promo@exemple.fr",
    ajouter: "Ajouter",
    ajoutEnCours: "Ajout…",
    retirer: "Retirer",
    retraitEnCours: "Retrait…",
    typeExpediteur: "Expéditeur",
    typeLibelle: "Libellé",
    typeDossier: "Dossier",
  },
  historique: {
    titre: "Historique des actions",
    vide: "Aucune action pour l'instant.",
    cible: "Cible",
    actionClasser: "Mail classé",
    actionCorriger: "Classification corrigée",
    actionPause: "Tri mis en pause",
    actionReprise: "Tri repris",
    actionExclure: "Exclusion ajoutée",
    actionInclure: "Exclusion retirée",
  },
} as const;
