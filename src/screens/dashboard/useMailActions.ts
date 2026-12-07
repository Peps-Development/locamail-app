import { useCallback, useRef, useState } from "react";
import {
  correctClassification,
  correctSenderClassification,
  errorMessage,
  undoCorrection,
} from "@/ipc";
import type { EmailCategory } from "@/ipc";
import type { ModelCategory } from "@/lib/categories";
import { fr } from "@/lib/i18n";
import { dashboardStrings as t } from "./strings";

interface MoveToast {
  gmailId: string;
  category: ModelCategory;
}

export interface MailActions {
  /** Corrections optimistes à superposer à la liste reçue de `getClassifications` (REQ-019). */
  corrections: Readonly<Record<string, EmailCategory>>;
  /** `null` si aucun toast à afficher ; sinon le texte « Déplacé vers X ». */
  toastMessage: string | null;
  error: string | null;
  move: (gmailId: string, category: ModelCategory) => void;
  undo: () => void;
  always: () => void;
  dismissToast: () => void;
}

/**
 * État + handlers partagés de « Déplacer vers… » (détail, menu contextuel,
 * glisser-déposer, N-best) — REQ-019, étape 4. Un seul code path pour les
 * trois commandes IPC gelées au LOT-V2-20 (`correctClassification`/
 * `correctSenderClassification`/`undoCorrection`), appelé par `MoveMenu`, le
 * menu contextuel de `MailList`, `BoxNav` (glisser-déposer) et
 * `NotSureBadge` (N-best) — jamais une copie du code par appelant.
 *
 * `resync` est appelé si `undoCorrection` échoue après un déplacement
 * optimiste (note explicite du brief LOT-V2-22, étape 4 : « re-synchroniser
 * l'état depuis `getClassifications` ») — on ne tente pas de deviner l'état
 * correct côté UI, on redemande la vérité à `getClassifications`.
 *
 * Correctif revue LOT-V2-22 (constat M-01) : `moveTokens` séquence les appels
 * `move()` par `gmailId` (un même mail peut être déplacé deux fois avant que
 * le premier appel ne règle — « Pas sûr » puis clic droit, ou l'inverse). Si
 * le PREMIER appel échoue APRÈS que le second a déjà réussi, son `.catch` ne
 * doit pas annuler l'état (déjà commité côté backend) du second — seul le
 * `.catch` du plus récent appel pour ce `gmailId` est autorisé à faire le
 * rollback optimiste.
 */
export function useMailActions(resync: () => void): MailActions {
  const [corrections, setCorrections] = useState<Record<string, EmailCategory>>({});
  const [toast, setToast] = useState<MoveToast | null>(null);
  const [error, setError] = useState<string | null>(null);
  const moveTokens = useRef<Map<string, number>>(new Map());

  const move = useCallback((gmailId: string, category: ModelCategory) => {
    const token = (moveTokens.current.get(gmailId) ?? 0) + 1;
    moveTokens.current.set(gmailId, token);

    setError(null);
    setCorrections((prev) => ({ ...prev, [gmailId]: category }));
    setToast({ gmailId, category });
    void correctClassification(gmailId, category).catch((e: unknown) => {
      // Un appel plus récent pour ce même mail a déjà pris le relais : son
      // propre succès/échec prévaudra, ce `.catch` obsolète ne touche à rien.
      if (moveTokens.current.get(gmailId) !== token) return;
      setCorrections((prev) => {
        const next = { ...prev };
        delete next[gmailId];
        return next;
      });
      setToast(null);
      setError(errorMessage(e));
    });
  }, []);

  const undo = useCallback(() => {
    if (!toast) return;
    const { gmailId } = toast;
    setToast(null);
    setCorrections((prev) => {
      const next = { ...prev };
      delete next[gmailId];
      return next;
    });
    void undoCorrection(gmailId).catch(() => resync());
  }, [toast, resync]);

  const always = useCallback(() => {
    if (!toast) return;
    const { gmailId, category } = toast;
    setToast(null);
    void correctSenderClassification(gmailId, category).catch(() => resync());
  }, [toast, resync]);

  const dismissToast = useCallback(() => setToast(null), []);

  const toastMessage = toast ? t.toastDeplace(fr.categories[toast.category]) : null;

  return { corrections, toastMessage, error, move, undo, always, dismissToast };
}
