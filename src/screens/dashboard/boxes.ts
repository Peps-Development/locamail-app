import type { ClassifiedEmail, EmailCategory } from "@/ipc";
import { categoryToBox, type DashboardBox } from "@/lib/categories";

/**
 * Rang de tri à l'intérieur d'une boîte. Seule « À traiter » a un ordre
 * prescrit (REQ-048 : Urgent en tête) ; les autres boîtes conservent l'ordre
 * reçu de `getClassifications` (déjà par date, décroissant côté Rust). Tri
 * stable (`Array.prototype.sort` est stable depuis ES2019) : les égalités de
 * rang ne réordonnent jamais les mails entre eux.
 */
function rank(category: EmailCategory, box: DashboardBox): number {
  if (box !== "a_traiter") return 0;
  return category === "urgent" ? 0 : 1;
}

/** Mails de `items` appartenant à `box` (REQ-048), triés — Urgent en tête pour « à traiter ». */
export function filterBox(items: readonly ClassifiedEmail[], box: DashboardBox): ClassifiedEmail[] {
  return items
    .filter((m) => categoryToBox(m.classification.category) === box)
    .slice()
    .sort((a, b) => rank(a.classification.category, box) - rank(b.classification.category, box));
}

/** Compteur par boîte (toujours les 3 clés, même à 0 — AC-V2-101). */
export function countByBox(items: readonly ClassifiedEmail[]): Record<DashboardBox, number> {
  const counts = { a_traiter: 0, a_garder: 0, lecture: 0 } as Record<DashboardBox, number>;
  for (const m of items) counts[categoryToBox(m.classification.category)] += 1;
  return counts;
}
