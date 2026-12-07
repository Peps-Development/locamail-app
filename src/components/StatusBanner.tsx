import type { ReactNode } from "react";
import { AlertCircle, CheckCircle2, Info } from "lucide-react";
import { cn } from "@/lib/utils";

type Tone = "info" | "success" | "error";

interface StatusBannerProps {
  tone: Tone;
  title: string;
  /** Texte brut uniquement (REQ-030) — jamais de HTML injecté. */
  children?: ReactNode;
  action?: ReactNode;
}

const ICONS = { info: Info, success: CheckCircle2, error: AlertCircle } as const;

/**
 * Bandeau d'état (design-system.md § Retours d'état) : information = sable,
 * succès = vert doux, erreur = carte à contour `--destructive`. L'erreur est
 * annoncée (role `alert`), le reste en `status`.
 */
export function StatusBanner({ tone, title, children, action }: StatusBannerProps) {
  const Icon = ICONS[tone];
  return (
    <div
      role={tone === "error" ? "alert" : "status"}
      className={cn(
        "flex items-start gap-3 rounded-2xl border p-4 text-base",
        tone === "error" && "border-destructive bg-card",
        tone === "success" && "border-transparent bg-success-muted",
        tone === "info" && "border-transparent bg-secondary",
      )}
    >
      <Icon
        aria-hidden
        className={cn(
          "mt-0.5 size-5 shrink-0",
          tone === "error" && "text-destructive",
          tone === "success" && "text-success",
          tone === "info" && "text-muted-foreground",
        )}
      />
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <p className={cn("font-semibold", tone === "error" && "text-destructive")}>{title}</p>
        {children && <div className="text-foreground">{children}</div>}
      </div>
      {action}
    </div>
  );
}
