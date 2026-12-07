/**
 * Logique pure de l'écran Journal : mapping des verbes fermés de
 * `journal.action` (LOT-23.3, `src-tauri/src/journal.rs`) et des types
 * d'exclusion (`exclusion.kind`) vers un libellé FR, et formatage
 * d'horodatage. Aucune dépendance IPC ici.
 */
import { journalStrings as t } from "@/screens/journal/strings";

/** Ensemble fermé des verbes internes consignés par `journal::record` (LOT-23.3). */
const ACTION_LABELS: Record<string, string> = {
  classer: t.historique.actionClasser,
  corriger: t.historique.actionCorriger,
  pause: t.historique.actionPause,
  reprise: t.historique.actionReprise,
  exclure: t.historique.actionExclure,
  inclure: t.historique.actionInclure,
};

/**
 * Libellé FR lisible d'une action de journal. Repli défensif sur l'action
 * brute si elle sort de l'ensemble fermé (ne doit pas se produire côté
 * backend, mais ne doit jamais faire planter l'écran).
 */
export function actionLabel(action: string): string {
  return ACTION_LABELS[action] ?? action;
}

/** Ensemble fermé des types d'exclusion (`exclusion.kind`, LOT-04/LOT-23.4). */
export const EXCLUSION_KINDS = ["sender", "label", "folder"] as const;
export type ExclusionKind = (typeof EXCLUSION_KINDS)[number];

const EXCLUSION_KIND_LABELS: Record<string, string> = {
  sender: t.exclusions.typeExpediteur,
  label: t.exclusions.typeLibelle,
  folder: t.exclusions.typeDossier,
};

/** Libellé FR d'un type d'exclusion. Repli défensif sur la valeur brute. */
export function exclusionKindLabel(kind: string): string {
  return EXCLUSION_KIND_LABELS[kind] ?? kind;
}

/** Horodatage RFC 3339 → affichage FR court. Repli sur la valeur brute si invalide. */
export function formatTimestamp(value: string): string {
  const d = new Date(value);
  if (Number.isNaN(d.getTime())) return value;
  return new Intl.DateTimeFormat("fr-FR", { dateStyle: "short", timeStyle: "short" }).format(d);
}
