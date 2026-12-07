/**
 * Chaînes d'interface en français (SPEC §8.1 — cible non technique).
 *
 * Toute chaîne visible passe par ce module : un seul endroit à relire, et un
 * point d'entrée unique si une autre langue est ajoutée un jour.
 */
import type { ScreenId } from "@/lib/navigation";
import type { EmailCategory, PreflightIssueCode } from "@/ipc";
import type { DashboardBox } from "@/lib/categories";

export const fr = {
  app: {
    nom: "LocaMail",
    signature: "Tri Gmail par IA locale",
    navigation: "Navigation principale",
    replierMenu: "Replier le menu",
    deplierMenu: "Déplier le menu",
    chargement: "Chargement…",
  },
  ecrans: {
    onboarding: { titre: "Installation", description: "Installer l'IA locale sur ce Mac." },
    connect: {
      titre: "Connexion Gmail",
      description: "Importer la configuration et connecter votre boîte.",
    },
    dashboard: {
      titre: "Tableau de bord",
      description: "Mails classés par l'IA locale, en lecture seule.",
    },
    settings: {
      titre: "Réglages",
      description:
        "Journal des actions de tri, pause globale, liste d'exclusion, droits RGPD (export, purge, rétention) et désinstallation.",
    },
  } satisfies Record<ScreenId, { titre: string; description: string }>,
  etats: {
    indisponibleTitre: "Pas encore disponible",
    indisponible:
      "Cette fonction arrive dans une prochaine version de LocaMail. Rien n'a été modifié.",
    erreurTitre: "Une erreur est survenue",
    reessayer: "Réessayer",
    vide: "Aucune donnée pour l'instant.",
  },
  onboarding: {
    installer: "Installer mon IA",
    verifier: "Vérifier ce Mac",
    progression: "Progression de l'installation",
    systemeOk: "Ce Mac remplit toutes les conditions.",
    requis: "requis",
    constate: "constaté",
    prerequis: {
      arch: "Processeur Apple Silicon",
      macos_version: "Version de macOS",
      ram: "Mémoire vive",
      disk: "Espace disque libre",
      file_vault: "Chiffrement FileVault",
    } satisfies Record<PreflightIssueCode, string>,
  },
  /**
   * Message de premier lancement de l'analyse de style (REQ-036). Partagé
   * entre `Onboarding.tsx` (clic 3) et `Dashboard.tsx` (reprise « connecté
   * mais jamais récupéré » — M1, revue LOT-V2-03) : seule source de vérité,
   * pour que les deux parcours montrent exactement le même texte.
   */
  styleAnalyse: {
    titre: "Votre style d'écriture s'apprend en arrière-plan",
    texte:
      "LocaMail analyse une fois vos 300 derniers mails envoyés pour apprendre votre style (ton, formules, signature). Cela peut prendre du temps : vous pouvez continuer à utiliser l'application pendant que l'analyse tourne.",
  },
  /**
   * Barre de progression de l'analyse de style (REQ-033/036, LOT-V2-09),
   * partagée par tout écran qui affiche l'avancement n/300
   * (`StyleAnalysisProgress`, `src/screens/style/`) — seule source, pour ne
   * jamais dupliquer ce texte entre Réglages et un futur point de montage
   * sur le tableau de bord.
   */
  // LOT-V2-24 (constat utilisateur) : le texte nomme ce qui est analysé — les
  // mails ENVOYÉS, pour le style — afin de ne pas être confondu avec le tri
  // des mails reçus (« 50 mails analysés ») affiché juste au-dessus.
  styleProgression: {
    /** Nom accessible court de la barre (la phrase visible n'est pas répétée, revue LOT-V2-24b L-01). */
    barre: "Analyse de votre style d'écriture",
    label:
      "L'IA étudie les mails que vous avez envoyés pour apprendre votre ton et votre façon d'écrire",
    texte: (done: number, total: number) => `${done} / ${total} mails envoyés étudiés`,
    preparation: "Récupération de vos mails envoyés…",
    // LOT-V2-24c : échec visible (plus d'échec silencieux), avec relance.
    echec: "L'analyse de votre style d'écriture s'est arrêtée.",
    echecRelance: "La relance de l'analyse a échoué.",
    reessayer: "Réessayer",
  },
  categories: {
    urgent: "Urgent",
    a_repondre: "À répondre",
    facture: "Facture",
    newsletter: "Newsletter",
    info: "Info",
    autre: "Autre",
    a_verifier: "À vérifier",
    a_revoir: "À revoir",
  } satisfies Record<EmailCategory, string>,
  /**
   * Libellés des 3 boîtes du tableau de bord (REQ-048, LOT-V2-22) — seule
   * source ; dérivés nulle part ailleurs (`dashboardStrings.boites` et tout
   * composant qui affiche un nom de boîte importent cette constante).
   */
  boites: {
    a_traiter: "À traiter",
    a_garder: "À garder",
    lecture: "Lecture",
  } satisfies Record<DashboardBox, string>,
} as const;

export const dashboardBoxLabels = fr.boites;
