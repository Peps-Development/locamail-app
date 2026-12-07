/**
 * Écran Règles (LOT-23.10) : une règle de tri en langage naturel par
 * catégorie modèle (REQ-024). Lecture seule sur la classification elle-même
 * — la règle guide le prompt, elle ne force jamais une catégorie (AC-045).
 */
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { cardSurface } from "@/components/ui/card";
import { IpcStateView } from "@/components/IpcStateView";
import { StatusBanner } from "@/components/StatusBanner";
import {
  deleteRule,
  errorMessage,
  getRules,
  setRule,
  type EmailCategory,
  type SortingRule,
} from "@/ipc";
import { MODEL_CATEGORIES } from "@/lib/categories";
import { fr } from "@/lib/i18n";
import { useIpcCall } from "@/lib/useIpcCall";
import { cn } from "@/lib/utils";
import { rulesStrings as t } from "@/screens/rules/strings";

// Catégories éditables : les six valeurs que le modèle peut produire
// (`MODEL_CATEGORIES`, `@/lib/categories` — source unique partagée avec
// `CategorySelect`, revue M1 constat N-01). `a_verifier`/`a_revoir` sont des
// replis décidés par l'orchestrateur Rust, jamais par le modèle, donc exclus
// de l'édition ici.

type RowStatus =
  | { kind: "idle" }
  | { kind: "busy"; action: "save" | "delete" }
  | { kind: "error"; message: string };

function RuleRow({ category, initialText }: { category: EmailCategory; initialText: string }) {
  const [text, setText] = useState(initialText);
  const [saved, setSaved] = useState(initialText);
  const [status, setStatus] = useState<RowStatus>({ kind: "idle" });

  const label = fr.categories[category];
  const busy = status.kind === "busy";
  const dirty = text !== saved;

  async function handleSave() {
    setStatus({ kind: "busy", action: "save" });
    try {
      const rule = await setRule(category, text);
      setSaved(rule.rule_text);
      setText(rule.rule_text);
      setStatus({ kind: "idle" });
    } catch (e) {
      setStatus({ kind: "error", message: errorMessage(e) });
    }
  }

  async function handleDelete() {
    setStatus({ kind: "busy", action: "delete" });
    try {
      await deleteRule(category);
      setSaved("");
      setText("");
      setStatus({ kind: "idle" });
    } catch (e) {
      setStatus({ kind: "error", message: errorMessage(e) });
    }
  }

  return (
    <section aria-label={label} className={cn(cardSurface, "flex flex-col gap-3 p-6")}>
      <div className="flex items-baseline justify-between gap-2">
        <h2 className="text-[1.375rem] leading-tight">{label}</h2>
        <span className="text-sm text-muted-foreground tabular-nums">
          {t.longueur(text.length)}
        </span>
      </div>
      <textarea
        value={text}
        onChange={(e) => setText(e.target.value)}
        disabled={busy}
        rows={2}
        placeholder={t.exemplePlaceholder}
        aria-label={t.champLabel(label)}
        className="flex w-full rounded-xl border border-input bg-card px-3.5 py-2.5 text-base text-foreground placeholder:text-muted-foreground disabled:cursor-not-allowed disabled:opacity-60"
      />
      {status.kind === "error" && (
        <p role="alert" className="text-sm text-destructive">
          {status.message}
        </p>
      )}
      <div className="flex items-center gap-3">
        <Button
          onClick={() => void handleSave()}
          disabled={busy || !dirty || text.trim().length === 0}
        >
          {status.kind === "busy" && status.action === "save"
            ? t.enregistrementEnCours
            : t.enregistrer}
        </Button>
        <Button
          variant="outline"
          onClick={() => void handleDelete()}
          disabled={busy || saved.length === 0}
        >
          {status.kind === "busy" && status.action === "delete"
            ? t.suppressionEnCours
            : t.supprimer}
        </Button>
      </div>
    </section>
  );
}

export default function Rules() {
  const rulesCall = useIpcCall(getRules, { auto: true });
  // `unavailable` (get_rules pas encore livré) est traité comme « aucune
  // règle enregistrée » : on laisse l'utilisateur éditer quand même, comme
  // le faisait l'ancien import de config V1.
  const loaded = rulesCall.state.status === "success" || rulesCall.state.status === "unavailable";
  const rules: readonly SortingRule[] =
    rulesCall.state.status === "success" ? rulesCall.state.data : [];

  function ruleFor(category: EmailCategory): string {
    return rules.find((r) => r.category === category)?.rule_text ?? "";
  }

  return (
    <div className="flex max-w-[720px] flex-col gap-5">
      <StatusBanner tone="info" title={t.aideTitre}>
        {t.aideTexte}
      </StatusBanner>
      {loaded ? (
        <div className="flex flex-col gap-3">
          {MODEL_CATEGORIES.map((category) => (
            <RuleRow key={category} category={category} initialText={ruleFor(category)} />
          ))}
        </div>
      ) : (
        <IpcStateView state={rulesCall.state} onRetry={rulesCall.run}>
          {() => null}
        </IpcStateView>
      )}
    </div>
  );
}
