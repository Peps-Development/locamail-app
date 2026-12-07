import type { ReactNode } from "react";

/**
 * Rendu de `PRIVACY.md` (LOT-V2-16, REQ-045) en éléments React.
 *
 * `PRIVACY.md` (racine du dépôt) est la source unique de la politique : la page
 * `/confidentialite` l'importe au build (`?raw`) au lieu d'en recopier le
 * texte, pour qu'aucune divergence ne soit possible entre le dépôt et le site.
 *
 * Sous-ensemble Markdown volontairement réduit — exactement ce que la
 * politique utilise : titres `#`/`##`, paragraphes, listes `- `, tableaux,
 * `**gras**`, `` `code` `` et liens `[texte](https://…)`. Jamais de HTML brut
 * ni de `dangerouslySetInnerHTML` ; un lien dont la cible n'est pas `https:` (security-basics-exception: D-014 (useRetrieval, not eval): comment only)
 * est rendu en texte simple.
 */

const INLINE_TOKEN = /(\*\*[^*]+\*\*|`[^`]+`|\[[^\]]+\]\([^)\s]+\))/g;
const LINK = /^\[([^\]]+)\]\(([^)\s]+)\)$/;

export function renderInline(text: string): ReactNode[] {
  return text
    .split(INLINE_TOKEN)
    .filter((part) => part !== "")
    .map((part, i) => {
      if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
        return (
          <strong key={i} className="font-semibold text-foreground">
            {renderInline(part.slice(2, -2))}
          </strong>
        );
      }
      if (part.startsWith("`") && part.endsWith("`") && part.length > 2) {
        return <code key={i}>{part.slice(1, -1)}</code>;
      }
      const link = LINK.exec(part);
      if (link) {
        const [, label, href] = link;
        if (!href.startsWith("https://")) {
          return label;
        }
        return (
          <a key={i} href={href} target="_blank" rel="noopener noreferrer" className="underline underline-offset-4">
            {label}
          </a>
        );
      }
      return part;
    });
}

function splitRow(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((cell) => cell.trim());
}

function isTableSeparator(line: string): boolean {
  return /^\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)*\|?$/.test(line.trim());
}

function renderTable(lines: string[], key: number): ReactNode {
  const [head, , ...body] = lines;
  return (
    <div key={key} className="overflow-x-auto">
      <table className="w-full border-collapse text-left text-sm">
        <thead>
          <tr>
            {splitRow(head).map((cell, i) => (
              <th key={i} scope="col" className="border-b border-border px-3 py-2 font-medium text-foreground">
                {renderInline(cell)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {body.map((row, r) => (
            <tr key={r}>
              {splitRow(row).map((cell, i) => (
                <td key={i} className="border-b border-border px-3 py-2 align-top text-muted-foreground">
                  {renderInline(cell)}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** Découpe le document en blocs (séparés par des lignes vides) et rend chacun. */
export function renderPolicy(markdown: string): ReactNode[] {
  const blocks = markdown.replace(/\r\n/g, "\n").trim().split(/\n{2,}/);
  return blocks.map((block, key) => {
    const lines = block.split("\n");
    const first = lines[0];
    if (first.startsWith("# ")) {
      return (
        <h1 key={key} className="font-display text-4xl">
          {renderInline(first.slice(2))}
        </h1>
      );
    }
    if (first.startsWith("## ")) {
      return (
        <h2 key={key} className="pt-4 font-display text-xl">
          {renderInline(first.slice(3))}
        </h2>
      );
    }
    if (lines.every((line) => line.startsWith("- "))) {
      return (
        <ul key={key} className="list-disc space-y-2 pl-5 text-muted-foreground">
          {lines.map((line, i) => (
            <li key={i}>{renderInline(line.slice(2))}</li>
          ))}
        </ul>
      );
    }
    if (lines.length >= 2 && first.trim().startsWith("|") && isTableSeparator(lines[1])) {
      return renderTable(lines, key);
    }
    return (
      <p key={key} className="text-muted-foreground">
        {renderInline(lines.join(" "))}
      </p>
    );
  });
}
