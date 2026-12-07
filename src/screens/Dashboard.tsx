/**
 * Tableau de bord — refonte « recette 3 clics » (LOT-V2-22, amendement
 * 2026-10-21, REQ-016/019/048/049) : exactement **trois boîtes** (À traiter
 * / À garder / Lecture, `BoxNav`), **split view** liste + panneau de lecture
 * (`MailList`/`ReadingPane`), repère « ⚠ Pas sûr » + N-best (`NotSureBadge`,
 * **aucun pourcentage de confiance nulle part**), et « Déplacer vers… » en
 * un clic (détail, clic droit, glisser-déposer) avec toast `role="status"`
 * Annuler/Toujours (`useMailActions`).
 *
 * Préserve tel quel ce qui a été construit par les lots précédents :
 *  - LOT-V2-03e : bouton « Actualiser » (passe incrémentale `run_sync`,
 *    REQ-012), garantie « rien n'est modifié dans Gmail » (REQ-013 crit. 2),
 *    résumé collant d'actualisation, message de premier lancement de
 *    l'analyse de style (REQ-036) — AC-V2-088…090.
 *  - LOT-V2-24 : taux de correction et « Statistiques d'usage anonymes »
 *    retirés (jamais demandés, décision utilisateur 2026-10-24).
 *  - LOT-18 : lecture seule stricte, rendu en texte brut (REQ-030).
 *
 * Lecture seule stricte maintenue : aucune action d'écriture Gmail n'est
 * jamais proposée au-delà de la correction de catégorie (REQ-019, déjà en
 * production depuis LOT-23.9) et des deux squelettes désactivés montés par
 * le panneau de lecture (`FullMailReader`/`DraftPanel`, remplis par
 * LOT-V2-23/LOT-V2-09).
 */
import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  PanelLeftClose,
  PanelLeftOpen,
  PanelRightClose,
  PanelRightOpen,
  RefreshCw,
} from "lucide-react";
import { HeaderActions } from "@/components/HeaderActions";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { IpcStateView } from "@/components/IpcStateView";
import { StatusBanner } from "@/components/StatusBanner";
import { getClassifications } from "@/ipc";
import type { ClassifiedEmail, EmailCategory } from "@/ipc";
import type { DashboardBox } from "@/lib/categories";
import { fr } from "@/lib/i18n";
import { useRetrieval } from "@/lib/retrieval";
import type { RetrievalContextValue } from "@/lib/retrieval";
import { useIpcCall } from "@/lib/useIpcCall";
import { cn } from "@/lib/utils";
import { BoxNav } from "@/screens/dashboard/BoxNav";
import { countByBox, filterBox } from "@/screens/dashboard/boxes";
import { MailList } from "@/screens/dashboard/MailList";
import { ReadingPane } from "@/screens/dashboard/ReadingPane";
import { SimulationProgress } from "@/screens/dashboard/SimulationProgress";
import { StyleAnalysisProgress } from "@/screens/style/StyleAnalysisProgress";
import { useMailActions } from "@/screens/dashboard/useMailActions";
import { useSyncLoop } from "@/screens/dashboard/useSyncLoop";
import { dashboardStrings as t } from "@/screens/dashboard/strings";

/** Dernier état terminal d'actualisation mémorisé (Review LOT-V2-03e, H-01). */
type RetrievalRefreshState = RetrievalContextValue["refreshState"];

/**
 * Applique les corrections optimistes locales par-dessus la liste reçue
 * (REQ-019) : la liste change de boîte immédiatement après un clic, avant
 * même la confirmation du backend.
 */
function withCorrections(
  items: readonly ClassifiedEmail[],
  corrections: Readonly<Record<string, EmailCategory>>,
): ClassifiedEmail[] {
  if (Object.keys(corrections).length === 0) return items as ClassifiedEmail[];
  return items.map((item) => {
    const corrected = corrections[item.gmail_id];
    return corrected
      ? { ...item, classification: { ...item.classification, category: corrected } }
      : item;
  });
}

// Largeur de la liste en % de la carte de tri (prototype validé : 5/12 par défaut,
// bornes 25-70 %, pas de 4 % au clavier).
const LIST_MIN = 25;
const LIST_MAX = 70;
const LIST_DEFAULT = 41.6667;
const LIST_STEP = 4;

