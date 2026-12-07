import { describe, expect, it } from "vitest";
import { formatRelativeDate } from "./relativeDate";

describe("formatRelativeDate (REQ-049, UX R3)", () => {
  const now = new Date("2026-10-22T14:00:00Z");

  it("affiche l'heure si c'est aujourd'hui", () => {
    expect(formatRelativeDate("2026-10-22T08:00:00Z", now)).toMatch(/^\d{2}:\d{2}$/);
  });

  it("affiche « hier » pour la veille", () => {
    expect(formatRelativeDate("2026-10-21T08:00:00Z", now)).toBe("hier");
  });

  it("affiche un jour abrégé sous 7 jours", () => {
    expect(formatRelativeDate("2026-10-18T08:00:00Z", now)).not.toBe("hier");
    expect(formatRelativeDate("2026-10-18T08:00:00Z", now).length).toBeGreaterThan(0);
  });

  it("affiche une date courte au-delà de 7 jours", () => {
    expect(formatRelativeDate("2026-09-01T08:00:00Z", now)).toMatch(/\d/);
  });

  it("renvoie la valeur brute si la date est invalide", () => {
    expect(formatRelativeDate("pas-une-date", now)).toBe("pas-une-date");
  });
});
