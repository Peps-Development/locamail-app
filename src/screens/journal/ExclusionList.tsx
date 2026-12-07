/**
 * Liste d'exclusion : expéditeurs, libellés ou dossiers soustraits au tri
 * automatique (REQ-023 crit. 2, AC-044).
 *
 * Les valeurs (ex. adresse d'expéditeur) sont rendues en texte brut, jamais
 * de HTML injecté.
 */
import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { StatusBanner } from "@/components/StatusBanner";
import { addExclusion, errorMessage, removeExclusion, type ExclusionItem } from "@/ipc";
import { fr } from "@/lib/i18n";
import { toPlainText } from "@/lib/safe-render";
import { EXCLUSION_KINDS, exclusionKindLabel, type ExclusionKind } from "@/screens/journal/model";
import { journalStrings as t } from "@/screens/journal/strings";

const selectClassName =
  "min-h-11 rounded-xl border border-input bg-card px-3 text-base text-foreground " +
  "disabled:cursor-not-allowed disabled:opacity-60";

interface ExclusionListProps {
  items: readonly ExclusionItem[];
  /** Appelé après une mutation réussie, pour relire `get_controls`. */
  onChanged: () => void;
}

export function ExclusionList({ items, onChanged }: ExclusionListProps) {
  const kindId = useId();
  const valueId = useId();
  const [kind, setKind] = useState<ExclusionKind>("sender");
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);
  const [removingId, setRemovingId] = useState<number | null>(null);
  const [erreur, setErreur] = useState<string | null>(null);

  async function submit() {
    const trimmed = value.trim();
    if (!trimmed) return;
    setBusy(true);
    setErreur(null);
    try {
      await addExclusion(kind, trimmed);
      setValue("");
      onChanged();
    } catch (e) {
      setErreur(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function remove(id: number) {
    setRemovingId(id);
    setErreur(null);
    try {
      await removeExclusion(id);
      onChanged();
    } catch (e) {
      setErreur(errorMessage(e));
    } finally {
      setRemovingId(null);
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-muted-foreground">{t.exclusions.aide}</p>

      {items.length === 0 ? (
        <p className="text-sm text-muted-foreground">{t.exclusions.vide}</p>
      ) : (
        <ul
          aria-label={t.exclusions.titre}
          className="flex flex-col divide-y divide-border rounded-2xl border border-border bg-card"
        >
          {items.map((item) => (
            <li
              key={item.id}
              className="flex min-h-12 items-center justify-between gap-3 px-4 py-1.5 text-base"
            >
              <span className="flex min-w-0 flex-1 items-baseline gap-1 truncate">
                <span className="text-sm text-muted-foreground">
                  {exclusionKindLabel(item.kind)}
                </span>
                <span aria-hidden="true">·</span>
                <span className="truncate">{toPlainText(item.value)}</span>
              </span>
              <Button
                size="sm"
                variant="ghost"
                disabled={removingId === item.id}
                onClick={() => void remove(item.id)}
              >
                {removingId === item.id ? t.exclusions.retraitEnCours : t.exclusions.retirer}
              </Button>
            </li>
          ))}
        </ul>
      )}

      <form
        className="flex flex-wrap items-end gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <div className="flex flex-col gap-1">
          <label htmlFor={kindId} className="text-sm font-semibold text-muted-foreground">
            {t.exclusions.typeLabel}
          </label>
          <select
            id={kindId}
            className={selectClassName}
            value={kind}
            disabled={busy}
            onChange={(e) => setKind(e.target.value as ExclusionKind)}
          >
            {EXCLUSION_KINDS.map((k) => (
              <option key={k} value={k}>
                {exclusionKindLabel(k)}
              </option>
            ))}
          </select>
        </div>
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <label htmlFor={valueId} className="text-sm font-semibold text-muted-foreground">
            {t.exclusions.valeurLabel}
          </label>
          <Input
            id={valueId}
            value={value}
            placeholder={t.exclusions.valeurPlaceholder}
            disabled={busy}
            onChange={(e) => setValue(e.target.value)}
          />
        </div>
        <Button type="submit" variant="outline" disabled={busy || value.trim().length === 0}>
          {busy ? t.exclusions.ajoutEnCours : t.exclusions.ajouter}
        </Button>
      </form>

      {erreur && (
        <StatusBanner tone="error" title={fr.etats.erreurTitre}>
          {erreur}
        </StatusBanner>
      )}
    </div>
  );
}
