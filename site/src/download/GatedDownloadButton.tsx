import { Download as DownloadIcon, Loader2 } from "lucide-react";

import { Button } from "@/components/ui/button";
import { useGatedDownload } from "@/download/useGatedDownload";

interface GatedDownloadButtonProps {
  productName: string;
}

/**
 * Bouton de téléchargement protégé par une épreuve de calcul hébergée par le
 * site (REQ-039, LOT-34, D-032) : sans case à cocher, sans image, sans cookie,
 * sans tiers. Le conteneur du widget n'affiche rien (le widget est invisible) ;
 * il sert seulement de point d'attache et est vide hors du calcul.
 */
export function GatedDownloadButton({ productName }: GatedDownloadButtonProps) {
  const { containerRef, status, errorMessage, triggerDownload } = useGatedDownload();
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
      <div ref={containerRef} data-testid="altcha-conteneur" className="empty:hidden" />
      {/* Région toujours présente (l'annonce suivante n'est pas perdue si elle
          est ajoutée ou retirée du DOM), visuellement masquée. */}
      <p role="status" aria-live="polite" className="sr-only">
        {verifying && "Vérification en cours : un court calcul, sans cookie de suivi."}
      </p>
      {errorMessage && (
        <p role="alert" aria-live="assertive" className="text-sm text-destructive">
          {errorMessage}
        </p>
      )}
    </div>
  );
}
