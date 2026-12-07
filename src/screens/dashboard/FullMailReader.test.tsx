import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({
  getFullMessageBody: vi.fn(),
}));

vi.mock("@/ipc", () => ({
  ...ipc,
  isAppError: (e: unknown) => typeof e === "object" && e !== null && "kind" in e,
  errorMessage: (e: unknown) => (e as { message?: string }).message ?? "Erreur",
}));

const { FullMailReader } = await import("./FullMailReader");

/**
 * LOT-V2-23 (REQ-050, REQ-030) : « Lire le mail complet » — rendu sûr
 * (render-truth, AC-V2-105) et mémoire seule (AC-V2-106, volet UI ; l'invariant
 * schéma lui-même est vérifié côté backend LOT-V2-08 + audit LOT-V2-19).
 */
describe("FullMailReader", () => {
  const setItemSpy = vi.spyOn(Storage.prototype, "setItem");

  beforeEach(() => {
    vi.clearAllMocks();
    setItemSpy.mockClear();
  });

  afterEach(() => {
    setItemSpy.mockReset();
  });

  it("replié par défaut ; au clic, appelle getFullMessageBody(gmailId) et affiche le corps en texte brut sûr", async () => {
    ipc.getFullMessageBody.mockResolvedValue(
      'Bonjour,\n<a href="javascript:alert(1)">cliquez ici</a>\nVoir http://pieges.example/traqueur.gif\nCordialement',
    );
    render(<FullMailReader gmailId="g1" />);

    const trigger = screen.getByRole("button", { name: "Lire le mail complet" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("group")).toBeNull();

    fireEvent.click(trigger);
    expect(ipc.getFullMessageBody).toHaveBeenCalledTimes(1);
    expect(ipc.getFullMessageBody).toHaveBeenCalledWith("g1");
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("button", { name: "Masquer le mail complet" })).toBe(trigger);

    const zone = await screen.findByRole("group", { name: "Mail complet (texte brut)" });

    // Texte brut affiché...
    expect(zone).toHaveTextContent("Bonjour,");
    expect(zone).toHaveTextContent("Cordialement");
    // ...y compris la balise piégée, rendue comme simple texte (jamais interprétée).
    expect(zone).toHaveTextContent('<a href="javascript:alert(1)">cliquez ici</a>');

    // Aucun lien cliquable ni ressource distante dans le DOM (REQ-030, AC-V2-105).
    expect(screen.queryByRole("link")).toBeNull();
    expect(screen.queryByRole("img")).toBeNull();
    expect(document.querySelector("a[href]")).toBeNull();
    expect(document.querySelector("img[src]")).toBeNull();
    expect(document.querySelector("[dangerouslysetinnerhtml]")).toBeNull();

    // L'URL piégée reste affichée comme texte neutralisé, pas un `<a>`.
    expect(screen.getByText("http://pieges.example/traqueur.gif")).toBeInTheDocument();
  });

  it("état de chargement affiché pendant l'appel (aucune promesse non gérée)", async () => {
    let resolve!: (v: string) => void;
    ipc.getFullMessageBody.mockImplementationOnce(() => new Promise((r) => (resolve = r)));
    render(<FullMailReader gmailId="g1" />);

    fireEvent.click(screen.getByRole("button", { name: "Lire le mail complet" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Chargement…");

    await waitFor(() => resolve("Corps arrivé."));
    expect(await screen.findByText("Corps arrivé.")).toBeInTheDocument();
  });

  it("état d'erreur typée affiché, avec un bouton « Réessayer » qui relance l'appel", async () => {
    ipc.getFullMessageBody
      .mockRejectedValueOnce({ kind: "gmail", message: "Gmail injoignable." })
      .mockResolvedValueOnce("Corps récupéré au second essai.");
    render(<FullMailReader gmailId="g1" />);

    fireEvent.click(screen.getByRole("button", { name: "Lire le mail complet" }));
    expect(await screen.findByText("Gmail injoignable.")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(await screen.findByText("Corps récupéré au second essai.")).toBeInTheDocument();
    expect(ipc.getFullMessageBody).toHaveBeenCalledTimes(2);
  });

  it("mémoire seule : au repli, le texte disparaît du DOM, n'est jamais écrit dans localStorage, et un nouveau clic relance un vrai appel (aucun cache)", async () => {
    ipc.getFullMessageBody.mockResolvedValue("Corps confidentiel du mail.");
    render(<FullMailReader gmailId="g1" />);

    fireEvent.click(screen.getByRole("button", { name: "Lire le mail complet" }));
    await screen.findByText("Corps confidentiel du mail.");
    expect(setItemSpy).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Masquer le mail complet" }));
    expect(screen.queryByText("Corps confidentiel du mail.")).toBeNull();
    expect(screen.queryByRole("group")).toBeNull();
    expect(setItemSpy).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Lire le mail complet" }));
    await screen.findByText("Corps confidentiel du mail.");
    expect(ipc.getFullMessageBody).toHaveBeenCalledTimes(2);
    expect(setItemSpy).not.toHaveBeenCalled();
  });

  it("mémoire seule : au changement de mail sélectionné, la disclosure se referme et le texte précédent disparaît", async () => {
    ipc.getFullMessageBody.mockResolvedValue("Corps du mail g1.");
    const { rerender } = render(<FullMailReader gmailId="g1" />);

    fireEvent.click(screen.getByRole("button", { name: "Lire le mail complet" }));
    await screen.findByText("Corps du mail g1.");

    rerender(<FullMailReader gmailId="g2" />);

    expect(screen.queryByText("Corps du mail g1.")).toBeNull();
    expect(screen.queryByRole("group")).toBeNull();
    expect(screen.getByRole("button", { name: "Lire le mail complet" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
  });

  /**
   * Correctif revue (constat H-01) : la version précédente ne faisait que
   * *dériver* l'affichage (`openFor === gmailId` / `snapshot.gmailId ===
   * gmailId`) sans jamais réécrire l'état sous-jacent — revenir sur un mail
   * déjà consulté (A → B → A) rouvrait donc la disclosure et réaffichait
   * son corps instantanément, sans clic ni nouvel appel IPC. Test de
   * régression direct sur ce scénario.
   */
  it("mémoire seule : revenir sur un mail déjà consulté (A → B → A) ne doit pas réafficher son corps en cache ni éviter un nouvel appel IPC (correctif revue, constat H-01)", async () => {
    ipc.getFullMessageBody.mockImplementation((id: string) =>
      Promise.resolve(id === "A" ? "Corps confidentiel du mail A." : "Corps du mail B."),
    );
    const { rerender } = render(<FullMailReader gmailId="A" />);

    fireEvent.click(screen.getByRole("button", { name: "Lire le mail complet" }));
    await screen.findByText("Corps confidentiel du mail A.");
    expect(ipc.getFullMessageBody).toHaveBeenCalledTimes(1);

    rerender(<FullMailReader gmailId="B" />);
    expect(screen.queryByText("Corps confidentiel du mail A.")).toBeNull();
    expect(screen.queryByRole("group")).toBeNull();

    // Retour sur A, sans aucun clic : la disclosure ne doit pas se rouvrir
    // seule, et le corps de A ne doit jamais réapparaître depuis un cache.
    rerender(<FullMailReader gmailId="A" />);
    expect(screen.queryByRole("group")).toBeNull();
    expect(screen.queryByText("Corps confidentiel du mail A.")).toBeNull();
    expect(screen.getByRole("button", { name: "Lire le mail complet" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    expect(ipc.getFullMessageBody).toHaveBeenCalledTimes(1); // aucun appel automatique

    // Un nouveau clic explicite relance bien un vrai appel IPC pour A.
    fireEvent.click(screen.getByRole("button", { name: "Lire le mail complet" }));
    await screen.findByText("Corps confidentiel du mail A.");
    expect(ipc.getFullMessageBody).toHaveBeenCalledTimes(2);
  });

  it("le bouton déclencheur porte aria-controls vers la zone qu'il révèle (WCAG 4.1.2)", async () => {
    ipc.getFullMessageBody.mockResolvedValue("Corps.");
    render(<FullMailReader gmailId="g1" />);

    const trigger = screen.getByRole("button", { name: "Lire le mail complet" });
    fireEvent.click(trigger);
    const zone = await screen.findByRole("group", { name: "Mail complet (texte brut)" });

    const controls = trigger.getAttribute("aria-controls");
    expect(controls).toBeTruthy();
    expect(zone.id).toBe(controls);
  });

  it("le focus reste sur le bouton déclencheur après ouverture (pas de piège de focus, WCAG 2.1.1)", async () => {
    ipc.getFullMessageBody.mockResolvedValue("Corps.");
    render(<FullMailReader gmailId="g1" />);

    const trigger = screen.getByRole("button", { name: "Lire le mail complet" });
    trigger.focus();
    fireEvent.click(trigger);
    await screen.findByText("Corps.");

    expect(document.activeElement).toBe(
      screen.getByRole("button", { name: "Masquer le mail complet" }),
    );
  });
});
