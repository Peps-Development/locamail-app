import type { Config } from "tailwindcss";
import animate from "tailwindcss-animate";

// Tokens OKLCH — cf. `.claude/rules/design-system.md` (Rule 1 & 2) et `site/DESIGN.md`.
// Identité « Courrier fait maison » (refonte 2026-12) : palette papier / encre /
// rouge timbre, version jour et nuit — voir site/DESIGN.md.
// AUCUNE valeur hex/HSL ici — tout passe par les variables CSS OKLCH de src/index.css.
/**
 * Couleur depuis une variable CSS OKLCH, compatible avec les modificateurs
 * d'opacité Tailwind (`border-foreground/15`). Sans ce passage par
 * `color-mix`, Tailwind 3 ignore l'opacité d'une valeur `var(--x)` en silence.
 */
const c = (name: string) => `color-mix(in oklch, var(--${name}) calc(<alpha-value> * 100%), transparent)`;

export default {
  darkMode: ["class"],
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    container: {
      center: true,
      padding: { DEFAULT: "1.25rem", sm: "1.5rem", lg: "2rem" },
      screens: {
        "2xl": "1240px",
      },
    },
    extend: {
      fontFamily: {
        // Text — Atkinson Hyperlegible Next (Braille Institute) : conçue pour
        // la lisibilité des publics malvoyants — cohérent avec une cible non
        // technique. Self-hébergée via @fontsource (aucune police distante).
        sans: ["Atkinson Hyperlegible Next", "ui-sans-serif", "sans-serif"],
        // Display — Fraunces (variable : opsz, SOFT, WONK) : titres, chiffres
        // d'étapes, signature. Jamais en corps de texte.
        display: ["Fraunces Variable", "Georgia", "serif"],
      },
      colors: {
        // Chaque variable CSS (src/index.css) contient DEJA une fonction oklch()
        // complète (cf. design-system.md Rule 1) — pas de wrapping / alpha-trick
        // supplémentaire ici, pour rester à l'identique de la convention de la règle.
        border: c("border"),
        input: c("input"),
        ring: c("ring"),
        background: c("background"),
        foreground: c("foreground"),
        primary: {
          DEFAULT: c("primary"),
          hover: c("primary-hover"),
          foreground: c("primary-foreground"),
          ink: c("primary-ink"),
          soft: c("primary-soft"),
        },
        tray: {
          act: c("tray-act"),
          keep: c("tray-keep"),
          read: c("tray-read"),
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
        },
      },
      boxShadow: {
        // Élévation douce, teintée encre (tokens dans src/index.css).
        xs: "var(--shadow-xs)",
        card: "var(--shadow-card)",
        lift: "var(--shadow-lift)",
      },
      borderRadius: {
        lg: c("radius"),
        md: "calc(var(--radius) - 2px)",
        sm: "calc(var(--radius) - 4px)",
      },
    },
  },
  plugins: [animate],
} satisfies Config;
