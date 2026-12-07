import { Download as DownloadIcon, Loader2 } from "lucide-react";

import { Button } from "@/components/ui/button";
import { useGatedDownload } from "@/download/useGatedDownload";

interface GatedDownloadButtonProps {
  productName: string;
  /** Utilisé seulement si la réponse serveur n'indique pas de nom de fichier. */
  artifactFilenameFallback: string;
}

/**
 * Bouton de téléchargement gardé par Cloudflare Turnstile (invisible,
 * cookieless — REQ-039, LOT-V2-13). Le conteneur du widget n'est PAS masqué
 * (`sr-only` le réduisait à 1×1 px clippé à zéro — finding H-01 de la revue) :
 * vide, il ne prend aucune place (`empty:hidden`) ; Cloudflare n'y affiche
 * son défi que s'il exige une interaction (`appearance: "interaction-only"`),
 * et ce défi est alors visible, cliquable et annoncé (voir
 * `obtainTurnstileToken.ts` et `site/README.md`).
 */
export function GatedDownloadButton({ productName, artifactFilenameFallback }: GatedDownloadButtonProps) {
  const { containerRef, status, errorMessage, interactionRequired, triggerDownload } =
    useGatedDownload(artifactFilenameFallback);
  const verifying = status === "verifying";

  return (
    <div className="space-y-3">
      <Button size="lg" onClick={() => void triggerDownload()} disabled={verifying}>
        {verifying ? (
          <Loader2 aria-hidden="true" className="h-4 w-4 animate-spin" />
        ) : (
          <DownloadIcon aria-hidden="true" className="h-4 w-4" />
        )}
        {verifying ? "Vérification en cours…" : `Télécharger ${productName}`}
      </Button>
      {interactionRequired && (
        <p className="text-sm text-foreground">
          Une vérification manuelle est requise : suivez l'instruction affichée ci-dessous.
        </p>
      )}
      <div ref={containerRef} data-testid="turnstile-conteneur" className="empty:hidden" />
      {/* Annonce de l'état de chargement pour les lecteurs d'écran — région
          toujours présente (évite de perdre l'annonce suivante si elle est
          ajoutée/retirée du DOM), visuellement masquée. */}
      <p role="status" aria-live="polite" className="sr-only">
        {verifying &&
          (interactionRequired
            ? "Vérification manuelle requise : suivez l'instruction affichée sous le bouton."
            : "Vérification anti-robot invisible en cours, sans cookie de suivi.")}
      </p>
      {errorMessage && (
        <p role="alert" aria-live="assertive" className="text-sm text-destructive">
          {errorMessage}
        </p>
      )}
    </div>
  );
}
