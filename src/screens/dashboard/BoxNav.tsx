import { useState } from "react";
import type { ClassifiedEmail } from "@/ipc";
import {
  BOX_MODEL_CATEGORIES,
  categoryToBox,
  DASHBOARD_BOXES,
  type DashboardBox,
} from "@/lib/categories";
import { fr } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { dashboardStrings as t } from "./strings";

/** Pastille de couleur de chaque boîte (jetons `--tray-*`) ; le libellé écrit porte le sens. */
const SWATCH: Record<DashboardBox, string> = {
  a_traiter: "bg-tray-act",
  a_garder: "bg-tray-keep",
  lecture: "bg-tray-read",
};

/**
 * Onglets en pastille des 3 boîtes (REQ-048, LOT-V2-22 ; forme du prototype
 * validé, LOT-26) : pastille de couleur + libellé + compteur, l'onglet actif en
 * encre pleine (`--foreground`, prune en Peps), cible de glisser-déposer terracotta doux
 * (AC-V2-105). Les libellés et compteurs sont visuels (`aria-hidden`) ; le nom
 * accessible du bouton est posé une seule fois via `aria-label={t.compteur(...)}`
 * pour éviter un nom accessible dupliqué/confus (WCAG 2.5.3 Label in Name) entre
 * le texte visible et le compteur.
 */
export function BoxNav({
  items,
  counts,
  selected,
  onSelect,
  onDropMail,
}: {
  items: readonly ClassifiedEmail[];
  counts: Record<DashboardBox, number>;
  selected: DashboardBox;
  onSelect: (box: DashboardBox) => void;
  onDropMail: (
    gmailId: string,
    category: (typeof BOX_MODEL_CATEGORIES)[DashboardBox][number],
  ) => void;
}) {
  const [dragOver, setDragOver] = useState<DashboardBox | null>(null);

  return (
    <nav
      data-testid="dashboard-boxes"
      aria-label={t.boitesNav}
      className="flex flex-wrap items-center gap-2"
    >
      {DASHBOARD_BOXES.map((box) => {
        const label = fr.boites[box];
        const count = counts[box];
        const isDrop = dragOver === box;
        const isActive = selected === box;
        return (
          <button
            key={box}
            type="button"
            aria-current={isActive ? "true" : undefined}
            aria-label={t.compteur(label, count)}
            onClick={() => onSelect(box)}
            onDragOver={(e) => {
              e.preventDefault();
              setDragOver(box);
            }}
            onDragLeave={() => setDragOver((current) => (current === box ? null : current))}
            onDrop={(e) => {
              e.preventDefault();
              setDragOver(null);
              const gmailId = e.dataTransfer.getData("text/plain");
              if (!gmailId) return;
              const mail = items.find((m) => m.gmail_id === gmailId);
              if (!mail) return;
              // Pas d'action quand on dépose un mail sur sa boîte déjà
              // actuelle — simple no-op, pas une erreur à annoncer.
              if (categoryToBox(mail.classification.category) === box) return;
              onDropMail(gmailId, BOX_MODEL_CATEGORIES[box][0]);
            }}
            className={cn(
              "inline-flex min-h-11 items-center gap-2 rounded-[var(--radius-button)] border-[length:var(--control-border-width)] px-4 text-base font-semibold transition-colors duration-150",
              isDrop
                ? "border-primary bg-primary-soft text-foreground"
                : isActive
                  ? "border-foreground bg-foreground text-background"
                  : "border-line bg-background text-foreground hover:border-foreground",
            )}
          >
            <span
              aria-hidden="true"
              className={cn(
                "size-3 rounded-full border border-foreground/30",
                // Peps : la pastille prune de « À traiter » devient calcaire sur l'onglet prune.
                box === "a_traiter" && isActive && !isDrop ? "bg-tray-act-active" : SWATCH[box],
              )}
            />
            <span aria-hidden="true">{label}</span>
            <span
              aria-hidden="true"
              className={cn(
                "text-sm font-semibold tabular-nums",
                isActive && !isDrop ? "text-background/75" : "text-muted-foreground",
              )}
            >
              {count}
            </span>
          </button>
        );
      })}
    </nav>
  );
}
