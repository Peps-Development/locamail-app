import { useCallback, useEffect, useState } from "react";
import { AppShell } from "@/components/AppShell";
import { fr } from "@/lib/i18n";
import type { ScreenId } from "@/lib/navigation";
import { RetrievalProvider } from "@/lib/retrieval";
import { initAppearance } from "@/lib/theme";
import { ROUTES, useInitialScreen } from "@/routes";
import ConnectGmail from "@/screens/ConnectGmail";
import { RetrievalIndicator } from "@/screens/dashboard/RetrievalIndicator";
import Onboarding from "@/screens/Onboarding";

/**
 * Shell UI (LOT-10) : écran initial choisi par la machine d'onboarding,
 * puis navigation libre entre les 6 écrans M0+M1 via la barre latérale.
 *
 * Hotfix LOT-V2-03d (revue LOT-V2-03c, H-02 non renoncé) : les onglets de la
 * barre latérale SONT les étapes du parcours guidé (REQ-033) — plus un seul
 * écran d'onboarding qui les enchaînait. L'onglet « Installation » bascule
 * automatiquement sur « Connexion Gmail » une fois l'installation terminée
 * (`onInstalled`) ; l'onglet « Connexion Gmail » bascule sur « Tableau de
 * bord » une fois la récupération démarrée (`onRetrieved`). Ces callbacks
 * sont optionnels côté écran (rendus isolés, tests) et n'agissent qu'ici.
 */
function App() {
  const initial = useInitialScreen();
  const [choisi, setChoisi] = useState<ScreenId | null>(null);

  // Coches de progression de la barre latérale (hotfix LOT-V2-03d) :
  // amorcées depuis l'écran initial déjà résolu par `resolveScreen`
  // (`src/lib/navigation.ts`) — si l'app n'ouvre pas sur « Installation »,
  // l'IA est forcément déjà installée ; si elle ouvre directement sur
  // « Tableau de bord », la boîte est forcément déjà connectée — puis
  // tenues à jour en direct par les écrans eux-mêmes (`onInstalled`,
  // `onConnected`) pour qu'une visite ultérieure dans la même séance les
  // affiche aussi.
  const [installedDone, setInstalledDone] = useState(false);
  const [connectedDone, setConnectedDone] = useState(false);
  const installed = installedDone || (initial !== null && initial !== "onboarding");
  const connected = connectedDone || initial === "dashboard";

  const onInstalled = useCallback(() => {
    setInstalledDone(true);
    setChoisi("connect");
  }, []);
  const onConnected = useCallback(() => setConnectedDone(true), []);
  const onRetrieved = useCallback(() => setChoisi("dashboard"), []);

  useEffect(() => {
    initAppearance();
  }, []);

  const current = choisi ?? initial;
  if (current === null) {
    return (
      <p role="status" className="p-6 text-base text-muted-foreground">
        {fr.app.chargement}
      </p>
    );
  }

  // `RetrievalProvider` est monté une seule fois ici (jamais démonté par un
  // changement d'onglet) : une récupération lancée depuis l'onglet
  // « Connexion Gmail » (clic 3/3) ou depuis le bouton « Actualiser » du
  // tableau de bord continue d'être suivie (progression, résultat) quel que
  // soit l'écran affiché ensuite (hotfix LOT-V2-03c, constat utilisateur).
  const contenu =
    current === "onboarding" ? (
      <Onboarding key="onboarding" onInstalled={onInstalled} />
    ) : current === "connect" ? (
      <ConnectGmail key="connect" onConnected={onConnected} onRetrieved={onRetrieved} />
    ) : (
      (() => {
        const Screen = ROUTES[current];
        return <Screen key={current} />;
      })()
    );

  return (
    <RetrievalProvider>
      <AppShell
        current={current}
        onNavigate={setChoisi}
        completedSteps={{ onboarding: installed, connect: connected }}
        sidebarFooter={<RetrievalIndicator current={current} />}
      >
        {contenu}
      </AppShell>
    </RetrievalProvider>
  );
}

export default App;
