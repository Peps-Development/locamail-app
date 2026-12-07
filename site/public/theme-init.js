/*
 * Thème jour / nuit, appliqué AVANT le premier rendu (aucun flash de mauvais
 * thème). Script classique, synchrone, même origine : autorisé par la CSP
 * `script-src 'self'` (aucun script inline). Préférence stockée localement
 * dans le navigateur (localStorage) uniquement si le visiteur choisit
 * explicitement Jour ou Nuit ; sinon le site suit le réglage du système.
 * Ce n'est pas un cookie et rien n'est transmis.
 */
(function () {
  try {
    var choix = window.localStorage.getItem("locamail-theme");
    var nuit =
      choix === "dark" ||
      (choix !== "light" && window.matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.classList.toggle("dark", nuit);
  } catch (e) {
    /* Stockage indisponible : on laisse le thème par défaut (jour). */
  }
})();
