/**
 * Logique pure de l'écran d'installation : dérive l'état des 6 étapes à partir
 * de l'unique `InstallState` (étape courante + statut) émis par le pipeline.
 */
import type { InstallState, InstallStep, InstallStepStatus } from "@/ipc";

/** Ordre d'exécution du pipeline (LOT-09). */
export const INSTALL_STEPS: readonly InstallStep[] = [
  "preflight",
  "engine",
  "model",
  "alias",
  "inference_test",
  "gpu",
];

export interface StepView {
  step: InstallStep;
  status: InstallStepStatus;
  current: boolean;
}

const indexOf = (step: InstallStep) => INSTALL_STEPS.indexOf(step);

/** Étapes antérieures = terminées ; courante = statut reçu ; suivantes = en attente. */
export function deriveSteps(state: InstallState | null): StepView[] {
  const idx = state ? indexOf(state.step) : -1;
  return INSTALL_STEPS.map((step, i) => ({
    step,
    status: !state || i > idx ? "pending" : i < idx ? "done" : state.status,
    current: i === idx,
  }));
}

/** Avancement global 0–100 (chaque étape pèse 1/6). */
export function overallPct(state: InstallState | null): number {
  if (!state) return 0;
  const idx = indexOf(state.step);
  const within =
    state.status === "done" ? 1 : state.status === "running" ? state.progress_pct / 100 : 0;
  return Math.round(((idx + Math.min(1, Math.max(0, within))) / INSTALL_STEPS.length) * 100);
}

export const isComplete = (s: InstallState | null) => s?.step === "gpu" && s.status === "done";

export const isFailed = (s: InstallState | null) => s?.status === "failed";

/** Test d'inférence JSON réussi (REQ-002 crit. 1). */
export function finalTestPassed(s: InstallState | null): boolean {
  if (!s) return false;
  const idx = indexOf(s.step);
  const test = indexOf("inference_test");
  return idx > test || (idx === test && s.status === "done");
}

/** Installation déjà entamée lors d'une relance (US-03). */
export function isResumable(s: InstallState | null): boolean {
  if (!s || isComplete(s)) return false;
  return !(s.step === "preflight" && s.status === "pending");
}

/**
 * Avertissement VRAM < 95 % (REQ-005 crit. 2). Le contrat IPC figé ne porte
 * pas de champ dédié : le pipeline (LOT-09) le signale dans `message` de
 * l'étape `gpu`, qui doit contenir « performances réduites ».
 */
export function hasReducedPerformance(s: InstallState | null): boolean {
  return s?.step === "gpu" && s.status !== "failed" && /performances r[ée]duites/i.test(s.message);
}
