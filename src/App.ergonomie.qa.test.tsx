/**
 * LOT-30 QA — compléments à `App.ergonomie.test.tsx` (AC-076), écrits sur l'app montée :
 *  - quitter puis rouvrir le tableau de bord DANS la même app (navigation Réglages → Tableau de bord),
 *    pas un démontage complet comme dans le test du builder ;
 *  - le mail choisi disparaît après « Actualiser » alors que la liste est masquée : la garde
 *    `listVisible = !listHidden || selectedMail === null` est la seule chose qui évite le panneau
 *    seul, sans mail (la mutation « garde retirée » survivait aux tests du builder).
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const NOT_IMPLEMENTED = { kind: "not_implemented", message: "Pas encore implémenté." };

function classified(id: string, category: string) {
  return {
    gmail_id: id,
    email_meta_id: id.length * 100 + id.charCodeAt(0),
    sender: `Camille Durand <camille.${id}@client.fr>`,
    subject: `Objet ${id}`,
    date: "2026-12-05T08:00:00Z",
    classification: {
      category,
      confidence: 0.9,
      summary: `Résumé ${id}`,
      actions: [],
      needs_reply: true,
    },
  };
}

const MAILS = [classified("u1", "a_repondre"), classified("u2", "urgent"), classified("f1", "facture")];
let current = MAILS;

beforeEach(() => {
  window.localStorage.clear();
  document.documentElement.className = "";
  current = MAILS;
  window.matchMedia = vi.fn().mockImplementation((query: string) => ({
    matches: false,
    media: query,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  })) as unknown as typeof window.matchMedia;
  invoke.mockReset();
  invoke.mockImplementation((cmd: string) => {
    const commands: Record<string, unknown> = {
      get_install_state: { step: "gpu", status: "done", progress_pct: 100, message: "Terminé." },
      get_account: { email: "camille@exemple.fr", status: "connected" },
      get_classifications: current,
      get_style_analysis_state: { status: "done" },
      get_telemetry_setting: false,
      run_sync: {
        new_count: 0,
        history_id: "1",
        resynced_30d: false,
        account_status: "connected",
      },
    };
    return cmd in commands ? Promise.resolve(commands[cmd]) : Promise.reject(NOT_IMPLEMENTED);
  });
});

async function mountDashboard() {
  vi.resetModules();
  const { default: App } = await import("./App");
  const view = render(<App />);
  await screen.findByRole("heading", { level: 1, name: "Tableau de bord" });
  await screen.findByRole("listbox");
  return view;
}

const nav = () => screen.getByRole("navigation", { name: "Navigation principale" });
const listToggle = () =>
  screen.getByRole("button", { name: /^(Masquer|Afficher) la liste$/ }) as HTMLButtonElement;

describe("AC-076 — jamais de carte vide (compléments QA)", () => {
  it("quitter le tableau de bord puis y revenir : liste affichée, bascule désactivée, rien de mémorisé", async () => {
    await mountDashboard();
    fireEvent.click(screen.getAllByRole("option")[0]!);
    fireEvent.click(listToggle());
    expect(screen.queryByRole("listbox")).toBeNull();

    fireEvent.click(within(nav()).getByRole("button", { name: "Réglages" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Réglages" })).toBeVisible();
    fireEvent.click(within(nav()).getByRole("button", { name: "Tableau de bord" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Tableau de bord" })).toBeVisible();

    expect(await screen.findByRole("listbox")).toBeVisible();
    expect(listToggle()).toBeDisabled();
    expect(listToggle()).toHaveAccessibleName("Masquer la liste");
    expect(screen.getByLabelText("Panneau de lecture")).toHaveTextContent("Choisissez un mail");
    expect(Object.keys(window.localStorage).filter((k) => k !== "locamail-apparence")).toEqual([]);
  });

  it("le mail choisi disparaît après « Actualiser » liste masquée : la liste revient, pas de panneau sans mail", async () => {
    await mountDashboard();
    const options = screen.getAllByRole("option");
    // Premier mail de « À traiter » : « Objet u2 » (urgent, trié avant u1).
    fireEvent.click(options[0]!);
    const pane = screen.getByLabelText("Panneau de lecture");
    expect(within(pane).getByRole("heading", { level: 2 })).toHaveTextContent("Objet u2");
    fireEvent.click(listToggle());
    expect(screen.queryByRole("listbox")).toBeNull();

    // Au prochain tri, le mail n'existe plus (déplacé ou supprimé côté Gmail).
    current = MAILS.filter((m) => m.gmail_id !== "u2");
    fireEvent.click(screen.getByRole("button", { name: "Actualiser" }));

    await waitFor(() => expect(invoke).toHaveBeenCalledWith("run_sync"));
    expect(await screen.findByRole("listbox")).toBeVisible();
    expect(screen.queryByText("Objet u2")).toBeNull();
    expect(listToggle()).toBeDisabled();
    expect(listToggle()).toHaveAccessibleName("Masquer la liste");
    expect(screen.getByLabelText("Panneau de lecture")).toHaveTextContent("Choisissez un mail");
  });
});
