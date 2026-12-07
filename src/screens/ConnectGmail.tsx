/**
 * Écran Connexion Gmail (LOT-14) : connexion de la boîte (clic 2/3). Depuis
 * la V2 (REQ-007 retiré), plus d'import de config tenant : tout compte
 * Gmail se connecte directement. Parle au Rust uniquement via `src/ipc.ts`.
 *
 * Hotfix LOT-V2-03d (revue LOT-V2-03c, H-02 non renoncé) : les onglets de la
 * barre latérale SONT les étapes du parcours guidé (REQ-033) — cet onglet
 * porte désormais, en plus de la connexion (déjà existante depuis
 * LOT-14/22.2), le clic 3/3 (« Récupérer mes mails », REQ-013/036) une fois
 * la boîte connectée et tant qu'aucune récupération n'a jamais eu lieu
 * (`everRetrieved`, combinant le fait persisté — lu une fois au montage via
 * `hasEverRetrieved` — et le run de cette séance, `@/lib/retrieval`, même
 * contexte que le tableau de bord). Cliquer démarre ce run puis bascule
 * *immédiatement* sur le tableau de bord (`onRetrieved`) : il continue en
 * arrière-plan, visible depuis n'importe quel onglet. Revenir sur cet
 * onglet pendant ou après ce run affiche son état réel — jamais de nouveau
 * clic requis. La reconnexion (`needs_reconnect`, LOT-22.2) continue de
 * fonctionner ici, inchangée.
 */
import { useEffect, useRef, useState, type ReactNode } from "react";
import { CheckCircle2, Download } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { IpcStateView } from "@/components/IpcStateView";
import { StatusBanner } from "@/components/StatusBanner";
import { connectGmail, disconnectGmail, getAccount, type AccountInfo } from "@/ipc";
import { fr } from "@/lib/i18n";
import { useRetrieval } from "@/lib/retrieval";
import { hasEverRetrieved } from "@/lib/retrievalFacts";
import { useIpcCall } from "@/lib/useIpcCall";
import { SimulationProgress } from "@/screens/dashboard/SimulationProgress";
import { ConnectionStatus } from "@/screens/connect/ConnectionStatus";
import { DISCONNECTED, toConnectFailure, type ConnectFailure } from "@/screens/connect/model";
import { Reconnect } from "@/screens/connect/Reconnect";
import { connectFr } from "@/screens/connect/strings";
import { RetrievedMails } from "@/screens/install/RetrievedMails";
import { installFr } from "@/screens/install/strings";
import { StyleAnalysisProgress } from "@/screens/style/StyleAnalysisProgress";

function Panel({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Card
      data-testid="connect-account"
      className="flex flex-col gap-4 p-6"
      role="region"
      aria-label={title}
    >
      <h2 className="text-[1.375rem] leading-tight">{title}</h2>
      {children}
    </Card>
  );
}

interface ConnectGmailProps {
  /**
   * Invoqué dès que la boîte est connectée (hotfix LOT-V2-03d) — sert la
   * coche de progression de la barre latérale (`App.tsx`). Idempotent côté
   * appelant. Optionnel pour ne pas casser les rendus isolés de l'écran
   * (tests, aperçu).
   */
  onConnected?: () => void;
  /**
   * Invoqué juste après le démarrage de la toute première récupération
   * (clic 3/3, REQ-013/033) — fait basculer l'app sur le tableau de bord
   * sans attendre la fin du run. Optionnel pour les rendus isolés.
   */
  onRetrieved?: () => void;
}

