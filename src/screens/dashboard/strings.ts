/**
 * Chaînes FR du tableau de bord (LOT-18 pour le socle M0, LOT-23.9 pour le
 * volet M1 « correction en un clic », LOT-V2-22 pour la refonte « recette 3
 * clics » — 3 boîtes, split view, « Pas sûr » sans pourcentage).
 *
 * Vocabulaire grand public (hotfix LOT-V2-03b, constat utilisateur) : plus
 * aucun terme « simulation » ni « verrou d'écriture » affiché à l'écran — le
 * tableau de bord n'étant atteint qu'après au moins une récupération
 * (`resolveScreen`, `src/lib/navigation.ts`), son bouton ne peut jamais être
 * le premier clic de l'utilisateur ; il porte donc le vocabulaire « après
 * coup » (REQ-033/013 : « Récupérer mes mails » est le libellé du premier
 * clic, dans `Onboarding.tsx` via `installFr.recupererMails`).
 *
 * Hotfix LOT-V2-03e (constat utilisateur) : « Actualiser » déclenche
 * désormais une passe incrémentale (REQ-012, `run_sync`) et non plus un
 * nouveau reclassement complet — l'aide et le résultat affiché changent en
 * conséquence (`actualisationAucunNouveauMail`/`actualisationNouveaux`).
 *
 * LOT-V2-22 (amendement 2026-10-21, REQ-016/019/048/049) : la liste n'est
 * plus groupée par les 8 catégories reçues de Rust (`groupe`, retiré) mais
 * par 3 boîtes (`boites`) ; plus aucun pourcentage de confiance
 * (`confiance`/`confianceFaible`, retirés) — remplacé par le repère « Pas
 * sûr » + N-best (`pasSur*`) ; la ligne ne porte plus de sélecteur de
 * correction permanent (`correctionLabel`, `liste`, `vide`, retirés — un
 * `<select>` par ligne existe encore ailleurs via `CategorySelect`, toujours
 * utilisé par `Rules.tsx`, dont les chaînes partagées `correctionCategorie`/
 * `correctionOption` restent donc ici inchangées) ; la correction se fait
 * désormais via « Déplacer vers… » (`deplacerVers*`, toast `toastDeplace`).
 */
import { dashboardBoxLabels } from "@/lib/i18n";

