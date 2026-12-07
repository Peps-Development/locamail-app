/**
 * Écran Réglages (LOT-23.12) : droits RGPD — export, purge complète,
 * rétention paramétrable (REQ-031) — et désinstallation propre (REQ-006).
 *
 * Chaque action destructrice (purge, désinstallation) exige une confirmation
 * explicite via `ConfirmDialog` : un simple clic n'invoque jamais l'IPC. Ces
 * deux actions appellent l'IPC directement (plutôt que `useIpcCall`) pour
 * piloter elles-mêmes la fermeture de la boîte de dialogue après succès, sans
 * synchroniser un état dérivé dans un effet (cf. `ConnectGmail.tsx`).
 * Le réglage de télémétrie (LOT-18) vit sur le tableau de bord et n'est pas
 * dupliqué ici.
 *
 * Hotfix LOT-V2-03e (constat utilisateur) : l'écran Journal (historique des
 * actions, pause globale, liste d'exclusion — REQ-022/023) n'est plus un
 * onglet séparé de la barre latérale ; il devient la première section de cet
 * écran, pour réduire le nombre d'onglets (sidebar : Installation, Connexion
 * Gmail, Tableau de bord, Réglages). `Journal.tsx` lui-même n'est pas
 * modifié — seul son point de montage change.
 */
import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { cardSurface } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import {
  exportData,
  getRetentionDays,
  openPrivacyPolicy,
  purgeAllData,
  setRetentionDays,
  startStyleAnalysis,
  uninstall,
} from "@/ipc";
import { fr } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { toFailureState, useIpcCall, type IpcCallState } from "@/lib/useIpcCall";
import Journal from "@/screens/Journal";
import { ExportLogsButton } from "@/screens/install/ExportLogsButton";
import { AppearanceChoice } from "@/screens/settings/AppearanceChoice";
import { ConfirmDialog } from "@/screens/settings/ConfirmDialog";
import { InstallPing } from "@/screens/settings/InstallPing";
import { settingsFr } from "@/screens/settings/strings";
import { StyleAnalysisProgressView } from "@/screens/style/StyleAnalysisProgress";
import { useStyleAnalysisProgress } from "@/screens/style/useStyleAnalysisProgress";

function JournalSection() {
  const t = settingsFr.journal;
  return (
    <section data-testid="journal-section" className={cardClass}>
      <h2 className={cardTitleClass}>{t.titre}</h2>
      <Journal headingLevel={3} />
    </section>
  );
}

/** Carte de section (primitive 3) : 24 px de rayon, `shadow-card`, 24 px de marge. */
const cardClass = cn(cardSurface, "flex flex-col gap-4 p-6 text-base");
const cardTitleClass = "text-[1.375rem] leading-tight text-section-title";

const DEFAULT_RETENTION_DAYS = 90;

function ExportSection() {
  const t = settingsFr.export;
  const { state, run } = useIpcCall(exportData);
  const busy = state.status === "loading";

  return (
    <section data-testid="privacy-data" className={cardClass}>
      <h2 className={cardTitleClass}>{t.titre}</h2>
      <p className="text-muted-foreground">{t.texte}</p>
      <Button variant="outline" className="self-start" onClick={() => void run()} disabled={busy}>
        {busy ? t.enCours : t.bouton}
      </Button>
      {state.status === "success" && (
        <p role="status" className="text-muted-foreground">
          {t.succes}{" "}
          <span className="select-all break-all font-semibold text-foreground">{state.data}</span>
        </p>
      )}
      {state.status === "unavailable" && (
        <p role="status" className="text-muted-foreground">
          {fr.etats.indisponible}
        </p>
      )}
      {state.status === "error" && (
        <p role="alert" className="text-destructive">
          {state.message}
        </p>
      )}
    </section>
  );
}

