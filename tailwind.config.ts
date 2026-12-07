import type { Config } from "tailwindcss";
import animate from "tailwindcss-animate";

// Jetons OKLCH — identité « Courrier fait maison » (refonte LOT-26), reprise du
// site : cf. `.claude/rules/design-system.md` (Rule 1 & 2), `DESIGN.md` et
// `outputs/5-design/design-system.md`.
// AUCUNE valeur hex/HSL ici — tout passe par les variables CSS OKLCH de src/index.css.

/**
 * Couleur depuis une variable CSS OKLCH, compatible avec les modificateurs
 * d'opacité Tailwind (`border-foreground/25`). Sans ce passage par
 * `color-mix`, Tailwind 3 ignore l'opacité d'une valeur `var(--x)` en silence.
 */
const c = (name: string) =>
  `color-mix(in oklch, var(--${name}) calc(<alpha-value> * 100%), transparent)`;

export default {
  darkMode: ["class"],
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      fontFamily: {
        // Texte : Atkinson Hyperlegible Next (lisibilité), embarquée localement.
        sans: ["Atkinson Hyperlegible Next", "ui-sans-serif", "sans-serif"],
        // Titres : Fraunces (variable : opsz, SOFT, WONK), jamais en corps de texte.
        display: ["Fraunces Variable", "Georgia", "serif"],
      },
      colors: {
        border: c("border"),
        input: c("input"),
        ring: c("ring"),
        background: c("background"),
        foreground: c("foreground"),
        overlay: c("overlay"),
        primary: {
          DEFAULT: c("primary"),
          hover: c("primary-hover"),
          foreground: c("primary-foreground"),
          ink: c("primary-ink"),
          soft: c("primary-soft"),
        },
        // Action principale (LOT-28) : = --primary en Clair/Sombre, orange en Peps.
        action: {
          DEFAULT: c("action"),
          hover: c("action-hover"),
          foreground: c("action-foreground"),
        },
        tray: {
          act: c("tray-act"),
          "act-active": c("tray-act-active"),
          keep: c("tray-keep"),
          read: c("tray-read"),
        },
        // Jetons de rôle du LOT-29 (D-019) : = jeton existant en Clair/Sombre,
        // reprise du site en Peps (cf. src/index.css).
        sidebar: {
          DEFAULT: c("sidebar"),
          foreground: c("sidebar-foreground"),
          muted: c("sidebar-muted"),
          border: c("sidebar-border"),
          hover: c("sidebar-hover"),
          active: c("sidebar-active"),
          "active-foreground": c("sidebar-active-foreground"),
          check: c("sidebar-check"),
          "check-active": c("sidebar-check-active"),
          accent: c("sidebar-accent"),
          ring: c("sidebar-ring"),
        },
        selected: {
          DEFAULT: c("selected"),
          edge: c("selected-edge"),
        },
        hover: c("hover"),
        line: c("line"),
        badge: c("badge-border"),
        "section-title": c("section-title"),
        ia: {
          DEFAULT: c("ia-surface"),
          foreground: c("ia-surface-foreground"),
          label: c("ia-surface-label"),
        },
        draft: {
          edge: c("draft-edge"),
          label: c("draft-label"),
        },
        inkband: {
          DEFAULT: c("ink-band"),
          foreground: c("ink-band-foreground"),
          muted: c("ink-band-muted"),
          accent: c("ink-band-accent"),
        },
        secondary: {
          DEFAULT: c("secondary"),
          foreground: c("secondary-foreground"),
        },
        destructive: {
          DEFAULT: c("destructive"),
          foreground: c("destructive-foreground"),
        },
        danger: {
          DEFAULT: c("danger"),
          foreground: c("danger-foreground"),
        },
        success: {
          DEFAULT: c("success"),
          foreground: c("success-foreground"),
          muted: c("success-muted"),
        },
        muted: {
          DEFAULT: c("muted"),
          foreground: c("muted-foreground"),
        },
        accent: {
          DEFAULT: c("accent"),
          foreground: c("accent-foreground"),
        },
        popover: {
          DEFAULT: c("popover"),
          foreground: c("popover-foreground"),
        },
        card: {
          DEFAULT: c("card"),
          foreground: c("card-foreground"),
          edge: c("card-edge"),
        },
      },
      boxShadow: {
        // Élévation douce, teintée encre (jetons dans src/index.css).
        xs: "var(--shadow-xs)",
        card: "var(--shadow-card)",
        lift: "var(--shadow-lift)",
      },
      borderRadius: {
        lg: "var(--radius)",
        md: "calc(var(--radius) - 2px)",
        sm: "calc(var(--radius) - 4px)",
      },
      keyframes: {
        "fade-in": { from: { opacity: "0" }, to: { opacity: "1" } },
        pulse: { "50%": { opacity: "0.55" } },
      },
      animation: {
        "fade-in": "fade-in 0.15s ease",
        pulse: "pulse 1.6s ease-in-out infinite",
      },
    },
  },
  plugins: [animate],
} satisfies Config;