export const dashboardStrings = {
  actualiser: "Actualiser",
  actualisationEnCours: "Actualisation en cours…",
  actualiserAide:
    "Récupère et classe les nouveaux mails reçus depuis la dernière actualisation. Rien n'est jamais modifié dans Gmail.",
  resultat: (count: number) =>
    `${count} mail${count > 1 ? "s" : ""} analysé${count > 1 ? "s" : ""}`,
  ecrituresGmail: "Modifications faites dans Gmail",

  // --- Hotfix LOT-V2-03e : résultat d'une actualisation (passe incrémentale) -
  actualisationAucunNouveauMail: "Aucun nouveau mail.",
  actualisationNouveaux: (count: number) =>
    `${count} nouveau${count > 1 ? "x" : ""} mail${count > 1 ? "s" : ""} classé${count > 1 ? "s" : ""}`,
  reconnexionNecessaire: "Reconnexion à Gmail nécessaire. Ouvrez l'onglet « Connexion Gmail ».",
  boiteNonConnectee: "Aucune boîte Gmail connectée. Ouvrez l'onglet « Connexion Gmail ».",
  actions: "Actions suggérées (non exécutées)",
  lienNeutralise: "Lien non cliquable",
  // --- M1 (LOT-23.9) : progression du reclassement (F19) --------------------
  // Hotfix LOT-V2-03c (constat utilisateur) : format « x / y mails · z % »
  // (barre complète ET indicateur compact de la barre latérale, tous deux
  // lus depuis le contexte partagé `@/lib/retrieval`) ; `preparation` couvre
  // l'état indéterminé (run démarré, aucun événement de progression reçu
  // encore — `total` vaut alors 0).
  progressionLabel: "Classement des mails en cours",
  progressionTexte: (processed: number, total: number) => {
    const pct = total > 0 ? Math.round((processed / total) * 100) : 0;
    return `${processed} / ${total} mails · ${pct} %`;
  },
  preparation: "Préparation…",

  // Le verrou d'écriture (REQ-018) a été retiré de cet écran (hotfix
  // LOT-V2-03b) : DIFFÉRÉ/WAIVED pour V2 (ACCEPTANCE-V2.md, AC-V2-086 — « non
  // applicable en V2, aucune écriture Gmail hormis drafts.create »). Les
  // commandes IPC `get_write_gate`/`confirm_simulation`/`unlock_writing`
  // restent dans le contrat figé (`src/ipc.ts`) pour une éventuelle reprise
  // M2, mais ne sont plus appelées depuis aucun écran.

  // --- M1 (LOT-23.9) : correction en un clic — chaînes partagées avec
  // `CategorySelect` (toujours utilisé par `Rules.tsx`, REQ-024) ----------
  correctionCategorie: (subject: string) => `Changer la catégorie du mail « ${subject} »`,
  // Préfixe « → » : un bouton de menu (`MoveMenu`/menu contextuel, LOT-V2-22)
  // ou une option de `<select>` (`CategorySelect`) affichant le seul nom de
  // catégorie (ex. « Urgent ») entrerait en collision de texte avec le titre
  // de boîte/groupe du même nom (render-truth : deux éléments distincts
  // porteraient alors exactement le même texte visible). Le préfixe lève
  // l'ambiguïté sans jamais redéclarer les libellés (toujours dérivés de
  // fr.categories) — réutilisé par `MoveMenu` (LOT-V2-22), pas une seconde
  // fonction.
  correctionOption: (label: string) => `→ ${label}`,

  // --- LOT-V2-22 (amendement « recette 3 clics » 2026-10-21) : 3 boîtes +
  // split view (REQ-048/049), « Pas sûr » + N-best sans pourcentage
  // (REQ-016), « Déplacer vers… » + toast (REQ-019) ---------------------------

  /** Libellés des 3 boîtes — seule source, voir `@/lib/categories` (`DashboardBox`). */
  boites: dashboardBoxLabels,
  boitesNav: "Boîtes de tri",
  /** Accessible name d'une boîte (bouton) ou d'une région liste : "À traiter, 5 mails". */
  compteur: (label: string, count: number) => `${label}, ${count} mail${count > 1 ? "s" : ""}`,
  videBoite: (label: string) =>
    `Aucun mail dans « ${label} ». Cliquez sur « Actualiser » pour vérifier les nouveaux mails.`,

  pasSur: "Pas sûr",
  pasSurTitre: "Catégorie incertaine",
  /**
   * Correctif revue LOT-V2-22 (constat H-01) : ne plus affirmer « LocaMail
   * hésite entre X et Y » — ce n'étaient pas de vraies candidates du modèle
   * (voir `UNCERTAIN_SHORTCUTS`, `@/lib/categories`), seulement 2 raccourcis
   * UI. Formulation honnête, sans prétendre à un diagnostic du modèle, et
   * qui mentionne le repli vers « Déplacer vers… » pour les autres
   * catégories (AC-V2-093).
   */
  pasSurQuestion:
    "LocaMail n'est pas sûr du classement de ce mail. Choisissez une catégorie, ou utilisez « Déplacer vers… » pour les autres.",

  panneauTitre: "Panneau de lecture",
  // LOT-26 (AC-064) : état vide du panneau, flèche + phrase du prototype validé ;
  // `panneauVideAccent` est le début de la phrase, mis en valeur à l'écran.
  panneauVide: "Choisissez un mail pour voir le résumé que LocaMail en fait.",
  panneauVideAccent: "Choisissez un mail",
  panneauMasquer: "Masquer le panneau de lecture",
  panneauAfficher: "Afficher le panneau de lecture",
  // LOT-30 (D-021, REQ-054) : lire le mail sur toute la largeur de la carte.
  listeMasquer: "Masquer la liste",
  listeAfficher: "Afficher la liste",
  redimensionner: "Redimensionner le panneau de lecture",
  // LOT-26 (AC-062) : encart « EN BREF » (affiché en capitales par la mise en forme).
  resumeIA: "En bref",
  lireMailComplet: "Lire le mail complet",
  // --- LOT-V2-23 : lecture du mail complet à la demande (REQ-050) -----------
  masquerMailComplet: "Masquer le mail complet",
  /** Accessible name de la zone affichant le corps complet (REQ-030, « zone annoncée »). */
  mailCompletTitre: "Mail complet (texte brut)",
  // LOT-26 (AC-062/063) : un seul bouton pour lancer le brouillon, libellé du prototype validé.
  genererBrouillon: "Préparer une réponse",
  // --- LOT-V2-09 : brouillon en deux temps (REQ-037 amendé) — libellés
  // exacts imposés par le brief (une seule action de génération, AC-V2-060).
  /**
   * Affiché quand `gmailId` ne peut pas (encore) être résolu vers
   * `email_meta_id` — voir le HANDOFF LOT-V2-09, Risk #1. Jamais un
   * identifiant fabriqué côté UI : le bouton reste désactivé tant que ce
   * cas se présente, avec cette explication plutôt qu'un échec silencieux.
   */
  brouillonIndisponible: "Indisponible pour ce mail pour l'instant.",
  brouillonGenerationEnCours: "Génération du brouillon en cours… cela peut prendre une minute.",
  brouillonTitreApercu: "Brouillon, dans votre style",
  brouillonSousTitre: "Proposé par l'IA : relisez-le avant de l'utiliser.",
  brouillonRegenerer: "Régénérer",
  brouillonIgnorer: "Ignorer",
  brouillonFermer: "Fermer",
  brouillonGenererGmail: "Générer le brouillon Gmail",
  brouillonCreationEnCours: "Création en cours…",
  // LOT-26 (AC-063) : la mention bouclier, jamais d'envoi automatique (REQ-035).
  brouillonAvertissement:
    "Vous pouvez le modifier, puis le placer dans vos brouillons Gmail. Il ne part jamais tout seul : c'est vous qui l'envoyez.",
  brouillonCreeTitre: "Brouillon créé",
  brouillonCree: "Brouillon enregistré dans Gmail — non envoyé.",
  brouillonStyleRequisTitre: "Analyse de style requise",

  deplacerVers: "Déplacer vers…",
  /** Message du toast : « Déplacé vers X » (le bouton « Annuler » est un élément séparé). */
  toastDeplace: (label: string) => `Déplacé vers ${label}`,
  annuler: "Annuler",
  toujoursExpediteur: "Toujours pour cet expéditeur",
  fermerToast: "Fermer",
} as const;
