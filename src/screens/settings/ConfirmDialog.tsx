import { useEffect, useId, useRef, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { cardShape } from "@/components/ui/card";
import { cn } from "@/lib/utils";

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  description: ReactNode;
  confirmLabel: string;
  /** Libellé affiché pendant l'appel IPC (sinon `confirmLabel`). */
  confirmBusyLabel?: string;
  cancelLabel: string;
  /** `true` par défaut : bouton de confirmation en variante destructrice. */
  destructive?: boolean;
  busy?: boolean;
  /** Désactive la confirmation (ex. saisie de confirmation non valide). */
  confirmDisabled?: boolean;
  /** Identifiant de test (FEATURES.md) posé sur la boîte de dialogue. */
  testId?: string;
  onConfirm: () => void;
  onCancel: () => void;
  /** Contenu additionnel (ex. champ de saisie de confirmation). */
  children?: ReactNode;
}

/**
 * Boîte de confirmation modale pour une action destructrice (purge,
 * désinstallation) — jamais `window.confirm`. Un clic sur le bouton qui
 * ouvre cette boîte ne déclenche rien : seul le bouton de confirmation à
 * l'intérieur appelle `onConfirm`.
 */
export function ConfirmDialog({
  open,
  title,
  description,
  confirmLabel,
  confirmBusyLabel,
  cancelLabel,
  destructive = true,
  busy = false,
  confirmDisabled = false,
  testId,
  onConfirm,
  onCancel,
  children,
}: ConfirmDialogProps) {
  const titleId = useId();
  const descriptionId = useId();
  const panelRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    panelRef.current?.focus();
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) onCancel();
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [open, busy, onCancel]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-overlay p-6 animate-fade-in"
      onClick={() => !busy && onCancel()}
    >
      <div
        ref={panelRef}
        role="alertdialog"
        data-testid={testId}
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={descriptionId}
        tabIndex={-1}
        onClick={(e) => e.stopPropagation()}
        className={cn(cardShape, "w-full max-w-[480px] p-6 text-base shadow-lift")}
      >
        <h2 id={titleId} className="text-[1.375rem] leading-tight">
          {title}
        </h2>
        <p id={descriptionId} className="mt-4 text-foreground">
          {description}
        </p>
        {children && <div className="mt-4">{children}</div>}
        <div className="mt-4 flex flex-wrap justify-end gap-3">
          <Button variant="outline" onClick={onCancel} disabled={busy}>
            {cancelLabel}
          </Button>
          <Button
            variant={destructive ? "destructive" : "default"}
            onClick={onConfirm}
            disabled={busy || confirmDisabled}
          >
            {busy ? (confirmBusyLabel ?? confirmLabel) : confirmLabel}
          </Button>
        </div>
      </div>
    </div>
  );
}