function PurgeSection() {
  const t = settingsFr.purge;
  const [open, setOpen] = useState(false);
  const [texte, setTexte] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<IpcCallState<null>>({ status: "idle" });
  const inputId = useId();

  async function confirmer() {
    setBusy(true);
    try {
      await purgeAllData();
      setResult({ status: "success", data: null });
      setOpen(false);
      setTexte("");
    } catch (e) {
      setResult(toFailureState(e));
    } finally {
      setBusy(false);
    }
  }

  function fermer() {
    if (busy) return;
    setOpen(false);
    setTexte("");
  }

  return (
    <section className={cardClass}>
      <h2 className={cardTitleClass}>{t.titre}</h2>
      <p className="text-muted-foreground">{t.texte}</p>
      <Button
        variant="destructive-outline"
        className="self-start"
        onClick={() => setOpen(true)}
        disabled={busy}
      >
        {t.bouton}
      </Button>
      {result.status === "success" && (
        <p role="status" className="text-muted-foreground">
          {t.succes}
        </p>
      )}
      {result.status === "unavailable" && (
        <p role="status" className="text-muted-foreground">
          {fr.etats.indisponible}
        </p>
      )}
      {result.status === "error" && (
        <p role="alert" className="text-destructive">
          {result.message}
        </p>
      )}

      <ConfirmDialog
        open={open}
        title={t.dialogueTitre}
        description={t.dialogueTexte}
        confirmLabel={t.confirmer}
        confirmBusyLabel={t.enCours}
        cancelLabel={t.annuler}
        busy={busy}
        confirmDisabled={texte !== t.motCle}
        onConfirm={() => void confirmer()}
        onCancel={fermer}
      >
        <label htmlFor={inputId} className="text-base font-semibold">
          {t.champLabel(t.motCle)}
        </label>
        <Input
          id={inputId}
          value={texte}
          autoComplete="off"
          disabled={busy}
          className="mt-1"
          onChange={(e) => setTexte(e.target.value)}
        />
      </ConfirmDialog>
    </section>
  );
}

function RetentionSection() {
  const t = settingsFr.retention;
  const lecture = useIpcCall(getRetentionDays, { auto: true });
  const [edite, setEdite] = useState<number | null>(null);
  const inputId = useId();
  const erreurId = useId();

  const chargee = lecture.state.status === "success" ? lecture.state.data : DEFAULT_RETENTION_DAYS;
  const jours = edite ?? chargee;
  const sauvegarde = useIpcCall(() => setRetentionDays(jours));
  const invalide = !Number.isInteger(jours) || jours < 1;
  const busy = sauvegarde.state.status === "loading";

  return (
    <section className={cardClass}>
      <h2 className={cardTitleClass}>{t.titre}</h2>
      <p className="text-muted-foreground">{t.texte}</p>
      <div className="flex flex-wrap items-end gap-3">
        <div className="flex flex-col gap-1">
          <label htmlFor={inputId} className="text-sm font-semibold text-muted-foreground">
            {t.champLabel}
          </label>
          <Input
            id={inputId}
            type="number"
            min={1}
            step={1}
            inputMode="numeric"
            className="w-28"
            value={Number.isNaN(jours) ? "" : jours}
            aria-invalid={invalide || undefined}
            aria-describedby={invalide ? erreurId : undefined}
            onChange={(e) => setEdite(e.target.valueAsNumber)}
          />
        </div>
        <Button variant="outline" onClick={() => void sauvegarde.run()} disabled={invalide || busy}>
          {busy ? t.enregistrementEnCours : t.enregistrer}
        </Button>
      </div>
      {invalide && (
        <p id={erreurId} role="alert" className="text-sm text-destructive">
          {t.erreurValeur}
        </p>
      )}
      {sauvegarde.state.status === "success" && (
        <p role="status" className="text-muted-foreground">
          {t.succes(jours)}
        </p>
      )}
      {sauvegarde.state.status === "unavailable" && (
        <p role="status" className="text-muted-foreground">
          {fr.etats.indisponible}
        </p>
      )}
      {sauvegarde.state.status === "error" && (
        <p role="alert" className="text-destructive">
          {sauvegarde.state.message}
        </p>
      )}
    </section>
  );
}

