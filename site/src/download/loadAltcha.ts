/**
 * Chargement à la demande du widget ALTCHA (LOT-34, D-032) — jamais au rendu
 * de la page : le code du widget et son worker de calcul ne sont téléchargés
 * qu'au clic sur « Télécharger ».
 *
 * `altcha/external` est la variante sans worker embarqué (donc sans `blob:`) :
 * le worker SHA est servi par le site lui-même (fichier `.js` de même origine,
 * via `?worker` de Vite), si bien que la politique de sécurité du contenu
 * reste `script-src 'self'` et `worker-src 'self'` (voir `public/.htaccess`).
 */

let pending: Promise<void> | undefined;

export function loadAltcha(): Promise<void> {
  pending ??= (async () => {
    await import("altcha/external");
    const { default: ShaWorker } = await import("altcha/workers/sha?worker");
    globalThis.$altcha.algorithms.set("SHA-256", () => new ShaWorker());
  })().catch((error: unknown) => {
    pending = undefined; // un nouvel essai au clic suivant
    throw error;
  });
  return pending;
}
