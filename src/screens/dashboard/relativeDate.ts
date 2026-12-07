/**
 * Date relative courte pour la ligne de liste et le détail (REQ-049, UX R3) :
 * heure si aujourd'hui, « hier », jour abrégé sous 7 jours, date courte
 * au-delà. Le calcul du jour (quel seuil franchir) utilise des composantes
 * UTC (`dayKey`) — jamais le fuseau local — pour rester déterministe en test
 * quel que soit le fuseau de la machine qui exécute `vitest` ; seul le texte
 * affiché à l'intérieur d'un seuil (heure, jour abrégé, date courte) passe
 * par `Intl.DateTimeFormat` en fuseau local, comme le reste de l'app.
 */
function dayKey(d: Date): number {
  return Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate());
}

const MS_PER_DAY = 24 * 60 * 60 * 1000;

export function formatRelativeDate(iso: string, now: Date = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;

  const diffDays = Math.round((dayKey(now) - dayKey(d)) / MS_PER_DAY);

  if (diffDays <= 0) {
    return new Intl.DateTimeFormat("fr-FR", { hour: "2-digit", minute: "2-digit" }).format(d);
  }
  if (diffDays === 1) return "hier";
  if (diffDays < 7) return new Intl.DateTimeFormat("fr-FR", { weekday: "short" }).format(d);
  return new Intl.DateTimeFormat("fr-FR", { dateStyle: "short" }).format(d);
}
