import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { renderPolicy } from "@/privacy/renderPolicy";

function renderMd(markdown: string) {
  return render(<div>{renderPolicy(markdown)}</div>);
}

describe("renderPolicy — sous-ensemble Markdown de PRIVACY.md (LOT-V2-16)", () => {
  it("rend titres, listes, gras et code", () => {
    renderMd("# Titre\n\n## Section\n\n- **un** point\n- `code`");
    expect(screen.getByRole("heading", { level: 1, name: "Titre" })).toBeVisible();
    expect(screen.getByRole("heading", { level: 2, name: "Section" })).toBeVisible();
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    expect(screen.getByText("un").tagName).toBe("STRONG");
    expect(screen.getByText("code").tagName).toBe("CODE");
  });

  it("rend un tableau avec en-têtes de colonne", () => {
    renderMd("| A | B |\n|---|---|\n| 1 | **2** |");
    expect(screen.getAllByRole("columnheader").map((th) => th.textContent)).toEqual(["A", "B"]);
    expect(screen.getAllByRole("cell")).toHaveLength(2);
  });

  it("n'émet de lien que pour une cible https:", () => {
    renderMd("[ok](https://exemple.fr) et [non](javascript:alert(1)) et [http](http://exemple.fr)");
    const liens = screen.getAllByRole("link");
    expect(liens).toHaveLength(1);
    expect(liens[0]).toHaveAttribute("href", "https://exemple.fr");
    expect(screen.getByText(/non/)).toBeVisible();
  });

  it("n'interprète jamais de HTML brut", () => {
    const { container } = renderMd('<img src="x" onerror="alert(1)"> texte');
    expect(container.querySelector("img")).toBeNull();
    expect(container).toHaveTextContent('<img src="x" onerror="alert(1)"> texte');
  });
});
