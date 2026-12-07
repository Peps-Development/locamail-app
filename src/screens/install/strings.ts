/**
 * Chaînes FR de l'écran d'installation (LOT-11) et du parcours grand public
 * en 3 clics qui l'enchaîne avec la connexion et la récupération (LOT-V2-03,
 * REQ-033). Tenues à part de `src/lib/i18n.ts` pour éviter les conflits entre
 * lots UI parallèles. Aucune instruction n'invite à ouvrir le Terminal.
 */
import type { InstallStep, InstallStepStatus } from "@/ipc";

export const installFr = {
  intro:
    "LocaMail installe une IA qui tourne entièrement sur ce Mac. Aucun mail ne quitte votre ordinateur.",
  /** Libellé imposé (REQ-033, clic 1/3). */
  installer: "Installer mon IA locale",
  reprendre: "Reprendre l'installation",
  reessayerInstall: "Relancer l'installation",
  verifierANouveau: "Vérifier à nouveau",
  verificationEnCours: "Vérification de ce Mac…",
  installationEnCours: "Installation en cours…",
  progressionGlobale: "Progression de l'installation",
  progressionEtape: "Progression de l'étape en cours",
  listeEtapes: "Étapes de l'installation",
  etapes: {
    preflight: "Vérification de ce Mac",
    engine: "Démarrage du moteur IA",
    model: "Téléchargement du modèle",
    alias: "Préparation du modèle",
    inference_test: "Test final de l'IA",
    gpu: "Vérification des performances",
  } satisfies Record<InstallStep, string>,
  statuts: {
    pending: "En attente",
    running: "En cours",
    done: "Terminé",
    failed: "Échec",
  } satisfies Record<InstallStepStatus, string>,
  systemeOk: "Ce Mac remplit toutes les conditions.",
  bloqueTitre: "Ce Mac ne peut pas accueillir l'IA locale",
  bloqueRien: "Rien n'a été téléchargé. Corrigez les points ci-dessous puis vérifiez à nouveau.",
  requis: "Requis",
  constate: "Ce Mac",
  conseils: {
    arch: "LocaMail nécessite un Mac équipé d'une puce Apple (M1 ou plus récente).",
    macos_version:
      "Mettez à jour macOS depuis Réglages Système › Général › Mise à jour de logiciels.",
    ram: "La mémoire vive ne peut pas être augmentée sur ce Mac : utilisez un Mac plus récent.",
    disk: "Libérez de l'espace disque (corbeille, anciens fichiers volumineux) puis vérifiez à nouveau.",
    file_vault:
      "Activez FileVault dans Réglages Système › Confidentialité et sécurité › FileVault, puis vérifiez à nouveau.",
  },
  repriseTitre: "Installation déjà commencée",
  reprise:
    "L'installation reprendra là où elle s'était arrêtée, sans refaire les étapes terminées.",
  testFinalOk: "Test final réussi : l'IA répond correctement.",
  termineTitre: "Votre IA est installée",
  termine: "Tout est prêt. Vous pouvez passer à la connexion de votre boîte Gmail.",
  perfReduitesTitre: "Performances réduites",
  perfReduites:
    "Le modèle ne tient pas entièrement dans la mémoire graphique de ce Mac : les réponses seront plus lentes.",
  perfSuggestion:
    "Conseil : demandez à votre administrateur un profil de modèle plus léger pour retrouver de bonnes performances.",
  echecTitre: "L'installation n'a pas abouti",
  echecAide:
    "Vous pouvez relancer l'installation : les étapes déjà terminées ne seront pas refaites. Si le problème persiste, exportez les logs pour le support.",
  exporterLogs: "Exporter les logs",
  exportEnCours: "Export des logs…",
  logsExportes: "Logs enregistrés ici :",
  exportEchec: "Impossible d'exporter les logs.",

  // --- Parcours grand public 3 clics (LOT-V2-03, REQ-033/008) ---------------
  // Clic 1/3 : voir `installer` ci-dessus. Clics 2/3 et 3/3 ci-dessous.
  etape: (n: 2 | 3, label: string) => `Étape ${n} sur 3 · ${label}`,
  /** Libellé imposé (REQ-033, clic 2/3). Bouton ET en-tête d'étape. */
  connecterGmail: "Connecter mon Gmail",
  connecterAide:
    "Connectez n'importe quel compte Gmail — personnel ou professionnel. Aucune configuration n'est nécessaire.",
  // Message d'échec de connexion : voir `connectFr.compte.connexionEchec`
  // (`connect/strings.ts`), seule source de vérité — réutilisé tel quel pour
  // rester cohérent avec l'écran de reconnexion autonome (M2, revue LOT-V2-03).
  /** Libellé imposé (REQ-033, clic 3/3). Bouton ET en-tête d'étape. */
  recupererMails: "Récupérer mes mails",
  recupererAide:
    "LocaMail récupère vos mails récents et les classe sur ce Mac. Rien n'est jamais modifié dans Gmail.",
  recuperationEnCours: "Récupération et classement en cours…",
  mailsRecuperes: (count: number) =>
    `${count} mail${count > 1 ? "s" : ""} classé${count > 1 ? "s" : ""}`,
  listeMailsRecuperes: "Mails récupérés",
  aucunMailRecupere: "Aucun mail à classer pour l'instant.",
  /** Bandeau de complétion (étape 3, hotfix LOT-V2-03c) : affiché en revenant
   * sur cette étape une fois la récupération déjà terminée — jamais de
   * nouveau clic requis. */
  mailsRecuperesTitre: "Mails récupérés",
  // Message de premier lancement de l'analyse de style : voir
  // `fr.styleAnalyse` (`@/lib/i18n`) — partagé avec `Dashboard.tsx` (M1,
  // revue LOT-V2-03 : la reprise « connecté mais jamais récupéré » atterrit
  // sur le tableau de bord, qui doit afficher le même message).
} as const;
