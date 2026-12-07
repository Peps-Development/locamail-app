/**
 * Écran d'installation (LOT-11) : préflight chiffré, 6 étapes avec
 * progression, reprise après relance, avertissement performances réduites,
 * export des logs en cas d'échec. Aucune commande terminal n'est proposée.
 *
 * Hotfix LOT-V2-03b (constat utilisateur) : cet écran hydrate son état
 * depuis `get_install_state` au montage (installation déjà faite → étape
 * instantanément terminée).
 *
 * Hotfix LOT-V2-03d (revue LOT-V2-03c, H-02 non renoncé) : les onglets de la
 * barre latérale SONT désormais les étapes du parcours guidé (REQ-033),
 * plutôt qu'un unique écran qui enchaînait installer → connecter →
 * récupérer. Cet écran ne porte plus que le clic 1/3 (installation) — les
 * clics 2/3 et 3/3 (connexion Gmail, récupération) vivent sur l'onglet
 * « Connexion Gmail » (`ConnectGmail.tsx`). Une fois l'installation
 * terminée — qu'elle vienne de se terminer à l'instant (`launch()` résolu
 * cette séance) ou qu'elle le soit déjà (reprise) sans jamais la refaire —
 * `onInstalled` bascule l'app sur cet onglet ; il ne se déclenche QUE sur la
 * transition réelle de `install.status` vers `"success"` (pas au montage
 * d'une IA déjà installée), pour ne jamais faire rebondir un utilisateur qui
 * revisite volontairement cet écran une fois l'installation acquise.
 */
