import { render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { CategorySelect } from "./dashboard/CategorySelect";

/**
 * Render-truth (code-quality.md ; revue M1, re-review constat N-01).
 *
 * `Rules` (règles NL, REQ-024) et `CategorySelect` (correction en un clic,
 * REQ-019) partagent désormais une unique source (`MODEL_CATEGORIES`,
 * `@/lib/categories`). Ce test ne relit pas cette source — il monte les deux
 * composants réels et compare, par rôle, ce qu'ils affichent effectivement :
 * la preuve qu'ils restent synchronisés est que ce test casse si l'un des
 * deux composants redéclarait un jour une liste locale divergente, pas que
 * le module `@/lib/categories` existe.
 */
vi.mock("@/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/ipc")>()),
  getRules: vi.fn(),
  setRule: vi.fn(),
  deleteRule: vi.fn(),
}));

const ipc = await import("@/ipc");
const { default: Rules } = await import("./Rules");
const m = vi.mocked(ipc);

describe("Rules et CategorySelect — mêmes 6 catégories modèle (revue M1, constat N-01)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    m.getRules.mockResolvedValue([]);
  });

  it("affichent exactement les mêmes catégories, dans le même ordre", async () => {
    const { unmount: unmountRules } = render(<Rules />);
    const rulesLabels = (await screen.findAllByRole("region")).map((region) =>
      region.getAttribute("aria-label"),
    );
    unmountRules();

    render(<CategorySelect value="autre" label="Changer la catégorie" onChange={vi.fn()} />);
    const select = screen.getByRole("combobox", { name: "Changer la catégorie" });
    const selectLabels = within(select)
      .getAllByRole("option")
      .map((option) => option.textContent?.replace(/^→ /, ""));

    expect(rulesLabels).toHaveLength(6);
    expect(selectLabels).toEqual(rulesLabels);
  });
});
