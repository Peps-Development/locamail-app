/**
 * Routage des écrans M0 : table écran → composant + sonde d'onboarding qui
 * choisit l'écran initial (cf. `resolveScreen`, `src/lib/navigation.ts`).
 */
import { useEffect, useState, type ComponentType } from "react";
import { getAccount, getInstallState } from "@/ipc";
import { resolveScreen, type ScreenId } from "@/lib/navigation";
import { hasEverRetrieved } from "@/lib/retrievalFacts";
import ConnectGmail from "@/screens/ConnectGmail";
import Dashboard from "@/screens/Dashboard";
import Onboarding from "@/screens/Onboarding";
import Settings from "@/screens/Settings";

// Hotfix LOT-V2-03e (constat utilisateur) : « Règles » et « Journal » ne sont
// plus des écrans routés — voir `src/lib/navigation.ts`. `Rules.tsx` reste
// présent mais non routé (toujours utilisé par
// `src/screens/categories-consistency.test.tsx`) ; `Journal.tsx` est
// désormais rendu depuis `Settings.tsx`.
export const ROUTES: Record<ScreenId, ComponentType> = {
  onboarding: Onboarding,
  connect: ConnectGmail,
  dashboard: Dashboard,
  settings: Settings,
};

/** Rejet (dont `not_implemented`) → fait inconnu (`null`). */
const orNull = <T,>(p: Promise<T>) => p.catch(() => null);

/** Interroge l'orchestrateur une fois ; `null` tant que la réponse n'est pas là. */
export function useInitialScreen(): ScreenId | null {
  const [screen, setScreen] = useState<ScreenId | null>(null);
  useEffect(() => {
    let actif = true;
    void Promise.all([orNull(getInstallState()), orNull(getAccount()), hasEverRetrieved()]).then(
      ([install, account, retrieved]) => {
        // Re-revue (H-02) : le fait « déjà récupéré » est combiné à partir
        // de deux indices indirects — voir `hasEverRetrieved`
        // (`@/lib/retrievalFacts`, même angle mort documenté là-bas).
        if (actif) setScreen(resolveScreen({ install, account, retrieved }));
      },
    );
    return () => {
      actif = false;
    };
  }, []);
  return screen;
}
