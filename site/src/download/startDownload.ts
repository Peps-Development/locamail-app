/**
 * Lance le téléchargement en naviguant vers l'URL de la Release GitHub : la
 * réponse de GitHub est un fichier joint, la page courante reste affichée.
 * Isolé dans son propre module pour que les tests le remplacent (jsdom
 * n'implémente pas la navigation).
 */
export function startDownload(url: string): void {
  window.location.assign(url);
}
