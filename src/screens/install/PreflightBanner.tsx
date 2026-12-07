import { CheckCircle2 } from "lucide-react";
import type { PreflightReport } from "@/ipc";
import { StatusBanner } from "@/components/StatusBanner";
import { fr } from "@/lib/i18n";
import { installFr } from "./strings";

/**
 * Blocages préflight chiffrés (REQ-001 / US-01) : valeur requise et valeur
 * constatée, telles que renvoyées par Rust, en texte brut.
 */
export function PreflightBanner({ report }: { report: PreflightReport }) {
  if (report.blocking.length === 0) {
    return (
      <p role="status" className="flex items-center gap-2 text-base">
        <CheckCircle2 aria-hidden className="size-5 shrink-0 text-success" />
        <span>{installFr.systemeOk}</span>
      </p>
    );
  }
  return (
    <StatusBanner tone="error" title={installFr.bloqueTitre}>
      <p>{installFr.bloqueRien}</p>
      <ul className="mt-2 flex flex-col gap-3">
        {report.blocking.map((issue) => (
          <li key={issue.code} data-issue={issue.code} className="flex flex-col gap-0.5">
            <span className="font-semibold text-foreground">
              {fr.onboarding.prerequis[issue.code]}
            </span>
            <span>
              {installFr.requis} : {issue.required} · {installFr.constate} : {issue.actual}
            </span>
            <span>{installFr.conseils[issue.code]}</span>
          </li>
        ))}
      </ul>
    </StatusBanner>
  );
}
