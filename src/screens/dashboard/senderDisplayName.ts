/**
 * Nom affiché de l'expéditeur sur la ligne courte (recette LOT-V2-24) :
 * « Emilie Martin <martin@x.fr> » → « Emilie Martin ». L'adresse complète
 * reste dans l'infobulle et dans le panneau de lecture.
 */
export function senderDisplayName(sender: string): string {
  const match = /^\s*"?([^"<]*?)"?\s*<[^>]*>\s*$/.exec(sender);
  const name = match?.[1]?.trim();
  return name ? name : sender;
}

/**
 * Adresse seule d'un expéditeur « Nom <adresse> » ; `null` quand l'expéditeur
 * n'est déjà qu'une adresse ou un texte libre (rien à ajouter au nom affiché).
 */
export function senderAddress(sender: string): string | null {
  const match = /<([^>]*)>\s*$/.exec(sender);
  const address = match?.[1]?.trim();
  return address && senderDisplayName(sender) !== sender ? address : null;
}
