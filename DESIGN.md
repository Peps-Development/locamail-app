# DESIGN.md — LocaMail (app macOS)

> *Whenever you make a visual decision that isn't covered by this document, add it here before applying it. Every session starts from a more refined version of the system than the last.*

Système visuel de l'app desktop. Identité « Courrier fait maison », la même que le site `site/` (voir `site/DESIGN.md`) et son aperçu de l'app : papier crème, encre bleu nuit, terre cuite, en clair et en sombre. Direction figée le 2026-12-06 (`outputs/4.5-art-direction/art-direction.md`, D-003, D-009). Spécification canonique : `outputs/5-design/design-system.md` ; en cas d'écart, c'est elle qui fait foi. Rendu de référence : `prototype/`.

## Couleur — OKLCH uniquement

Valeurs dans `src/index.css` (`:root` = clair, `.dark` = sombre). Un seul accent : `--primary` (terre cuite). `--accent` est le nom shadcn de la surface de survol neutre (sable), pas un accent.

| Jeton | Clair | Sombre | Rôle |
|---|---|---|---|
| `--background` | `oklch(0.968 0.016 82)` | `oklch(0.2 0.035 264)` | papier / nuit, zone de contenu |
| `--foreground` | `oklch(0.25 0.045 262)` | `oklch(0.95 0.015 85)` | encre ; « là où vous êtes » en encre pleine |
| `--card`, `--popover` | `oklch(0.99 0.008 85)` | `oklch(0.245 0.04 264)` | cartes, menus, papier du brouillon |
| `--card-foreground`, `--popover-foreground` | `oklch(0.25 0.045 262)` | `oklch(0.95 0.015 85)` | texte sur carte |
| `--primary` (accent unique) | `oklch(0.56 0.14 38)` | `oklch(0.74 0.095 45)` | bouton principal, liseré de sélection, progression |
| `--primary-foreground` | `oklch(0.99 0.006 85)` | `oklch(0.19 0.035 264)` | libellé du bouton principal |
| `--primary-hover` | `oklch(0.51 0.13 38)` | `oklch(0.79 0.09 45)` | survol du bouton principal |
| `--primary-ink` | `oklch(0.5 0.14 36)` | `oklch(0.8 0.09 45)` | accent en petit texte : EN BREF, titre du brouillon, liens |
| `--primary-soft` | `oklch(0.92 0.04 45)` | `oklch(0.32 0.045 45)` | ligne sélectionnée, sélection de texte |
| `--secondary`, `--muted`, `--accent` | `oklch(0.93 0.022 80)` | `oklch(0.28 0.042 264)` | sable : barre de titre, barre latérale, EN BREF, survol, piste |
| `--secondary-foreground`, `--accent-foreground` | `oklch(0.25 0.045 262)` | `oklch(0.95 0.015 85)` | texte sur sable |
| `--muted-foreground` | `oklch(0.44 0.035 262)` | `oklch(0.78 0.025 85)` | texte secondaire (≥ 6:1 partout) |
| `--destructive` | `oklch(0.5 0.19 27)` | `oklch(0.72 0.15 27)` | erreurs, confirmation irréversible |
| `--destructive-foreground` | `oklch(0.99 0.006 85)` | `oklch(0.19 0.035 264)` | libellé sur rouge |
| `--success` | `oklch(0.47 0.11 155)` | `oklch(0.78 0.13 155)` | bouclier, coches |
| `--success-foreground` | `oklch(0.99 0.006 85)` | `oklch(0.19 0.035 264)` | texte sur vert |
| `--success-muted` | `oklch(0.93 0.04 155)` | `oklch(0.3 0.05 155)` | bandeau de succès |
| `--border` | `oklch(0.85 0.028 78)` | `oklch(0.36 0.045 264)` | filets, lignes du papier |
| `--input` | `oklch(0.6 0.028 78)` | `oklch(0.56 0.045 264)` | contour des champs, 3:1 (écart voulu au site) |
| `--ring` | `oklch(0.5 0.14 36)` | `oklch(0.8 0.09 45)` | anneau de focus 3 px |
| `--tray-act` | `oklch(0.9 0.055 35)` | `oklch(0.35 0.06 42)` | pastille « À traiter » |
| `--tray-keep` | `oklch(0.9 0.035 262)` | `oklch(0.34 0.055 262)` | pastille « À garder » |
| `--tray-read` | `oklch(0.92 0.06 88)` | `oklch(0.37 0.055 85)` | pastille « Lecture » |
| `--ink-band` | `oklch(0.25 0.045 262)` | `oklch(0.165 0.03 264)` | toast |
| `--ink-band-foreground` | `oklch(0.96 0.016 82)` | `oklch(0.95 0.015 85)` | texte du toast |
| `--ink-band-muted` | `oklch(0.8 0.03 262)` | `oklch(0.78 0.025 85)` | texte secondaire du toast |
| `--ink-band-accent` | `oklch(0.78 0.1 45)` | `oklch(0.8 0.09 45)` | « Annuler » et focus dans le toast |
| `--overlay` | `oklch(0.25 0.045 262 / 0.45)` | `oklch(0.1 0.02 264 / 0.6)` | voile des dialogues (ajout de l'app) |

Ombres teintées encre : `--shadow-xs`, `--shadow-card`, `--shadow-lift` (valeurs dans `design-system.md`). Thème : Réglages › Apparence : Peps / Clair / Sombre, choix mémorisé (REQ-052, REQ-053). Au premier lancement (ou avec l'ancien choix « Automatique »), l'app lit l'apparence de macOS une seule fois, prend Clair ou Sombre et la mémorise ; elle ne suit plus macOS ensuite (D-018, AC-072).

Contrastes vérifiés par calcul, 88 paires, clair et sombre : `outputs/5-design/accessibility.md`. Ceux de Peps sont mesurés par `src/styles/tokens.test.ts` (mêmes paires que clair et sombre).

Jetons d'action (LOT-28) : `--action`, `--action-foreground`, `--action-hover` portent le bouton principal (`bg-action text-action-foreground`). En Clair et Sombre ils valent `--primary`, `--primary-foreground`, `--primary-hover` (le bouton est strictement celui d'avant) ; en Peps ils sont orange et prune.

## Apparence Peps

*Troisième jeu de jetons (REQ-053, D-018, LOT-28) : classe `peps` sur `<html>` (`.peps` dans `src/index.css`).* Elle reprend **les couleurs, les rayons et les contours des contrôles** de la charte Pep's Development, à la manière du site (LOT-29, D-019, voir « Identité Peps » plus bas) : aucune mise en page, aucune police ne change. Clair et Sombre restent exactement ceux du tableau ci-dessus (blocs `:root` et `.dark` inchangés, épinglés par `src/styles/tokens.test.ts`).

**Source** : `~/Documents/Claude-Code/Peps/peps-design/tokens/tokens.css` et `03-couleurs.md` (le HEX fait foi ; l'OKLCH ci-dessous en est la conversion, le HEX est repris en commentaire dans `index.css` et vérifié à 1/255 près par le test). **Base claire** : pas de classe `dark`, `color-scheme: light`, fenêtre native en `setTheme("light")`.

| Jeton | OKLCH | HEX charte | Rôle dans l'app |
|---|---|---|---|
| `--background` | `oklch(0.947 0.014 85)` | `#F2EDE3` calcaire | fond de page |
| `--foreground`, `--card-foreground`, `--popover-foreground`, `--secondary-foreground`, `--accent-foreground`, `--ring` | `oklch(0.236 0.049 344)` | `#2E1424` prune | texte, titres, anneau de focus (prune sur fond clair) |
| `--card`, `--popover` | `oklch(1 0 90)` | `#FFFFFF` blanc | cartes et panneaux posés sur le calcaire |
| `--primary`, `--primary-hover`, `--primary-ink` | `oklch(0.396 0.127 5)` | `#7A1F3D` bordeaux | marque : liseré de la ligne choisie, onglet actif, progression, liens et petits intertitres |
| `--primary-foreground` | `oklch(0.913 0.025 355)` | `#F1DCE3` texte sur bordeaux | texte posé sur un aplat bordeaux |
| `--primary-soft` | `oklch(0.913 0.025 355)` | `#F1DCE3` rose bordeaux pâle | sélection de texte (LOT-29 : l'abricot n'est plus utilisé nulle part) ; la ligne choisie passe par `--selected` |
| `--secondary`, `--muted`, `--accent`, `--border` | `oklch(0.858 0.023 78)` | `#D9CFC0` filet | surfaces de survol et pistes (usage « squelettes » de la charte), filets et contours de cartes |
| `--muted-foreground` | `oklch(0.434 0.032 344)` | `#5E4A55` prune adouci | texte secondaire |
| `--input` | `oklch(0.6 0.03 78)` | `#D9CFC0` assombri | contour des champs à 3:1 (le filet seul n'atteint que 1,5:1) |
| `--action` | `oklch(0.6724 0.1847 39.6)` | `#F0642F` orange | bouton d'action principal, un seul par vue |
| `--action-foreground` | `oklch(0.236 0.049 344)` | `#2E1424` prune | libellé du bouton d'action : jamais blanc |
| `--action-hover` | `oklch(0.72 0.17 42)` | dérivé de `#F0642F` | survol du bouton d'action |
| `--destructive` | `oklch(0.5214 0.1659 37.8)` | `#B43A0A` orange profond | erreurs et confirmations irréversibles |
| `--destructive-foreground`, `--success-foreground`, `--ink-band-foreground` | `oklch(0.947 0.014 85)` | `#F2EDE3` calcaire | texte sur orange profond, sur vert profond, sur prune |
| `--success` | `oklch(0.469 0.107 152)` | `#1F6B3B` vert profond | bouclier, coches, succès |
| `--success-muted` | `oklch(0.916 0.031 132)` | `#DCE8D3` sauge | bandeau de succès |
| `--tray-act` | `oklch(0.236 0.049 344)` | `#2E1424` prune | point « À traiter » (clair sur l'onglet actif, via `--tray-act-active`) |
| `--tray-keep` | `oklch(0.564 0.125 152)` | `#2F8A4F` vert | point « À garder » : un point plein de 12 px, jamais du texte |
| `--tray-read` | `oklch(0.879 0.162 91)` | `#FFD23F` tournesol | point « Lecture » : un point plein cerclé de prune, jamais du texte |
| `--ink-band` | `oklch(0.236 0.049 344)` | `#2E1424` prune | toast |
| `--ink-band-muted` | `oklch(0.77 0.022 343)` | `#BFAFB8` texte discret sur prune | texte secondaire du toast |
| `--ink-band-accent` | `oklch(0.879 0.162 91)` | `#FFD23F` tournesol | « Annuler » dans le toast (le tournesol écrit sur prune) |
| `--overlay`, ombres | prune à 45 % ; ombres teintées prune | `#2E1424` | voile des dialogues, élévation |

**Règles de la charte qui s'appliquent** (`03-couleurs.md`, § Règles d'usage et Contraste) :

- Blanc jamais sur l'orange ni sur le tournesol : le texte y est prune (5,29:1 sur l'orange).
- L'orange ne sert qu'à l'action : un seul bouton orange par vue, jamais en décor, en titre ou en pictogramme.
- Le vert n'écrit pas de petit texte sur fond clair : seul le vert profond `#1F6B3B` est utilisé en texte ; le vert `#2F8A4F` n'est pas dans l'app.
- Le tournesol n'écrit jamais sur fond clair : il n'apparaît qu'en texte sur prune (toast) ; en fond (pastille « Lecture ») il est pâle et son texte est prune.
- Texte d'erreur en orange profond `#B43A0A` (le `#C2410C` du site ne donne que 4,43:1).
- Focus clavier : trait plein de 3 px décalé de 3 px, prune sur fond clair (les règles globales `:focus-visible` de `index.css` s'appliquent telles quelles).
- La couleur seule ne porte jamais une information : libellés, compteurs et icônes restent écrits (pastilles des boîtes accompagnées de leur nom).

**Écarts assumés par rapport à la charte** (aucun autre) :

1. Le survol du bouton d'action est un orange éclairci (`--action-hover`) : la charte interdit d'éclaircir à la main, mais n'a pas d'état de survol ; l'éclaircissement ne fait que gagner du contraste avec le prune (mesuré ≥ 4,5:1).
2. Les surfaces de survol et de piste prennent le filet `#D9CFC0` : la charte n'a pas de gris de survol ; c'est sa couleur de « squelettes ».
3. Deux accents coexistent en Peps (bordeaux de marque + orange d'action), comme la charte le prescrit ; la règle « un seul accent » vaut pour Clair et Sombre.
4. Le contour des champs est assombri pour atteindre 3:1 (WCAG 1.4.11), comme `--input` en clair et en sombre.
5. Les trois points de boîte (prune, vert, tournesol) sont des pastilles de données, nommées par leur libellé : le vert `#2F8A4F` et le tournesol n'y écrivent aucun texte (règle de la charte sur le petit texte) et le tournesol est cerclé de prune.
6. Le bouton de confirmation destructif est une pilule prune pleine (`--danger`), pas une surface orange profond : l'orange reste l'action, un seul par écran (LOT-29).

### Identité Peps, à la manière du site (LOT-29, D-019)

Le site peps-development.com tient par sa manière plus que par ses couleurs : barre prune pleine, cartes blanches très arrondies sans contour sur le calcaire, surtitres bordeaux gras, pastilles prune / tournesol / vert, boutons secondaires en pilule à contour prune, un seul orange par écran, emphase en italique. LocaMail la reprend **sans toucher la structure ni les polices**, par des jetons de rôle déclarés dans un second bloc `:root, .dark` de `src/index.css` (valeur identique à l'ancienne en Clair et Sombre : aucun pixel ne change, 6 captures comparées à zéro pixel d'écart) et redéfinis dans `.peps` seulement.

| Jeton de rôle | Clair et Sombre (inchangé) | Peps |
|---|---|---|
| `--sidebar`, `--sidebar-border`, barre de titre | `--secondary`, `--border` | prune `#2E1424` ; texte calcaire, discret rosé clair ; entrée active en pilule calcaire |
| `--sidebar-accent` | `--primary-ink` | tournesol (le mot « Mail » du nom, en italique : l'emphase du site) |
| `--logo`, `--logo-foreground` | `--primary`, `--primary-foreground` | calcaire, prune |
| `--selected`, `--selected-edge` | `--primary-soft`, `--primary` | calcaire ; liseré bordeaux |
| `--radius-button`, `--radius-nav` (et `-sm`) | `0.75rem` (`--radius`) | `999px` : pilules |
| `--control-border-width`, `--line`, `--badge-border` | `1px`, `--border`, encre à 25 % | `2px`, prune, prune : pilules à contour prune |
| `--radius-card`, `--card-edge`, `--shadow-card` | `1.5rem`, `--border`, ombre | `1.75rem`, aucun contour, aucune ombre : carte blanche à plat |
| `--section-title`, `--ia-surface-label` | `--foreground`, `--primary-ink` | bordeaux : surtitres et titres de carte |
| `--eyebrow-weight` | `600` | `700` ; pastille ocre devant le surtitre de l'IA (`.peps .eyebrow-dot::before`) |
| `--ia-surface`, `--ia-surface-foreground` | `--secondary`, `--secondary-foreground` | tournesol pâle `#FBEBB0`, prune : l'encart « EN BREF » est ce que produit l'IA |
| `--draft-edge`, `--draft-label` | `--input`, `--primary-ink` | vert profond `#1F6B3B` : le brouillon est ce que fait l'humain |
| `--danger`, `--danger-foreground` | `--destructive`, `--destructive-foreground` | prune, calcaire |

Règles de cette reprise : un seul élément `bg-action` par écran (prouvé sur les quatre écrans de la navigation par `src/App.peps-identite.test.tsx` et sur la vue mail et la vue brouillon par `Dashboard.identity.test.tsx`) ; aucune surface orange ni abricot (`tokens.test.ts` mesure la teinte de chaque surface Peps) ; contraste ≥ 4,5:1 en texte et ≥ 3:1 en contours, mesuré pour chaque nouvelle paire ; le tournesol n'écrit qu'en grand sur prune (≥ 7:1 mesuré). Le Clair et le Sombre ne lisent aucun de ces jetons autrement que par alias.

## Typographie — Display + Text + Mono

| Rôle | Police | Réglage | Usage |
|---|---|---|---|
| Display | **Fraunces Variable** (`@fontsource-variable/fraunces`) | `SOFT 60, WONK 0`, graisse 600, `opsz` auto | titre d'écran 28 px, objet du mail 24 px, titre de section 22 px, mot-symbole |
| Text | **Atkinson Hyperlegible Next** (`@fontsource/atkinson-hyperlegible-next`, 400 / 400 italique / 600 / 700) | — | toute l'interface : lecture 18 px, interface 16 px, méta 14 px, badges 12 px gras |
| Mono | aucune | — | l'app n'affiche pas de code ; un lien neutralisé ou un chemin de fichier s'écrit en police de texte |

L'italique `SOFT 100, WONK 1` en `--primary-ink` n'apparaît que dans « Loca*Mail* ». Sur-titres : 14 px, majuscules par CSS, interlettrage 0,14 em.

## Grille et espacement

- Base 4 px. Échelle : 4, 8, 12, 16, 20, 24, 28, 32, 40, 48, 64 px.
- Fenêtre : barre de titre 40 px, barre latérale 224 px (192 px sous 1024 px de large) ou, repliée d'un clic, rail d'icônes de 64 px (LOT-30, D-021), contenu avec 32 px de marge (24 px en compact).
- Écrans de parcours (Installation, Connexion Gmail, Réglages) : une colonne de 720 px au plus, cartes empilées à 20 px.
- Tableau de bord : une carte de tri ; rangée d'onglets et deux bascules d'affichage, puis vue scindée liste 5/12 et panneau 7/12 avec séparateur redimensionnable. Les deux bascules sont exclusives (jamais de carte vide) : « Masquer le panneau de lecture » laisse la liste seule ; « Masquer la liste » (active seulement avec un mail choisi) laisse le panneau seul sur toute la carte, son contenu plafonné à 42 rem (environ 75 caractères) et centré. État de séance, non mémorisé.
- Barre latérale repliée : logo seul, une icône lucide par entrée (nom en `aria-label` et en infobulle `title`), coche d'étape en pastille sur l'icône, entrée active conservée ; l'état est mémorisé (`localStorage`, `locamail-menu-replie`) ; la largeur s'anime 200 ms, sans animation sous « Réduire les animations ».
- **Bouton de repli** (LOT-31, D-023) : une icône seule (`PanelLeftClose` / `PanelLeftOpen`), cible de 44 px, jamais de texte visible, nom accessible et infobulle « Replier le menu » / « Déplier le menu ». Déplié, il est en haut à droite de la barre, à hauteur du logo (comme dans les apps Claude et ChatGPT). Replié, il est en haut du rail, **sous le logo-icône** : le rail de 64 px ne peut pas porter le logo et une cible de 44 px côte à côte, et remplacer le logo par le bouton ferait perdre la marque. Le bouton est un seul élément : en se dépliant il glisse de la seconde rangée de l'en-tête (sous le logo) à la première (à droite du logo), c'est le seul élément de la barre qui se déplace.
- **Transition du menu sans saut** (LOT-31, D-023) : l'en-tête a une hauteur fixe de 88 px dans les deux états (rangée du logo de 44 px, puis rangée de 44 px : signature « Tri Gmail par IA locale » déplié, bouton de repli replié). Les icônes des entrées et le logo-icône ont la même abscisse dans les deux états (colonne d'icône de 47 px, marge gauche de 13,5 px, jamais de centrage qui change avec l'état). Libellés, « LocaMail », signature et coche d'extrémité ne passent jamais à la ligne (`whitespace-nowrap`), sont rognés par la barre (`overflow-x-hidden`) et fondus : l'opacité monte à la fin de l'élargissement (délai 100 ms, 100 ms) et tombe aussitôt au repliage (75 ms). Ils restent dans le DOM, masqués aux lecteurs d'écran (`aria-hidden`) quand le menu est replié. Fenêtre compacte (sous 1024 px, barre de 192 px), la coche d'étape d'extrémité ne tient pas à côté du libellé « Connexion Gmail » : elle passe en pastille sur l'icône, comme dans le rail. Seule la largeur de la barre s'anime ; sous « Réduire les animations », tout est immédiat, délais compris (`motion-reduce:transition-none`, `motion-reduce:delay-0`).
- Cibles de 44 px pour tout contrôle principal. **Une seule hauteur pour les contrôles d'action du tableau de bord** (LOT-30, D-021) : onglets de boîte, « Actualiser », bascules d'affichage, « Déplacer vers… », pastille de catégorie du panneau, « Préparer une réponse », « Lire le mail complet » ont `min-h-11` (44 px), le rayon `--radius-button` et le texte 16 px semi-gras ; seule la variante `sm` reste à 36 px pour les écrans qui l'emploient, et les badges des lignes de la liste restent compacts (12 px gras).

## Primitives (trois, pas de quatrième sans justification écrite ici)

1. **Card** : `rounded-3xl`, `--card`, bordure `--border`, `shadow-card`. Variantes internes `rounded-2xl` : encart EN BREF (fond sable), papier du brouillon (`.letter-paper`, bordure `--input`), bandeau, menu (`shadow-lift`), toast (`--ink-band`).
2. **Field** : 44 px, `rounded-xl`, fond `--card`, bordure `--input`, libellé au-dessus, aide ou erreur dessous. Variante : choix segmenté en pastille (Apparence), segment choisi en encre pleine.
3. **Action** : bouton `rounded-xl` à libellé écrit. `default` terre cuite (un seul par vue), `outline`, `ghost`, `link`, `destructive-outline`, `destructive` (dialogue seulement). Les onglets de boîte prennent le rayon des boutons (`--radius-button` : 12 px en Clair et Sombre, pilule en Peps) ; les badges des lignes de la liste sont des pastilles compactes (`rounded-full`).

## Décisions déjà prises

- Ligne sélectionnée : fond `--primary-soft` + liseré gauche 3 px `--primary`.
- Badges de catégorie : contour neutre (`--foreground` à 25 %), jamais colorés ; « Pas sûr » = triangle + mot, sans pourcentage.
- Barre de titre en surimpression (`titleBarStyle: "Overlay"`) : boutons natifs de macOS, titre « LocaMail », fond sable plein.
- Pas d'effet machine à écrire sur le brouillon.
- Toast en bas au centre de la zone de contenu, bandeau encre, 8 s, pause au survol et au focus ; « Fermer » écrit, pas une croix seule.

## Anti-patterns du projet

- Plus d'un bouton terre cuite par vue ; terre cuite employée pour décorer.
- Couleur par catégorie sur un badge ; pourcentage de confiance où que ce soit.
- Icône sans libellé écrit (sauf les boutons natifs de la fenêtre, le rail de la barre latérale repliée et le bouton de repli de la barre, où chaque icône porte son nom en `aria-label` et en infobulle).
- Ombre dure décalée, bordure d'encre de 2 px, élément incliné.
- Papier ligné ailleurs que sur le brouillon ; italique WONK ailleurs que dans le mot-symbole.
- Verre dépoli (« vibrancy ») sur la barre de titre ou la barre latérale ; dégradé ; halo coloré ; grain de papier.
- Police système, Inter ou toute face bannie en police principale ; police mono.
- Les dix anti-patterns globaux de `.claude/rules/design-system.md` Rule 3. Rule 3b : le fond crème, les sur-titres en petites capitales et l'italique du mot-symbole sont voulus par la direction ; les boutons ne sont pas des pastilles.

## Outils de validation (référencés, à lancer quand ils sont disponibles)

- `npx @google/design.md lint DESIGN.md` : compare ce fichier au gabarit ouvert de Google.
- Skill Vercel Labs `web-design-guidelines` (`github.com/vercel-labs/agent-skills`) : audit d'une page ou d'une capture.
- `.claude/skills/astria-review/scripts/check-design-basics.sh` : OKLCH, faces bannies, accent unique.
- `python3 -I outputs/5-design/evidence/contrast.py` : contrastes des jetons, clair et sombre.
