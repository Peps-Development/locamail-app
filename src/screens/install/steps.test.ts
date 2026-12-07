import { describe, expect, it } from "vitest";
import type { InstallState } from "@/ipc";
import {
  deriveSteps,
  finalTestPassed,
  hasReducedPerformance,
  isComplete,
  isResumable,
  overallPct,
} from "./steps";

const s = (step: InstallState["step"], status: InstallState["status"], pct = 0, message = "") =>
  ({ step, status, progress_pct: pct, message }) satisfies InstallState;

describe("steps — dérivation des 6 étapes", () => {
  it("sans état : 6 étapes en attente, 0 %", () => {
    expect(deriveSteps(null).map((v) => v.status)).toEqual(Array(6).fill("pending"));
    expect(overallPct(null)).toBe(0);
  });

  it("étapes antérieures terminées, courante avec son statut, suivantes en attente", () => {
    const v = deriveSteps(s("model", "running", 50));
    expect(v.map((x) => x.status)).toEqual([
      "done",
      "done",
      "running",
      "pending",
      "pending",
      "pending",
    ]);
    expect(v.filter((x) => x.current).map((x) => x.step)).toEqual(["model"]);
    expect(overallPct(s("model", "running", 50))).toBe(42);
  });

  it("fin d'installation = gpu terminé, 100 %, test final passé", () => {
    const fin = s("gpu", "done", 100);
    expect(isComplete(fin)).toBe(true);
    expect(overallPct(fin)).toBe(100);
    expect(finalTestPassed(fin)).toBe(true);
    expect(finalTestPassed(s("inference_test", "running", 30))).toBe(false);
    expect(finalTestPassed(s("inference_test", "done", 100))).toBe(true);
  });

  it("reprise : ni état initial, ni installation terminée", () => {
    expect(isResumable(s("preflight", "pending"))).toBe(false);
    expect(isResumable(s("gpu", "done", 100))).toBe(false);
    expect(isResumable(s("model", "running", 40))).toBe(true);
    expect(isResumable(s("engine", "failed"))).toBe(true);
  });

  it("performances réduites détectées sur l'étape gpu uniquement", () => {
    expect(
      hasReducedPerformance(s("gpu", "done", 100, "Performances réduites : 80 % en VRAM.")),
    ).toBe(true);
    expect(hasReducedPerformance(s("gpu", "done", 100, "GPU OK."))).toBe(false);
    expect(hasReducedPerformance(s("model", "running", 1, "performances réduites"))).toBe(false);
  });
});
