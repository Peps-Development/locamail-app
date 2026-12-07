// Polices embarquées via @fontsource (npm, empaquetées au build) — aucune
// police distante (REQ-027, CSP `font-src 'self'`). Paire nommée (DESIGN.md) :
//   Titres : Fraunces (variable, axes opsz/SOFT/WONK)
//   Texte  : Atkinson Hyperlegible Next
import "@fontsource-variable/fraunces/full.css";
import "@fontsource-variable/fraunces/full-italic.css";
import "@fontsource/atkinson-hyperlegible-next/400.css";
import "@fontsource/atkinson-hyperlegible-next/400-italic.css";
import "@fontsource/atkinson-hyperlegible-next/600.css";
import "@fontsource/atkinson-hyperlegible-next/700.css";

import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
