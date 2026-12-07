/*
 * Apparence appliquée AVANT le premier rendu (REQ-052, REQ-053, D-018) : pas
 * de flash de mauvais thème au lancement. Script externe (CSP
 * `script-src 'self'`), chargé de façon synchrone dans <head>. Même clé et
 * même logique que `src/lib/theme.ts` : un choix valide (peps / clair /
 * sombre) est celui mémorisé par Réglages ; sans choix (ou « auto » hérité, ou
 * valeur inconnue) prefers-color-scheme est lu une seule fois, le résultat
 * (clair ou sombre) est mémorisé et macOS n'est plus suivi.
 */
(function () {
  var KEY = "locamail-apparence";
  var choice = null;
  try {
    var stored = window.localStorage.getItem(KEY);
    if (stored === "peps" || stored === "clair" || stored === "sombre") choice = stored;
  } catch (e) {
    /* stockage indisponible : on se règle sur macOS pour cette séance */
  }
  if (choice === null) {
    var systemDark =
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches;
    choice = systemDark ? "sombre" : "clair";
    try {
      window.localStorage.setItem(KEY, choice);
    } catch (e) {
      /* non mémorisé : même calcul au lancement suivant */
    }
  }
  var root = document.documentElement;
  root.classList.toggle("dark", choice === "sombre");
  root.classList.toggle("peps", choice === "peps");
  root.setAttribute("data-apparence", choice);
})();
