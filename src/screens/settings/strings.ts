/**
 * Chaînes FR de l'écran Réglages (LOT-23.12) : droits RGPD (export, purge,
 * rétention — REQ-031) et désinstallation (REQ-006). Texte brut uniquement.
 *
 * Hotfix LOT-V2-03e : `journal` porte le seul titre de la section Journal
 * désormais nichée ici (ses propres sous-titres — « Contrôles du tri »,
 * « Historique des actions » — restent dans `journalStrings`, inchangés).
 */
export const settingsFr = {
  /** Apparence (LOT-26/28, REQ-052/053, D-018) : Peps, Clair ou Sombre ; le choix est conservé entre les lancements. */
  apparence: {
    titre: "Apparence",
    peps: "Peps",
    clair: "Clair",
    sombre: "Sombre",
    aide: "Peps reprend les couleurs de la charte Pep's Development.",
  },
  journal: {
    titre: "Journal",
  },
  export: {
    titre: "Exporter mes données",
    texte:
      "Produit, sur ce Mac, un export de vos données de tri (classifications, journal, règles, exemples de correction) dans un fichier lisible.",
    bouton: "Exporter mes données",
    enCours: "Export en cours…",
    succes: "Export terminé. Fichier :",
  },
  purge: {
    titre: "Effacer toutes mes données",
    texte:
      "Supprime définitivement, sur ce Mac, les classifications, le journal, les règles et les exemples de correction. Votre boîte Gmail n'est pas modifiée.",
    bouton: "Effacer toutes mes données",
    motCle: "SUPPRIMER",
    dialogueTitre: "Confirmer l'effacement de toutes les données",
    dialogueTexte:
      "Cette action est irréversible : toutes les données de tri stockées sur ce Mac (classifications, journal, règles, exemples de correction) seront supprimées. Votre boîte Gmail n'est pas modifiée.",
    champLabel: (motCle: string) => `Tapez ${motCle} pour confirmer`,
    confirmer: "Effacer définitivement",
    enCours: "Effacement en cours…",
    annuler: "Annuler",
    succes: "Toutes les données locales ont été effacées. LocaMail repart d'un état neuf.",
  },
  retention: {
    titre: "Rétention des données de tri",
    texte: "Les données de tri plus anciennes que ce seuil sont supprimées automatiquement.",
    champLabel: "Seuil de rétention (jours)",
    enregistrer: "Enregistrer",
    enregistrementEnCours: "Enregistrement…",
    succes: (jours: number) => `Rétention enregistrée : ${jours} jour${jours > 1 ? "s" : ""}.`,
    erreurValeur: "Indiquez un nombre entier de jours, supérieur ou égal à 1.",
  },
  uninstall: {
    titre: "Désinstaller LocaMail",
    texte:
      "Arrête le moteur IA local, supprime le modèle téléchargé et toutes les données stockées sur ce Mac, et révoque l'accès à Gmail si vous êtes en ligne.",
    bouton: "Désinstaller LocaMail",
    dialogueTitre: "Confirmer la désinstallation",
    dialogueTexte:
      "LocaMail va : arrêter le moteur IA local, supprimer le modèle téléchargé, effacer toutes les données stockées sur ce Mac, et révoquer l'accès à votre boîte Gmail si vous êtes en ligne. Cette action est irréversible.",
    confirmer: "Désinstaller",
    enCours: "Désinstallation en cours…",
    annuler: "Annuler",
    succes: "LocaMail a été désinstallé.",
  },
  confidentialite: {
    titre: "Confidentialité",
    politique: "Lire la politique de confidentialité",
  },
  /**
   * Ping d'installation anonyme, opt-in (LOT-V2-14, REQ-040). Réutilise le
   * réglage de télémétrie V1 (`get_telemetry_setting`/`set_telemetry_setting`) —
   * un seul contrôle, désactivé par défaut, aucun contenu ni identifiant
   * transmis (comptage seul).
   */
  installPing: {
    titre: "Signaler mon installation (anonyme)",
    texte:
      "Envoie, une seule fois, un comptage anonyme de votre installation à locamail.fr (aucun contenu de mail, aucun identifiant). Désactivé par défaut.",
    etat: (actif: boolean) => (actif ? "Activé" : "Désactivé"),
    activer: "Activer",
    desactiver: "Désactiver",
  },
  /**
   * Relance explicite de l'analyse de style (LOT-V2-09, étape 3) — jamais
   * automatique : seule cette action appelle `start_style_analysis` depuis
   * cet écran (REQ-033/036). `startStyleAnalysis` (`@/ipc`) relance
   * toujours, même après un profil déjà `Done` (HANDOFF LOT-V2-06).
   */
  styleAnalysis: {
    titre: "Style d'écriture",
    texte:
      "Relance l'analyse de vos 300 derniers mails envoyés pour mettre à jour le style appris par LocaMail (ton, formules, signature).",
    bouton: "Relancer l'analyse de style",
    enCours: "Relance en cours…",
    succes: "Analyse de style relancée.",
  },
} as const;
