/**
 * Les trois casiers de tri — source unique, partagée par l'illustration du
 * hero et la démonstration interactive. Libellés identiques à ceux de l'app
 * (SPEC-V2 REQ-048) : « À traiter », « À garder », « Lecture ».
 */
export const TRAYS = [
  {
    id: "act",
    label: "À traiter",
    hint: "Ce qui attend une réponse ou une action de votre part",
    swatch: "bg-tray-act",
  },
  {
    id: "keep",
    label: "À garder",
    hint: "Factures, confirmations, informations utiles",
    swatch: "bg-tray-keep",
  },
  {
    id: "read",
    label: "Lecture",
    hint: "Lettres d'information, à lire quand vous avez le temps",
    swatch: "bg-tray-read",
  },
] as const;

export type TrayId = (typeof TRAYS)[number]["id"];
