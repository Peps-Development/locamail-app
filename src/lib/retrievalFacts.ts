/**
 * Fait « une récupération a-t-elle déjà eu lieu ? » (hotfix LOT-V2-03d),
 * factorisé pour être lu à deux endroits : `useInitialScreen` (`routes.tsx`,
 * une fois au démarrage complet de l'app, pour choisir l'écran initial) et
 * l'onglet « Connexion Gmail » (`ConnectGmail.tsx`, au montage, pour savoir
 * si le clic 3/3 doit encore être proposé en revisitant cet onglet).
 *
 * Re-revue (H-02, LOT-V2-03b) : pas de drapeau backend dédié « jamais
 * récupéré » (contrat IPC figé, `src/ipc.ts`). Deux indices indirects
 * existent, combinés par OU pour réduire — sans l'éliminer — l'angle mort
 * d'une boîte vide :
 *  - `classifications.length > 0` : devient faussement « jamais récupéré »
 *    si TOUS les mails récupérés sont exclus (`controls::is_excluded`) ou si
 *    la boîte était vide ce jour-là.
 *  - `writeGate.simulation_count > 0` : `record_simulation_run` est appelé à
 *    la fin de CHAQUE récupération réussie, y compris quand elle classe 0
 *    mail (`src-tauri/src/simulation.rs`) — mais ne distingue pas « jamais
 *    lancée » de « lancée une fois, 0 mail classé » : les deux valent 0.
 * Les deux indices ont donc le même angle mort précis (une toute première
 * récupération qui classe 0 mail) — limitation acceptée et documentée
 * (revue LOT-V2-03b, H-02) plutôt qu'un filet silencieux : une toute
 * première boîte vide redemande une fois de plus le clic « récupérer » (pas
 * de perte de données).
 */
import { getClassifications, getWriteGate } from "@/ipc";

/** Rejet (dont `not_implemented`) → fait inconnu (`null`). */
const orNull = <T>(p: Promise<T>) => p.catch(() => null);

export async function hasEverRetrieved(): Promise<boolean> {
  const [classifications, writeGate] = await Promise.all([
    orNull(getClassifications()),
    orNull(getWriteGate()),
  ]);
  return (
    (classifications !== null && classifications.length > 0) ||
    (writeGate !== null && writeGate.simulation_count > 0)
  );
}