export default function Dashboard() {
  const liste = useIpcCall(getClassifications, { auto: true });
  // Contexte partagé (hotfix LOT-V2-03c) : même run que l'étape 3 de
  // l'onboarding — « Actualiser » le déclenche comme n'importe quel autre
  // appelant, sa progression/son résultat restent visibles en naviguant.
  const simulation = useRetrieval(); // security-basics-exception: D-014 (useRetrieval, not eval)
  const enCours = simulation.busy;

  // Un seul code path pour « Déplacer vers… » (détail, clic droit, DnD,
  // N-best) — voir `useMailActions` pour le détail du contrat.
  const mailActions = useMailActions(() => void liste.run());

  // Cadence 3 min (REQ-012), suspendue pendant tout run en cours.
  useSyncLoop(() => enCours);

  // « Boîte vide avant ce run », capturé une seule fois dès le premier
  // succès de `liste` (motif React « Storing information from previous
  // renders », pas un effet — voir l'ancien Dashboard.tsx / review M1 pour
  // le détail de ce choix).
  const [preRunEmpty, setPreRunEmpty] = useState<boolean | null>(null);
  if (preRunEmpty === null && liste.state.status === "success") {
    setPreRunEmpty(liste.state.data.length === 0);
  }

  const actualiser = () => simulation.refresh();

  // Rafraîchit la liste affichée après chaque run réussi : premier tri
  // (onboarding) comme actualisation — sinon les boîtes restent à 0 jusqu'au
  // prochain tour de `useSyncLoop` (recette LOT-V2-24).
  useEffect(() => {
    if (simulation.state.status === "success" || simulation.refreshState.status === "success") {
      void liste.run();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [simulation.state, simulation.refreshState]);

  const premierLancement =
    simulation.successCount === 1 && simulation.state.status === "success" && preRunEmpty === true;

  // Résumé d'actualisation collant (Review LOT-V2-03e, H-01).
  const [lastRefresh, setLastRefresh] = useState<RetrievalRefreshState | null>(null);
  const refreshCourant = simulation.refreshState;
  if (
    (refreshCourant.status === "success" ||
      refreshCourant.status === "error" ||
      refreshCourant.status === "unavailable") &&
    refreshCourant !== lastRefresh
  ) {
    setLastRefresh(refreshCourant);
  }

  const messageActualisation = (): string => {
    const r = lastRefresh;
    if (r?.status !== "success") return "";
    if (r.data.account_status === "needs_reconnect") return t.reconnexionNecessaire;
    if (r.data.account_status === "disconnected") return t.boiteNonConnectee;
    return r.data.new_count === 0
      ? t.actualisationAucunNouveauMail
      : t.actualisationNouveaux(r.data.new_count);
  };

  // --- LOT-V2-22 : 3 boîtes + split view --------------------------------
  const [selectedBox, setSelectedBox] = useState<DashboardBox>("a_traiter");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  // Proxy « non lu » (écart documenté, HANDOFF LOT-V2-22) : `ClassifiedEmail`
  // ne porte aucun champ de lecture côté backend — un mail est considéré lu
  // dès sa première sélection dans CETTE séance (jamais persisté).
  const [openedIds, setOpenedIds] = useState<ReadonlySet<string>>(() => new Set());
  // LOT-30 (D-021, REQ-054) : deux masquages exclusifs, jamais de carte vide —
  // `paneHidden` (liste seule) et `listHidden` (panneau de lecture seul, sur
  // toute la largeur). État de séance : ni l'un ni l'autre n'est mémorisé.
  const [paneHidden, setPaneHidden] = useState(false);
  const [listHidden, setListHidden] = useState(false);
  const [listWidth, setListWidth] = useState(LIST_DEFAULT);
  const splitRef = useRef<HTMLDivElement>(null);

  function selectMail(gmailId: string) {
    setSelectedId(gmailId);
    setOpenedIds((prev) => (prev.has(gmailId) ? prev : new Set(prev).add(gmailId)));
  }

  function selectBox(box: DashboardBox) {
    setSelectedBox(box);
    setSelectedId(null);
    // Plus de mail choisi : la liste revient (le panneau n'aurait rien à lire).
    setListHidden(false);
  }

  function togglePane() {
    // Masquer le panneau réaffiche la liste (exclusifs, AC-076).
    setListHidden(false);
    setPaneHidden((hidden) => !hidden);
  }

  function toggleList() {
    // Masquer la liste réaffiche le panneau (exclusifs, AC-076).
    setPaneHidden(false);
    setListHidden((hidden) => !hidden);
  }

  // Redimensionnement à la souris (non couvert par les tests — jsdom ne
  // simule pas de layout réel, voir HANDOFF) : mesuré contre le bord gauche
  // et la largeur du conteneur de la vue scindée (`splitRef`), jamais
  // `window.innerWidth` (la barre latérale + le padding décaleraient le calcul).
  function startPointerResize() {
    const onMove = (e: PointerEvent) => {
      const rect = splitRef.current?.getBoundingClientRect();
      if (!rect || rect.width <= 0) return;
      setListWidth(
        Math.min(LIST_MAX, Math.max(LIST_MIN, ((e.clientX - rect.left) / rect.width) * 100)),
      );
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <section className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto">
        <HeaderActions>
          <Button variant="outline" onClick={actualiser} disabled={enCours}>
            <RefreshCw aria-hidden="true" className={cn(enCours && "animate-spin")} />
            {enCours ? t.actualisationEnCours : t.actualiser}
          </Button>
          <p className="text-sm leading-snug text-muted-foreground">{t.actualiserAide}</p>
        </HeaderActions>

        {lastRefresh?.status === "success" ? (
          <p
            role="status"
            className="text-sm text-muted-foreground"
            data-testid="simulation-summary"
          >
            {messageActualisation()} · {t.ecrituresGmail} :{" "}
            <strong className="font-semibold text-foreground" data-testid="gmail-writes">
              0
            </strong>
          </p>
        ) : (
          lastRefresh === null &&
          simulation.state.status === "success" && (
            <p
              role="status"
              className="text-sm text-muted-foreground"
              data-testid="simulation-summary"
            >
              {t.resultat(simulation.state.data.count)} · {t.ecrituresGmail} :{" "}
              <strong className="font-semibold text-foreground" data-testid="gmail-writes">
                {simulation.state.data.gmail_writes}
              </strong>
            </p>
          )
        )}

        <SimulationProgress />
        {/* Deuxième barre, au même endroit (LOT-V2-09 étape 2, REQ-036) :
            l'analyse de style enchaîne sur la récupération ; visible
            seulement pendant qu'elle tourne. */}
        <StyleAnalysisProgress />

        {mailActions.error && (
          <StatusBanner tone="error" title={fr.etats.erreurTitre}>
            {mailActions.error}
          </StatusBanner>
        )}

        {premierLancement && (
          <StatusBanner tone="info" title={fr.styleAnalyse.titre}>
            {fr.styleAnalyse.texte}
          </StatusBanner>
        )}

        {!enCours && (
          <>
            <IpcStateView state={simulation.state} onRetry={simulation.start}>
              {() => null}
            </IpcStateView>
            <IpcStateView state={simulation.refreshState} onRetry={simulation.refresh}>
              {() => null}
            </IpcStateView>
          </>
        )}

        {liste.state.status === "success" ? (
          (() => {
            const items = withCorrections(liste.state.data, mailActions.corrections);
            const counts = countByBox(items);
            const boxItems = filterBox(items, selectedBox);
            const selectedMail = items.find((m) => m.gmail_id === selectedId) ?? null;
            // La liste ne se masque que pour lire un mail : sans mail choisi, elle reste.
            const listVisible = !listHidden || selectedMail === null;
            const readingFullWidth = !listVisible;
            return (
              <Card className="flex min-h-[420px] flex-1 flex-col overflow-hidden">
                <div className="flex flex-wrap items-center gap-2 border-b border-border p-4">
                  <BoxNav
                    items={items}
                    counts={counts}
                    selected={selectedBox}
                    onSelect={selectBox}
                    onDropMail={(gmailId, category) => mailActions.move(gmailId, category)}
                  />
                  <span className="flex-1" />
                  <Button
                    type="button"
                    variant="outline"
                    aria-pressed={!listVisible}
                    disabled={listVisible && selectedMail === null}
                    onClick={toggleList}
                  >
                    {listVisible ? (
                      <PanelLeftClose aria-hidden="true" />
                    ) : (
                      <PanelLeftOpen aria-hidden="true" />
                    )}
                    {listVisible ? t.listeMasquer : t.listeAfficher}
                  </Button>
                  <Button
                    type="button"
                    variant="outline"
                    aria-pressed={paneHidden}
                    onClick={togglePane}
                  >
                    {paneHidden ? (
                      <PanelRightOpen aria-hidden="true" />
                    ) : (
                      <PanelRightClose aria-hidden="true" />
                    )}
                    {paneHidden ? t.panneauAfficher : t.panneauMasquer}
                  </Button>
                </div>
                <div
                  ref={splitRef}
                  className="relative grid min-h-0 flex-1"
                  style={{
                    gridTemplateColumns:
                      paneHidden || readingFullWidth
                        ? "minmax(0, 1fr)"
                        : `minmax(260px, ${listWidth}%) 9px minmax(280px, 1fr)`,
                  }}
                >
                  {listVisible && (
                    <MailList
                      key={selectedBox}
                      items={boxItems}
                      boxLabel={fr.boites[selectedBox]}
                      openedIds={openedIds}
                      selectedId={selectedId}
                      onSelect={selectMail}
                      onMove={(gmailId, category) => mailActions.move(gmailId, category)}
                    />
                  )}
                  {!paneHidden && (
                    <>
                      {listVisible && (
                        <div
                          role="separator"
                          aria-orientation="vertical"
                          aria-label={t.redimensionner}
                          aria-valuemin={LIST_MIN}
                          aria-valuemax={LIST_MAX}
                          aria-valuenow={Math.round(listWidth)}
                          tabIndex={0}
                          onPointerDown={startPointerResize}
                          onKeyDown={(e) => {
                            if (e.key === "ArrowLeft") {
                              e.preventDefault();
                              setListWidth((w) => Math.max(LIST_MIN, w - LIST_STEP));
                            } else if (e.key === "ArrowRight") {
                              e.preventDefault();
                              setListWidth((w) => Math.min(LIST_MAX, w + LIST_STEP));
                            }
                          }}
                          className="group relative cursor-col-resize focus-visible:outline-offset-[-2px]"
                        >
                          <span
                            aria-hidden="true"
                            className="absolute inset-y-0 left-1 w-px bg-border"
                          />
                          <span
                            aria-hidden="true"
                            className="absolute left-0.5 top-1/2 h-9 w-[5px] -translate-y-1/2 rounded-full bg-input opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-visible:opacity-100"
                          />
                        </div>
                      )}
                      <div className="flex min-h-0 min-w-0 flex-col overflow-hidden">
                        <ReadingPane
                          mail={selectedMail}
                          readable={readingFullWidth}
                          onMove={(gmailId, category) => mailActions.move(gmailId, category)}
                        />
                      </div>
                    </>
                  )}
                </div>
              </Card>
            );
          })()
        ) : (
          <Card className="flex min-h-[420px] flex-1 flex-col overflow-hidden">
            <div className="p-5">
              <IpcStateView state={liste.state} onRetry={() => void liste.run()}>
                {() => null}
              </IpcStateView>
            </div>
            {liste.state.status === "loading" && <ListSkeleton />}
          </Card>
        )}
      </section>

      {mailActions.toastMessage && (
        <div className="pointer-events-none absolute inset-x-0 bottom-2 flex justify-center">
          <div
            role="status"
            data-testid="move-toast"
            className="pointer-events-auto flex flex-wrap items-center gap-x-2 gap-y-1 rounded-2xl bg-inkband py-2.5 pl-[18px] pr-3 text-base text-inkband-foreground shadow-lift animate-fade-in"
          >
            <span className="mr-2 font-semibold">{mailActions.toastMessage}</span>
            <ToastButton className="text-inkband-accent" onClick={mailActions.undo}>
              {t.annuler}
            </ToastButton>
            <ToastButton className="text-inkband-foreground" onClick={mailActions.always}>
              {t.toujoursExpediteur}
            </ToastButton>
            <ToastButton className="text-inkband-muted" onClick={mailActions.dismissToast}>
              {t.fermerToast}
            </ToastButton>
          </div>
        </div>
      )}
    </div>
  );
}

/** Bouton texte du toast (bandeau encre) : focus et « Annuler » en `--ink-band-accent`. */
function ToastButton({
  className,
  onClick,
  children,
}: {
  className: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={cn(
        "min-h-9 rounded-[10px] px-2.5 text-[0.9375rem] font-semibold transition-colors duration-150 hover:bg-inkband-foreground/10 focus-visible:outline-inkband-accent",
        className,
      )}
    >
      {children}
    </button>
  );
}

/** Trois lignes squelette pendant le chargement de la liste (fixe sous mouvement réduit). */
function ListSkeleton() {
  return (
    <div aria-hidden="true">
      {[0, 1, 2].map((i) => (
        <div key={i} className="flex flex-col gap-2 border-b border-border px-5 py-4">
          <span className="h-3.5 w-[55%] animate-pulse rounded-full bg-secondary" />
          <span className="h-3 w-[80%] animate-pulse rounded-full bg-secondary" />
          <span className="h-3 w-[65%] animate-pulse rounded-full bg-secondary" />
        </div>
      ))}
    </div>
  );
}
