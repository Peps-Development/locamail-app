import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { HeroScene } from "@/components/illustrations/HeroScene";
import { THEME_STORAGE_KEY } from "@/theme/useTheme";

afterEach(() => {
  window.localStorage.clear();
  document.documentElement.classList.remove("dark");
});

describe("Astre cliquable du hero (bascule Jour ↔ Nuit)", () => {
  it("la lune rallume le jour, le soleil fait tomber la nuit, et le choix est mémorisé", () => {
    document.documentElement.classList.add("dark");
    window.localStorage.setItem(THEME_STORAGE_KEY, "dark");
    render(<HeroScene />);

    fireEvent.click(screen.getByRole("button", { name: "Passer le site en affichage jour" }));
    expect(document.documentElement).not.toHaveClass("dark");
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe("light");

    fireEvent.click(screen.getByRole("button", { name: "Passer le site en affichage nuit" }));
    expect(document.documentElement).toHaveClass("dark");
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe("dark");
  });
});