import { useEffect, useState } from "react";
import { CheckCircle2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { IpcStateView } from "@/components/IpcStateView";
import { StatusBanner } from "@/components/StatusBanner";
import { ExportLogsButton } from "./install/ExportLogsButton";
import { PreflightBanner } from "./install/PreflightBanner";
import { StepList } from "./install/StepList";
import {
  finalTestPassed,
  hasReducedPerformance,
  isComplete,
  isFailed,
  isResumable,
} from "./install/steps";
import { installFr } from "./install/strings";
import { useInstallFlow } from "./install/useInstallFlow";

interface OnboardingProps {
  /**
   * Invoqué une fois l'installation terminée (REQ-033, clic 1/3), uniquement
   * sur la transition réelle de cette séance — jamais au montage d'une IA
   * déjà installée (hotfix LOT-V2-03d, voir le commentaire d'en-tête).
   * Optionnel pour ne pas casser les rendus isolés de l'écran (tests,
   * aperçu).
   */
  onInstalled?: () => void;
}

export default function Onboarding({ onInstalled }: OnboardingProps) {
  const { initial, preflight, install, current, launch, recheck, reloadInitial } = useInstallFlow();

  const checking = preflight.status === "loading";
  const installing = install.status === "loading";
  const blocked = preflight.status === "success" && preflight.data.blocking.length > 0;
  const complete = isComplete(current);
  const failed = isFailed(current) || install.status === "error";
  const resumable = !installing && !failed && isResumable(current);
  // Re-revue (H-01) : tout le bloc (préflight, bouton d'installation,
  // bandeau bloquant) attend que `get_install_state` ait réellement répondu —
  // voir le commentaire détaillé plus bas sur `!complete` seul.
  const step1Pending = initial.status !== "loading" && !complete;

  const label = failed
    ? installFr.reessayerInstall
    : resumable
      ? installFr.reprendre
      : installFr.installer;

  // Clic 1/3 (hotfix LOT-V2-03d) : ne bascule l'app sur l'onglet « Connexion
  // Gmail » que sur une transition réelle de `install.status` vers
  // `"success"` cette séance (lancée via `launch()`) — jamais parce que la
  // reprise (`current`/`initial`, hydratés au montage) trouve l'installation
  // déjà complète, pour ne jamais faire rebondir une visite volontaire de
  // cet écran une fois l'installation acquise.
  const [primaryClicks, setPrimaryClicks] = useState(0);
  useEffect(() => {
    if (install.status === "success") onInstalled?.();
  }, [install.status, onInstalled]);

  return (
    <section className="flex flex-col gap-5">
      <p className="max-w-[62ch] text-lg text-muted-foreground">{installFr.intro}</p>

      {resumable && !blocked && (
        <StatusBanner tone="info" title={installFr.repriseTitre}>
          {installFr.reprise}
        </StatusBanner>
      )}

      {failed && (
        <StatusBanner tone="error" title={installFr.echecTitre}>
          <p>
            {install.status === "error"
              ? install.message
              : current?.status === "failed"
                ? current.message
                : null}
          </p>
          <p className="mt-1">{installFr.echecAide}</p>
          <div className="mt-2">
            <ExportLogsButton />
          </div>
        </StatusBanner>
      )}

      {finalTestPassed(current) && (
        <div
          role="status"
          data-state="success"
          className="flex items-start gap-3 rounded-2xl bg-success-muted p-4 text-base"
        >
          <CheckCircle2 aria-hidden className="mt-0.5 size-5 shrink-0 text-success" />
          <div className="flex flex-col gap-0.5">
            <p className="font-semibold">
              {complete ? installFr.termineTitre : installFr.testFinalOk}
            </p>
            {complete && <p className="text-muted-foreground">{installFr.testFinalOk}</p>}
            {complete && <p className="text-muted-foreground">{installFr.termine}</p>}
          </div>
        </div>
      )}

      {hasReducedPerformance(current) && (
        <StatusBanner tone="info" title={installFr.perfReduitesTitre}>
          <p>{installFr.perfReduites}</p>
          <p>{installFr.perfSuggestion}</p>
        </StatusBanner>
      )}

      {/* Hotfix LOT-V2-03b (constat utilisateur) : l'espace disque n'est requis
          que pour le téléchargement du modèle (préflight) — une fois l'IA
          installée, un verdict de préflight (même en échec, ex. l'espace
          libre a diminué depuis) ne doit plus jamais s'afficher. L'état
          « installé » est déjà communiqué par le bloc de succès ci-dessous
          (`finalTestPassed`), donc ce bloc disparaît simplement.

          Re-revue (H-01) : `!complete` seul ne suffit pas — `complete` est
          aussi `false` tant que `get_install_state` n'a pas encore répondu
          (pas seulement quand l'IA n'est vraiment pas installée), et
          `loadInitial`/`checkSystem` (`useInstallFlow.ts`) démarrent en
          parallèle sans ordre garanti. Si le préflight (syscall disque,
          rapide) répond avant `get_install_state` (déchiffrement SQLCipher,
          plus lent), le bandeau bloquant — et, de la même façon, le bouton
          d'installation lui-même avec son indicateur « bloqué » — pouvaient
          s'afficher brièvement même sur une IA déjà installée. Les deux
          blocs ci-dessous attendent donc `step1Pending` (état initial
          réellement connu ET pas déjà complet) plutôt que `!complete` seul. */}
      {step1Pending && (
        <Card data-testid="install-preflight" className="flex flex-col gap-4 p-6">
          <h2 className="text-[1.375rem] leading-tight">{installFr.etapes.preflight}</h2>
          {step1Pending &&
            (preflight.status === "success" ? (
              <PreflightBanner report={preflight.data} />
            ) : checking ? (
              <p role="status" className="flex items-center gap-2 text-base text-muted-foreground">
                {installFr.verificationEnCours}
              </p>
            ) : (
              <IpcStateView state={preflight} onRetry={recheck}>
                {() => null}
              </IpcStateView>
            ))}

          {step1Pending && (
            <div className="flex flex-wrap items-center gap-3">
              <Button
                size="lg"
                onClick={() => {
                  setPrimaryClicks((n) => n + 1);
                  void launch();
                }}
                disabled={blocked || checking || installing}
                aria-describedby={blocked ? "install-bloque" : undefined}
              >
                {installing ? installFr.installationEnCours : label}
              </Button>
              {blocked && (
                <Button variant="outline" onClick={() => void recheck()}>
                  {installFr.verifierANouveau}
                </Button>
              )}
              {blocked && (
                <span id="install-bloque" className="sr-only">
                  {installFr.bloqueTitre}
                </span>
              )}
            </div>
          )}
        </Card>
      )}

      {initial.status !== "success" && !current ? (
        <IpcStateView state={initial} onRetry={() => void reloadInitial()}>
          {() => null}
        </IpcStateView>
      ) : (
        <Card data-testid="install-steps" className="flex flex-col gap-4 p-6">
          <h2 className="text-[1.375rem] leading-tight">{installFr.listeEtapes}</h2>
          <StepList state={current} />
        </Card>
      )}

      {install.status === "unavailable" && (
        <IpcStateView state={install}>{() => null}</IpcStateView>
      )}

      {/* Exposé pour le test (REQ-002) : décompte des clics sur le bouton
          d'installation lui-même. Hors arbre d'accessibilité — artefact de
          test, pas une donnée utile. */}
      <p data-testid="primary-click-count" aria-hidden="true" className="sr-only">
        {primaryClicks}
      </p>
    </section>
  );
}
