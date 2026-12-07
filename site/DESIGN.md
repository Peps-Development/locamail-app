# DESIGN.md — locamail.fr

> Whenever you make a visual decision that isn't covered by this document, add it here before applying it. Every session starts from a more refined version of the system than the last.

Ce fichier documente le système visuel du site statique `locamail.fr`, un projet **séparé** de l'app desktop (racine du dépôt). Il applique `.claude/rules/design-system.md`.

## Identité : « Courrier fait maison »

**Promesse visuelle :** *vos mails, triés chez vous.* Le produit garde le courrier à la maison (IA locale, rien ne part). L'identité file donc la métaphore du **courrier papier** et de la **maison** : papier crème, encre bleu nuit, rouge timbre-poste.

Public visé : des personnes **pas du tout techniques**, souvent plus âgées. D'où des choix assumés : texte courant à 18 px, une police conçue pour la lisibilité, des boutons larges avec un libellé toujours écrit (jamais une icône seule) et des illustrations qui *expliquent* au lieu de décorer.

**Dérogation documentée :** la consigne LOT-V2-12 (« même langage visuel que l'app ») est remplacée par la demande explicite du porteur du projet (2026-12) d'un site « très graphique, avec une vraie identité ». La palette n'est donc plus copiée de l'app. Le ton sobre, l'accent unique et l'honnêteté du propos restent.

## Couleur — OKLCH uniquement (Rule 1)

Toutes les valeurs vivent dans `src/index.css` (`:root` = Jour, `.dark` = Nuit).

| Rôle | Jour | Nuit | Notes |
|---|---|---|---|
| `--background` (papier / nuit) | `oklch(0.968 0.016 82)` | `oklch(0.2 0.035 264)` | |
| `--foreground` (encre) | `oklch(0.25 0.045 262)` | `oklch(0.95 0.015 85)` | 14,6:1 / 15,7:1 |
| `--card` | `oklch(0.99 0.008 85)` | `oklch(0.245 0.04 264)` | |
| `--primary` (**accent unique** : rouge timbre) | `oklch(0.55 0.19 32)` | `oklch(0.73 0.15 38)` | texte du bouton : 5,2:1 / 7,3:1 |
| `--primary-ink` (accent en petit texte) | `oklch(0.49 0.17 32)` | `oklch(0.78 0.13 40)` | ≥ 5,5:1 sur papier, carte et gris |
| `--primary-soft` (sélection, halo) | `oklch(0.91 0.05 35)` | `oklch(0.33 0.07 35)` | |
| `--muted-foreground` | `oklch(0.44 0.035 262)` | `oklch(0.78 0.025 85)` | ≥ 6,3:1 partout |
| `--tray-act` / `--tray-keep` / `--tray-read` | teintes claires | teintes sombres | **teintes de catégorie** (les 3 casiers de l'app), pas des accents ; toujours doublées d'un libellé ; texte dessus ≥ 9:1 |
| `--ink-band*` (bandeau inversé) | encre, texte papier | papier, texte encre | `--ink-band-accent` : 7,1:1 / 6,4:1 |

Les contrastes sont calculés (conversion OKLCH → sRGB → luminance WCAG), pas estimés à l'œil. Tous les couples texte/fond dépassent 4,5:1 (AA).

**Seule exception au « tout OKLCH » :** les deux `<meta name="theme-color">` de `index.html` sont en hex (`#faf4e9`, `#0e1626`, conversions exactes des fonds). La prise en charge d'`oklch()` dans cette balise n'est pas garantie sur tous les navigateurs mobiles, et ce n'est pas du CSS. Le favicon inline reste en `oklch()`.

## Typographie — paire nommée (Rule 2)

| Rôle | Police | Pourquoi | Source |
|---|---|---|---|
| Display (titres) | **Fraunces Variable** (axes `opsz`, `SOFT`, `WONK`) | serif chaleureuse, « faite main » ; l'italique `WONK` sert de signature | `@fontsource-variable/fraunces` (full + full-italic) |
| Text (tout le reste) | **Atkinson Hyperlegible Next** (400, 400 italique, 600, 700) | dessinée par le Braille Institute pour distinguer les caractères ambigus (l/I/1, O/0) : idéale pour un public peu technique et âgé | `@fontsource/atkinson-hyperlegible-next` |

Polices **auto-hébergées** (bundlées au build, aucune requête tierce). Pas de police mono : le site n'affiche pas de code.

- Corps : `1.125rem` (18 px), interligne 1,6 ; lignes ≤ ~75 caractères (`max-w-xl` à `max-w-3xl`).
- Titres : Fraunces `SOFT 60`, `text-wrap: balance`. La fin de phrase en italique colorée (`.display-italic`, `SOFT 100`, `WONK 1`, `--primary-ink`) est **le** geste typographique de la marque. Sur le bandeau inversé, elle hérite de la couleur du texte (contraste).

## Motifs graphiques (tous en CSS ou SVG inline, aucune image distante)

| Motif | Classe / composant | Usage |
|---|---|---|
| Timbre dentelé | `.stamp-edge` (masque : trous dans la marge seulement) + `.stamp` sur le parent (contour fin + ombre douce qui suivent les dents) | **droit, jamais incliné** : lettre d'engagements, ticket de téléchargement, 404 |
| Papier à lettre ligné | `.letter-paper` | **uniquement** le brouillon de la démo (son interligne `2.15rem` tombe sur les lignes ; ailleurs le texte chevauchait les lignes) |
| Grain de papier | `.paper-grain` (2 halos radiaux de la palette, à 55 %) | fond des heros. Ce n'est **pas** un dégradé violet-bleu ni rose-orange (Rule 3.5) |
| Illustrations | `src/components/illustrations/*` | maison + Mac + 3 casiers (hero), schéma nuage contre maison, mini-scènes des 3 étapes. Les couleurs passent par les classes `.ill-*`, donc les illustrations changent avec le thème (soleil ↔ lune et étoiles, fenêtre allumée la nuit) |
| Logo | `src/components/Logo.tsx` | timbre rouge + maison-enveloppe ; mot-symbole « Loca*Mail* » |

## Sobriété — passe « professionnelle » (2026-12-04)

Le porteur aime l'identité mais la jugeait « pas assez professionnelle ». Passe de retenue fondée sur des sources vérifiées : Stanford Web Credibility Guidelines (identité réelle, contact, retenue, zéro erreur), NN/g (*Principles of Visual Design* : peu de tailles ; *Tone of Voice* : sur un sujet sensible, la confiance pèse bien plus que la familiarité ; *Animation* : « unobtrusive, brief, and subtle »), Tuch et al. 2012 / Google Research (sites simples et familiers jugés plus beaux en 50 ms), Service-Public F37351 (mentions légales).

| Avant | Maintenant | Pourquoi |
|---|---|---|
| Ombres dures décalées (13 occurrences), bordures d'encre 2 px partout | **Élévation douce** : `shadow-xs` (boutons, pastilles), `shadow-card` (cartes), `shadow-lift` (démo, lettre, ticket, bloc final) — tokens `--shadow-*` teintés encre, renforcés en Nuit ; bordures 1 px `border-border` | l'effet « découpé » faisait jouet |
| 8 rayons différents (`[1.25rem]`…`[2rem]`) | **3 rayons** : `rounded-xl` (boutons, 12 px), `rounded-2xl` (blocs internes, 16 px), `rounded-3xl` (grandes cartes, 24 px) ; `rounded-full` pour pastilles et puces | cohérence |
| Badges en pointillés penchés, timbres et lettre inclinés | rien n'est incliné ; badge = pastille pleine 1 px | retenue |
| Sur-titres en pastille encadrée | sur-titre texte : `text-sm font-semibold uppercase tracking-[0.14em] text-primary-ink` | moins de cadres |
| Titres de section de 4 tailles | **échelle unique** : H1 hero `2.6 → 4.25rem` ; H2 `2rem → 2.6rem` (constantes `H2`/`LEAD` de `Home.tsx`) ; H3 `text-xl`/`text-2xl` ; FAQ en `font-sans` | hiérarchie lisible |
| Boutons recodés à la main dans chaque fichier | **un seul composant** : `buttonVariants` (`default` = accent plein + `hover:bg-primary-hover`, `outline` = carte + bordure) appliqué aux `<Link>` aussi | un seul style de bouton |
| Bandeau inversé crème en Nuit | `--ink-band` Nuit = nuit plus profonde (`oklch(0.165 0.03 264)`) | on ne change plus de site en défilant |
| Liseré « par avion », vagues décoratives du bloc final | supprimés | moins de motifs, plus de sens |
| Révélation 0,7 s / 24 px | 0,45 s / 10 px | discret |
| « Chère lectrice, cher lecteur », « Le tour est joué », signature « L'équipe » | lettre sans formule ; **signée du nom de l'éditeur** (`SITE_CONFIG.publisherName`) | une vraie personne derrière l'engagement |

**Transparences Tailwind :** les couleurs du thème passent par `color-mix(in oklch, var(--x) calc(<alpha-value> * 100%), transparent)` (`tailwind.config.ts`, helper `c()`). Auparavant, `border-foreground/15` & co. étaient **ignorés en silence** par Tailwind 3 (valeur `var()` non analysable).

**Confiance (Stanford #2, #5, #8) :** pied de page avec éditeur, contact écrit, version publiée (`SITE_CONFIG.appVersion`), mentions légales (`/mentions-legales`), attribution des marques Apple / Google ; contact aussi sous la FAQ. Le lien « Code source » n'apparaît **que** si `sourceRepoUrl` n'est plus le placeholder `.invalid` (jamais de lien mort) ; la FAQ dit alors « Bientôt ».

**En-tête :** navigation + un seul bouton. Le sélecteur Jour · Nuit · Auto vit dans le pied de page sur grand écran (et reste dans le menu mobile).

## Thème Jour / Nuit

- **Par défaut, le site suit le réglage de l'appareil** (`prefers-color-scheme`), comme le recommandent NN/g et web.dev.
- Le sélecteur à 3 états **Jour · Nuit · Auto** (`src/theme/ThemeToggle.tsx`, boutons `aria-pressed`, libellés écrits) est dans le pied de page à partir de `lg`, et dans le menu sur mobile.
- Un choix explicite est mémorisé en `localStorage` (`locamail-theme`). Ce n'est pas un cookie, et la valeur ne quitte jamais le navigateur. « Auto » efface la clé.
- **Pas de flash :** `public/theme-init.js` est un script synchrone même origine (la CSP interdit l'inline) qui pose la classe `dark` avant le premier rendu.

### Accent adouci et astre cliquable (2026-12-04, retour client)

- **Accent moins saturé** : le rouge timbre est devenu une terre cuite. En clair, `--primary` passe de `oklch(0.55 0.19 32)` à `oklch(0.56 0.14 38)`. En sombre, il passe de `oklch(0.73 0.15 38)` à `oklch(0.74 0.095 45)`. Les autres tokens primaires suivent. Le contraste reste conforme WCAG AA : texte blanc sur le bouton clair 4,8:1, texte marine sur le bouton sombre 7,8:1, `--primary-ink` à 5,2:1 ou plus sur tous les fonds clairs.
- **Bascule Jour ↔ Nuit dans le hero** : l'astre de `HeroScene` est un vrai `<button>` placé par-dessus le SVG, qui reste décoratif. Le bouton a un `aria-label` explicite.
  - Au survol, l'astre grossit et pivote.
  - Au clic, la page change de thème par un dévoilement circulaire depuis l'astre (View Transitions API). Le nouvel astre se lève en tournant.
  - Si le navigateur ne prend pas en charge l'API ou si le visiteur réduit les animations, le changement est immédiat.
  - Le sélecteur Jour/Nuit/Auto reste dans le pied de page et le menu mobile.
- **État partagé** : `useTheme` utilise un store module et `useSyncExternalStore`, pour que les trois commandes restent synchronisées.

## Mouvement

Animations douces et utiles : enveloppes qui volent vers les casiers, étoiles, carte qui flotte, brouillon qui s'écrit, apparitions au défilement. **Tout est coupé** sous `prefers-reduced-motion: reduce` (technique W3C C39) : enveloppes masquées, brouillon affiché d'un coup, contenu visible sans transition.

## Accessibilité (visé : WCAG 2.2 AA)

- Cibles ≥ 44 px (`min-h-11`) pour les contrôles principaux, au-delà du minimum 24 px du critère 2.5.8.
- `scroll-padding-top: 6rem` : une ancre ou un élément focalisé n'est jamais caché sous l'en-tête collant (2.4.11).
- Focus visible 3 px (`--ring`). Interactions uniquement au bouton : **aucun `<input>`** (REQ-042). Les FAQ utilisent `<details>`/`<summary>` natifs.
- Illustrations en `aria-hidden` : le texte voisin porte toute l'information.

## Anti-patterns (Rule 3) — décisions

| Anti-pattern | Décision |
|---|---|
| Hero centré + 2 CTA empilés sur dégradé | hero **asymétrique** (texte à gauche, scène à droite), CTA côte à côte, fond papier |
| Bento de 3 cartes identiques | étapes numérotées avec illustrations différentes ; engagements sous forme de **lettre signée** ; comparatif en 2 schémas |
| Emoji en puces | aucun ; pastilles de coche dessinées |
| Icônes décoratives dans le hero | aucune : le hero porte une illustration narrative ; les seules icônes (flèche, coche) ont une fonction |
| Dégradés violet-bleu / rose-orange | aucun ; halos très légers tirés de la palette |
| Navigation en verre dépoli | en-tête à fond **plein** + filet 1 px |
| Ligne de « 3 gros chiffres » | aucune |
| Bulle de chat, bannière cookies | aucune (pas de cookies) |

## Composants shadcn

`src/components/ui/button.tsx` est restylé : `rounded-xl`, `font-semibold`, accent plein + `shadow-xs` en variante `default`, carte bordée en `outline`. **Tout** bouton ou lien-bouton du site passe par `buttonVariants`. La taille `lg` est pleine largeur sur mobile, avec une hauteur de 56 px. `card.tsx` n'est utilisé par aucune page (titre en `font-display` seulement).

## Vérifier

```bash
npx @google/design.md lint DESIGN.md   # optionnel (Rule 6)
npm run lint && npm test && VITE_TURNSTILE_SITE_KEY=factice npm run build
```
