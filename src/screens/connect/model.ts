/**
 * Logique pure de l'écran Connexion Gmail : traduction des retours
 * `connect_gmail` en état affichable. Depuis la V2 (REQ-007/009 retirés),
 * tout compte Gmail est accepté : plus de config tenant ni de refus de domaine.
 */
import { errorMessage, isAppError, type AccountInfo } from "@/ipc";
import { connectFr } from "./strings";

export const DISCONNECTED: AccountInfo = { email: null, status: "disconnected" };

/** Échec de `connect_gmail` traduit pour l'écran — jamais de détail technique brut. */
export type ConnectFailure =
  { type: "unavailable" } | { type: "reconnect" } | { type: "error"; message: string };

/**
 * Sûr par défaut (M2, revue LOT-V2-03) : TOUT échec `kind: "oauth"` est
 * neutralisé, pas seulement le cas `invalid_grant` reconnu comme
 * « reconnexion ». Un échec oauth non reconnu (access_denied, state
 * mismatch, erreur brute du fournisseur…) ne doit jamais faire remonter
 * `e.message` tel quel à l'écran — seul le cas générique sûr est affiché.
 */
export function toConnectFailure(e: unknown): ConnectFailure {
  if (isAppError(e)) {
    if (e.kind === "not_implemented") return { type: "unavailable" };
    if (e.kind === "oauth") {
      return /invalid_grant/i.test(e.message)
        ? { type: "reconnect" }
        : { type: "error", message: connectFr.compte.connexionEchec };
    }
  }
  return { type: "error", message: errorMessage(e) };
}
