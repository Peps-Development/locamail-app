import { cn } from "@/lib/utils";

/**
 * Marque LocaMail : un timbre terre cuite dont l'enveloppe a la forme d'une
 * maison — « votre courrier, traité à la maison » (même dessin que le site,
 * `site/src/components/Logo.tsx`). SVG inline, couleurs par jetons ; décoratif
 * (`aria-hidden`), le mot-symbole écrit l'accompagne toujours.
 */
export function LogoMark({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 40 40"
      aria-hidden="true"
      focusable="false"
      className={cn("size-9", className)}
    >
      <rect x="1" y="1" width="38" height="38" rx="10" fill="var(--logo)" />
      <rect
        x="4"
        y="4"
        width="32"
        height="32"
        rx="7"
        fill="none"
        stroke="var(--logo-foreground)"
        strokeOpacity="0.45"
        strokeWidth="1.2"
        strokeDasharray="1.5 2.6"
      />
      <path d="M10 19 20 11l10 8v11H10z" fill="var(--logo-foreground)" />
      <path
        d="M10 19l10 7.2L30 19"
        fill="none"
        stroke="var(--logo)"
        strokeWidth="2.2"
        strokeLinejoin="round"
        strokeLinecap="round"
      />
    </svg>
  );
}
