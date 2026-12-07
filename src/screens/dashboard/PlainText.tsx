import { useMemo } from "react";
import { splitPlainText } from "@/lib/safe-render";
import { dashboardStrings as t } from "./strings";

/**
 * Texte brut avec liens neutralisés (REQ-030) : les URL sont affichées en
 * texte, jamais dans un `<a>`, et aucun HTML n'est interprété. Rendu LOT-26 :
 * police de texte, `--muted-foreground` sur `--secondary`, jamais souligné
 * (plus de police mono) ; info-bulle « Lien non cliquable ».
 *
 * `splitPlainText` (correctif revue LOT-V2-23, constat L-02) est mémoïsé sur
 * `value` : ce composant affiche aussi le corps complet d'un mail
 * (`FullMailReader`), potentiellement long et avec citations non coupées
 * (LOT-V2-05) — sans mémoïsation, le `matchAll` global de `splitPlainText`
 * recalculerait sur tout le texte à chaque rendu de parent sans rapport
 * (ex. progression de la mini-simulation) tant que la zone reste ouverte.
 */
export function PlainText({
  value,
  className,
  title,
}: {
  value: unknown;
  className?: string;
  title?: string;
}) {
  const segments = useMemo(() => splitPlainText(value), [value]);
  return (
    <span className={className} title={title}>
      {segments.map((seg, i) =>
        seg.kind === "link" ? (
          <span
            key={i}
            data-neutralized-link=""
            title={t.lienNeutralise}
            className="break-all rounded-md bg-secondary px-1 text-muted-foreground"
          >
            {seg.value}
          </span>
        ) : (
          <span key={i}>{seg.value}</span>
        ),
      )}
    </span>
  );
}
