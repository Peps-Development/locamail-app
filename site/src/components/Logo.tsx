import { cn } from "@/lib/utils";

/**
 * Marque LocaMail : un timbre rouge dont l'enveloppe a la forme d'une maison
 * — « votre courrier, traité à la maison ». SVG inline, couleurs par tokens.
 */
export function LogoMark({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 40 40" aria-hidden="true" className={cn("h-9 w-9", className)}>
      <rect x="1" y="1" width="38" height="38" rx="10" className="ill-accent" />
      <rect
        x="4"
        y="4"
        width="32"
        height="32"
        rx="7"
        fill="none"
        stroke="var(--primary-foreground)"
        strokeOpacity="0.45"
        strokeWidth="1.2"
        strokeDasharray="1.5 2.6"
      />
      <path d="M10 19 20 11l10 8v11H10z" fill="var(--primary-foreground)" />
      <path
        d="M10 19l10 7.2L30 19"
        fill="none"
        stroke="var(--primary)"
        strokeWidth="2.2"
        strokeLinejoin="round"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function Logo({ className }: { className?: string }) {
  return (
    <span className={cn("inline-flex items-center gap-2.5", className)}>
      <LogoMark />
      <span className="font-display text-[1.45rem] font-semibold tracking-tight">
        Loca<span className="display-italic font-medium">Mail</span>
      </span>
    </span>
  );
}
