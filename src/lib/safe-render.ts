/**
 * Rendu sûr des sorties du modèle et des champs de mail (REQ-030, volet UI).
 *
 * Tout est traité comme du texte brut : React échappe le contenu des nœuds
 * texte, et ce module garantit en plus qu'aucun lien n'est jamais rendu
 * cliquable (les URL, y compris `javascript:` ou `data:`, restent du texte).
 * Aucun HTML n'est interprété ; `dangerouslySetInnerHTML` est interdit. (security-basics-exception: D-014 (useRetrieval, not eval): comment only)
 */

export type PlainSegment = { kind: "text"; value: string } | { kind: "link"; value: string };

/** Caractères de contrôle (hors \t \n) et marques bidi utilisées pour le spoofing. */
// eslint-disable-next-line no-control-regex
const UNSAFE_CHARS = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F‎‏‪-‮⁦-⁩]/g;

/** Schémas d'URL repérés pour être affichés comme liens neutralisés. */
const LINK_PATTERN =
  /\b(?:(?:https?|ftp|javascript|data|vbscript|file|mailto):[^\s<>"']+|www\.[^\s<>"']+)/gi;

/** Normalise une valeur quelconque en texte brut affichable. */
export function toPlainText(value: unknown): string {
  if (value === null || value === undefined) return "";
  return String(value).replace(UNSAFE_CHARS, "");
}

/**
 * Découpe un texte en segments « texte » et « lien neutralisé ». Les segments
 * `link` doivent être rendus comme texte non interactif (jamais `<a>`).
 */
export function splitPlainText(value: unknown): PlainSegment[] {
  const text = toPlainText(value);
  const segments: PlainSegment[] = [];
  let last = 0;
  for (const match of text.matchAll(LINK_PATTERN)) {
    const start = match.index ?? 0;
    if (start > last) segments.push({ kind: "text", value: text.slice(last, start) });
    segments.push({ kind: "link", value: match[0] });
    last = start + match[0].length;
  }
  if (last < text.length) segments.push({ kind: "text", value: text.slice(last) });
  return segments;
}