export default function ConnectGmail({ onConnected, onRetrieved }: ConnectGmailProps) {
  const accountCall = useIpcCall(getAccount, { auto: true });
  const [account, setAccount] = useState<AccountInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<ConnectFailure | null>(null);

  const currentAccount =
    account ?? (accountCall.state.status === "success" ? accountCall.state.data : DISCONNECTED);
  const connected = currentAccount.status === "connected";

  async function connect() {
    setBusy(true);
    setFailure(null);
    try {
      const result = await connectGmail();
      if (mounted.current) setAccount(result);
    } catch (e) {
      if (mounted.current) setFailure(toConnectFailure(e));
    } finally {
      if (mounted.current) setBusy(false);
    }
  }

  async function disconnect() {
    setFailure(null);
    try {
      await disconnectGmail();
      if (mounted.current) setAccount(DISCONNECTED);
    } catch (e) {
      if (mounted.current) setFailure(toConnectFailure(e));
    }
  }

  // Coche de progression (hotfix LOT-V2-03d) : prévient l'app une fois la
  // boîte connectée, qu'elle vienne de l'être à l'instant ou qu'elle le soit
  // déjà (reprise) — `onConnected` reste idempotent côté appelant.
  useEffect(() => {
    if (connected) onConnected?.();
  }, [connected, onConnected]);

  // --- Clic 3/3 : récupérer mes mails (REQ-013/033, met en file REQ-036) ----
  const retrieval = useRetrieval(); // security-basics-exception: D-014 (useRetrieval, not eval)
  // Hotfix LOT-V2-03e : `busy` (pas seulement `state.status`), pour qu'une
  // actualisation incrémentale déclenchée depuis le tableau de bord
  // (`refresh`) reste visible ici aussi (barre de progression, bouton
  // désactivé) — un seul run en vol, quel que soit l'onglet qui l'a lancé.
  const retrieving = retrieval.busy;

  // Fait persisté (hotfix LOT-V2-03d) : une récupération a-t-elle déjà eu
  // lieu dans une séance précédente ? Lu une fois au montage
  // (`hasEverRetrieved`, `@/lib/retrievalFacts` — même sondes que
  // `useInitialScreen`, même angle mort documenté là-bas). Combiné par OU
  // avec le run de cette séance : une fois vrai, ne redescend jamais.
  const [persistedRetrieved, setPersistedRetrieved] = useState(false);
  useEffect(() => {
    let actif = true;
    void hasEverRetrieved().then((v) => {
      if (actif && v) setPersistedRetrieved(true);
    });
    return () => {
      actif = false;
    };
  }, []);
  const everRetrieved =
    persistedRetrieved || retrieval.successCount > 0 || retrieval.state.status === "success";

  // Garde de démontage : évite un `setState` après démontage (écran changé
  // pendant l'attente du navigateur système pour la connexion).
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  function retrieveStep() {
    retrieval.start();
    // Optionnel (rendu isolé de l'écran, tests) : sans lui, le comportement
    // reste celui d'un affichage simple de cette étape.
    onRetrieved?.();
  }

  // Annonce + focus de l'étape 3 qui apparaît (M3, revue LOT-V2-03) : un
  // clic ne révèle le bouton primaire suivant qu'en ajoutant un bloc au même
  // endroit — sans ceci, un lecteur d'écran n'est jamais informé qu'une
  // nouvelle étape interactive est apparue.
  const retrieveHeadingRef = useRef<HTMLParagraphElement>(null);
  useEffect(() => {
    if (connected && !everRetrieved) retrieveHeadingRef.current?.focus();
    // `everRetrieved` est volontairement absent des dépendances : il ne doit
    // déclencher aucun focus, seule l'apparition de l'étape (`connected`) le
    // fait.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [connected]);

  if (currentAccount.status === "needs_reconnect") {
    return (
      <Reconnect
        account={currentAccount}
        busy={busy}
        failure={failure}
        onConnect={() => void connect()}
      />
    );
  }

  return (
    <div className="flex flex-col gap-5">
      <Panel title={connectFr.compte.titre}>
        {!account && accountCall.state.status === "loading" ? (
          <IpcStateView state={accountCall.state}>{() => null}</IpcStateView>
        ) : (
          <>
            {!account && accountCall.state.status === "error" && (
              <IpcStateView state={accountCall.state} onRetry={accountCall.run}>
                {() => null}
              </IpcStateView>
            )}
            <ConnectionStatus
              account={currentAccount}
              busy={busy}
              failure={failure}
              onConnect={() => void connect()}
              onDisconnect={() => void disconnect()}
            />
          </>
        )}
      </Panel>

      {/* Clic 3/3 (hotfix LOT-V2-03d) : le bouton n'apparaît que boîte
          connectée et tant qu'aucune récupération n'a jamais eu lieu. */}
      {connected && !everRetrieved && (
        <Card className="flex flex-col gap-4 p-6">
          <p
            ref={retrieveHeadingRef}
            role="status"
            tabIndex={-1}
            className="text-sm font-[number:var(--eyebrow-weight)] uppercase tracking-[0.14em] text-primary-ink"
          >
            {installFr.etape(3, installFr.recupererMails)}
          </p>
          <p className="text-base text-muted-foreground">{installFr.recupererAide}</p>
          <div>
            <Button size="lg" onClick={retrieveStep} disabled={retrieving}>
              <Download aria-hidden="true" />
              {retrieving ? installFr.recuperationEnCours : installFr.recupererMails}
            </Button>
          </div>
        </Card>
      )}

      {/* Re-revue (nouveau High) : la barre de progression et l'erreur ne
          doivent JAMAIS dépendre de `everRetrieved` — un run ultérieur
          (déclenché depuis le tableau de bord, ex. « Actualiser ») doit
          rester visible sur cet onglet même après une première récupération
          déjà réussie cette séance, sinon cet onglet n'affiche plus ni barre
          complète ni indicateur compact (celui de la barre latérale est
          masqué ici par construction, `RetrievalIndicator.tsx`) pendant
          tout run qui ne serait pas le tout premier — exactement un
          indicateur de progression doit rester visible sur CHAQUE onglet
          pendant qu'un run tourne, jamais zéro. */}
      {connected && retrieving && (
        <Card className="flex flex-col gap-4 p-6">
          <SimulationProgress />
        </Card>
      )}

      {connected &&
        (retrieval.state.status === "error" || retrieval.state.status === "unavailable") && (
          <IpcStateView state={retrieval.state} onRetry={retrieveStep}>
            {() => null}
          </IpcStateView>
        )}

      {/* État de complétion (hotfix LOT-V2-03d) : visible en revenant sur cet
          onglet après coup, sans aucune action requise. Re-revue H-01: le
          message de premier lancement de l'analyse de style (REQ-036) ne
          s'affiche qu'au tout premier succès de la séance
          (`successCount === 1`) — même garde que `Dashboard.tsx` — jamais en
          revisitant après coup, ni après un run ultérieur. */}
      {connected && retrieval.state.status === "success" && (
        <Card data-testid="retrieved-mails" className="flex flex-col gap-4 p-6">
          <div role="status" data-state="success" className="flex items-center gap-2 text-base">
            <CheckCircle2 aria-hidden className="size-5 text-success" />
            <span className="font-semibold">{installFr.mailsRecuperesTitre}</span>
          </div>
          {retrieval.successCount === 1 && (
            <StatusBanner tone="info" title={fr.styleAnalyse.titre}>
              {fr.styleAnalyse.texte}
            </StatusBanner>
          )}
          {/* Deuxième barre (LOT-V2-09 étape 2, REQ-036) : prend le relais de
              celle de la récupération pendant l'analyse de style. */}
          <StyleAnalysisProgress />
          <RetrievedMails result={retrieval.state.data} />
        </Card>
      )}
    </div>
  );
}