function UninstallSection() {
  const t = settingsFr.uninstall;
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<IpcCallState<null>>({ status: "idle" });

  async function confirmer() {
    setBusy(true);
    try {
      await uninstall();
      setResult({ status: "success", data: null });
      setOpen(false);
    } catch (e) {
      setResult(toFailureState(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className={cardClass}>
      <h2 className={cardTitleClass}>{t.titre}</h2>
      <p className="text-muted-foreground">{t.texte}</p>
      <Button
        variant="destructive-outline"
        className="self-start"
        onClick={() => setOpen(true)}
        disabled={busy}
      >
        {t.bouton}
      </Button>
      {result.status === "success" && (
        <p role="status" className="text-muted-foreground">
          {t.succes}
        </p>
      )}
      {result.status === "unavailable" && (
        <p role="status" className="text-muted-foreground">
          {fr.etats.indisponible}
        </p>
      )}
      {result.status === "error" && (
        <p role="alert" className="text-destructive">
          {result.message}
        </p>
      )}

      <ConfirmDialog
        testId="uninstall-dialog"
        open={open}
        title={t.dialogueTitre}
        description={t.dialogueTexte}
        confirmLabel={t.confirmer}
        confirmBusyLabel={t.enCours}
        cancelLabel={t.annuler}
        busy={busy}
        onConfirm={() => void confirmer()}
        onCancel={() => !busy && setOpen(false)}
      />
    </section>
  );
}

/**
 * « Relancer l'analyse de style » (LOT-V2-09, étape 3, REQ-033/036) — action
 * explicite seulement : `startStyleAnalysis` (`start_style_analysis`,
 * IPC gelée LOT-V2-20) n'est **jamais** appelée automatiquement par cet
 * écran. Relance toujours, même après un profil déjà `Done` (HANDOFF
 * LOT-V2-06). `StyleAnalysisProgress` (polling + `style://progress`) affiche
 * l'avancement n/300 pendant la relance — jamais émis par cette commande
 * elle-même (pas d'`AppHandle` dans son contrat), d'où le polling de repli.
 */
function StyleAnalysisSection() {
  const t = settingsFr.styleAnalysis;
  const { state, run } = useIpcCall(startStyleAnalysis);
  const busy = state.status === "loading";
  const progress = useStyleAnalysisProgress();
  // Revue LOT-V2-24c, L-02 : après un échec, seul « Réessayer » (dans
  // l'alerte d'échec) est proposé — pas deux boutons qui font la même chose.
  const echec = progress.state.status === "failed";

  return (
    <section className={cardClass}>
      <h2 className={cardTitleClass}>{t.titre}</h2>
      <p className="text-muted-foreground">{t.texte}</p>
      {!echec && (
        <Button variant="outline" className="self-start" onClick={() => void run()} disabled={busy}>
          {busy ? t.enCours : t.bouton}
        </Button>
      )}
      {state.status === "success" && (
        <p role="status" className="text-muted-foreground">
          {t.succes}
        </p>
      )}
      {state.status === "unavailable" && (
        <p role="status" className="text-muted-foreground">
          {fr.etats.indisponible}
        </p>
      )}
      {state.status === "error" && (
        <p role="alert" className="text-destructive">
          {state.message}
        </p>
      )}
      <StyleAnalysisProgressView progress={progress} />
    </section>
  );
}

/** Lien vers la politique publiée (LOT-V2-16, REQ-045) : l'adresse est une
 * constante côté Rust, ce bouton ne transmet rien. */
function PrivacyPolicyLink() {
  const t = settingsFr.confidentialite;
  const { state, run } = useIpcCall(openPrivacyPolicy);
  return (
    <>
      <Button variant="link" className="self-start" onClick={() => void run()}>
        {t.politique}
      </Button>
      {state.status === "error" && (
        <p role="alert" className="text-destructive">
          {state.message}
        </p>
      )}
    </>
  );
}

function PrivacySection() {
  const t = settingsFr.confidentialite;
  return (
    <section className={cardClass}>
      <h2 className={cardTitleClass}>{t.titre}</h2>
      <PrivacyPolicyLink />
      <ExportLogsButton />
      <hr className="border-border" />
      <InstallPing />
    </section>
  );
}

export default function Settings() {
  // Ordre arrêté par D-011 : Apparence, Style d'écriture, Journal, Exporter mes
  // données, Rétention, Confidentialité, Effacer toutes mes données, Désinstaller.
  return (
    <section className="flex max-w-[720px] flex-col gap-5">
      <AppearanceChoice />
      <StyleAnalysisSection />
      <JournalSection />
      <ExportSection />
      <RetentionSection />
      <PrivacySection />
      <PurgeSection />
      <UninstallSection />
    </section>
  );
}
