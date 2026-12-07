import { CheckCircle2, Circle, Loader2, XCircle } from "lucide-react";
import type { InstallState, InstallStepStatus } from "@/ipc";
import { ProgressBar } from "@/components/ProgressBar";
import { cn } from "@/lib/utils";
import { deriveSteps, overallPct } from "./steps";
import { installFr } from "./strings";

const ICONS: Record<InstallStepStatus, typeof Circle> = {
  pending: Circle,
  running: Loader2,
  done: CheckCircle2,
  failed: XCircle,
};

/** Les 6 étapes de l'installation avec leur statut et la progression (REQ-002). */
export function StepList({ state }: { state: InstallState | null }) {
  const steps = deriveSteps(state);
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-1.5">
        <div className="flex justify-between gap-3 text-sm">
          <span className="font-semibold">{installFr.progressionGlobale}</span>
          <span className="text-muted-foreground">{Math.round(overallPct(state))} %</span>
        </div>
        <ProgressBar value={overallPct(state)} label={installFr.progressionGlobale} />
      </div>
      <ol aria-label={installFr.listeEtapes} className="flex flex-col">
        {steps.map(({ step, status, current }) => {
          const Icon = ICONS[status];
          return (
            <li
              key={step}
              data-step={step}
              data-status={status}
              aria-current={current ? "step" : undefined}
              className="flex flex-col gap-1.5 border-b border-border py-2 last:border-b-0"
            >
              <div className="flex min-h-11 items-center gap-3 text-base">
                <Icon
                  aria-hidden
                  className={cn(
                    "size-6 shrink-0 p-0.5",
                    status === "pending" && "text-muted-foreground",
                    status === "running" && "animate-spin text-primary motion-reduce:animate-none",
                    status === "done" && "text-success",
                    status === "failed" && "text-destructive",
                  )}
                />
                <span className={cn("flex-1", current && "font-semibold")}>
                  {installFr.etapes[step]}
                </span>
                <span
                  className={cn(
                    "text-sm",
                    status === "failed" ? "text-destructive" : "text-muted-foreground",
                  )}
                >
                  {installFr.statuts[status]}
                </span>
              </div>
              {current && state && state.status !== "pending" && (
                <div className="flex flex-col gap-1 pb-2 pl-9">
                  {state.status === "running" && (
                    <ProgressBar value={state.progress_pct} label={installFr.progressionEtape} />
                  )}
                  {state.message && (
                    <p className="text-sm text-muted-foreground">{state.message}</p>
                  )}
                </div>
              )}
            </li>
          );
        })}
      </ol>
    </div>
  );
}
