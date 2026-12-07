import { useCallback, useEffect, useRef, useState } from "react";
import { createGmailDraft, errorMessage, isAppError, previewDraft } from "@/ipc";
import type { DraftRecordInfo } from "@/ipc";
import { toPlainText } from "@/lib/safe-render";

/**
 * Message exact renvoyé par `draft.rs::style_profile_required_err`
 * (backend, LOT-V2-07) quand aucun `style_profile` n'existe encore —
 * `AppErrorPayload` ne porte pas de variante `kind` dédiée pour ce cas
 * précis (toujours `kind: "store"`, au même titre que « Mail introuvable »
 * ou l'échec de persistance) : le texte du message est le seul signal
 * disponible pour distinguer « lancez l'analyse de style d'abord » (REQ-037
 * crit. 6, AC-V2-061) d'une erreur générique. Couplage fragile entre les
 * deux langages, documenté ici et dans le HANDOFF LOT-V2-09 — si ce message
 * change côté `draft.rs`, cette détection cesse silencieusement de
 * fonctionner (repli sur l'état "error" générique, pas un crash).
 */
const STYLE_REQUIRED_MESSAGE = "Lancez d'abord l'analyse de style avant de générer un brouillon.";

function isStyleRequiredError(e: unknown): boolean {
  return isAppError(e) && e.kind === "store" && e.message === STYLE_REQUIRED_MESSAGE;
}

export type DraftPreviewState =
  | { status: "idle" }
  | { status: "generating" }
  | { status: "style_required"; message: string }
  | { status: "error"; message: string }
  | {
      status: "preview";
      /** Texte éditable, déjà passé par `toPlainText` (REQ-030). */
      text: string;
      creating: boolean;
      /** Erreur de la dernière tentative de création, sans perdre le texte édité. */
      createError: string | null;
    }
  | { status: "created"; info: DraftRecordInfo };

export interface UseDraftPreview {
  state: DraftPreviewState;
  /** Temps 1 — aperçu. Sans effet si `emailMetaId` n'est pas (encore) résolu. */
  generate: () => void;
  /** Temps 1 — nouvel aperçu (l'édition en cours est remplacée). Jamais `createGmailDraft`. */
  regenerate: () => void;
  /** Ferme l'aperçu/l'état courant sans jamais écrire quoi que ce soit (« Ignorer », « Fermer »). */
  ignore: () => void;
  /** Modifie le texte édité (sans effet hors de l'état "preview"). */
  editText: (text: string) => void;
  /** Temps 2 — seule écriture Gmail de ce module (`createGmailDraft`). */
  createDraft: () => void;
}

/**
 * Brouillon en deux temps (REQ-037 amendé, LOT-V2-09 — volet UI de LOT-V2-07).
 *
 * `emailMetaId` vient de `ClassifiedEmail.email_meta_id`. S'il est
 * `undefined`, `generate`/`createDraft` sont des no-op délibérés — jamais un
 * identifiant fabriqué, qui pointerait vers le mauvais mail.
 *
 * Changement de mail (revue LOT-V2-09, C-01) : l'état appartient à un mail
 * précis. Quand `emailMetaId` change, l'état repart à « idle » et toute
 * réponse en vol pour l'ancien mail est écartée (`latestIdRef`) — un aperçu
 * du mail A ne peut jamais s'afficher, ni être créé, sous le mail B.
 * `ReadingPane` remonte aussi `DraftPanel` par `key` (double garde).
 *
 * Deux temps = aucune écriture avant le dernier clic (AC-V2-098/099, critères
 * durs) : `generate`/`regenerate` n'appellent jamais `createGmailDraft` ;
 * seul `createDraft` le fait, avec le texte **tel qu'édité** par
 * l'utilisateur (jamais régénéré côté serveur à cette étape).
 *
 * Jeton de séquence (`token`, même convention que `useMailActions.move`/
 * `useFullMailBody.load`) : une réponse tardive (double clic sur
 * « Régénérer », ou `ignore()`/changement de mail pendant un appel en vol)
 * ne doit jamais écraser un état plus frais.
 */
export function useDraftPreview(emailMetaId: number | undefined): UseDraftPreview {
  const [state, setState] = useState<DraftPreviewState>({ status: "idle" });
  const token = useRef(0);
  const stateRef = useRef(state);
  const latestIdRef = useRef(emailMetaId);

  // État « ajusté pendant le rendu » (motif React officiel, cf.
  // `FullMailReader`) : nouveau mail → plus rien de l'ancien n'est affiché.
  const [ownerId, setOwnerId] = useState(emailMetaId);
  if (ownerId !== emailMetaId) {
    setOwnerId(emailMetaId);
    setState({ status: "idle" });
  }

  useEffect(() => {
    latestIdRef.current = emailMetaId;
  }, [emailMetaId]);

  // Hors du corps de rendu (règle `react-hooks/refs`, cf. `useSyncLoop.skipRef`
  // / `useFullMailBody.latestGmailIdRef`) : s'exécute après chaque commit,
  // sans dépendances ni `setState`, pour que `createDraft` lise toujours le
  // dernier `state` sans devoir le mettre en dépendance de son `useCallback`.
  useEffect(() => {
    stateRef.current = state;
  });

  const generate = useCallback(() => {
    if (emailMetaId === undefined) return;
    const my = ++token.current;
    setState({ status: "generating" });
    void previewDraft(emailMetaId)
      .then((preview) => {
        // obsolète : ignore()/regenerate() entre-temps, ou autre mail sélectionné
        if (token.current !== my || latestIdRef.current !== emailMetaId) return;
        setState({
          status: "preview",
          text: toPlainText(preview.text),
          creating: false,
          createError: null,
        });
      })
      .catch((e: unknown) => {
        if (token.current !== my || latestIdRef.current !== emailMetaId) return;
        setState(
          isStyleRequiredError(e)
            ? { status: "style_required", message: errorMessage(e) }
            : { status: "error", message: errorMessage(e) },
        );
      });
  }, [emailMetaId]);

  // Alias explicite : « Régénérer » est un nouvel appel à `generate` (REQ-037
  // amendé), jamais `createGmailDraft` — pas une seconde implémentation.
  const regenerate = useCallback(() => generate(), [generate]);

  const ignore = useCallback(() => {
    token.current += 1; // invalide toute réponse en vol
    setState({ status: "idle" });
  }, []);

  const editText = useCallback((text: string) => {
    const safe = toPlainText(text); // REQ-030 : jamais de caractères de contrôle/bidi, même collés
    setState((prev) => (prev.status === "preview" ? { ...prev, text: safe } : prev));
  }, []);

  const createDraft = useCallback(() => {
    if (emailMetaId === undefined || latestIdRef.current !== emailMetaId) return;
    const current = stateRef.current;
    if (current.status !== "preview" || current.creating) return;
    const text = current.text;
    const my = ++token.current;
    setState({ ...current, creating: true, createError: null });
    void createGmailDraft(emailMetaId, text)
      .then((info) => {
        if (token.current !== my) return;
        setState({ status: "created", info });
      })
      .catch((e: unknown) => {
        if (token.current !== my) return;
        setState((prev) =>
          prev.status === "preview"
            ? { ...prev, creating: false, createError: errorMessage(e) }
            : prev,
        );
      });
  }, [emailMetaId]);

  return { state, generate, regenerate, ignore, editText, createDraft };
}
