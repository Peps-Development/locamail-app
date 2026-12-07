import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { ThemeToggle } from "@/theme/ThemeToggle";
import { THEME_STORAGE_KEY } from "@/theme/useTheme";

afterEach(() => {
  window.localStorage.clear();
  document.documentElement.classList.remove("dark");
});

describe("Sélecteur Jour / Nuit / Auto", () => {
  it("propose trois choix lisibles, « Auto » actif par défaut (suit l'appareil)", () => {
    render(<ThemeToggle />);
    expect(screen.getByRole("group", { name: "Apparence du site" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Auto" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Jour" })).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByRole("button", { name: "Nuit" })).toHaveAttribute("aria-pressed", "false");
  });

  it("« Nuit » applique le thème sombre et mémorise le choix localement", () => {
    render(<ThemeToggle />);
    fireEvent.click(screen.getByRole("button", { name: "Nuit" }));
    expect(document.documentElement).toHaveClass("dark");
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe("dark");
    expect(screen.getByRole("button", { name: "Nuit" })).toHaveAttribute("aria-pressed", "true");
  });

  it("« Auto » efface le choix mémorisé", () => {
    render(<ThemeToggle />);
    fireEvent.click(screen.getByRole("button", { name: "Jour" }));
    expect(document.documentElement).not.toHaveClass("dark");
    fireEvent.click(screen.getByRole("button", { name: "Auto" }));
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBeNull();
  });
});
