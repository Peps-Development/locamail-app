import type { EmailCategory } from "@/ipc";
import { fr } from "@/lib/i18n";

/**
 * Les deux catégories de repli attribuées par l'orchestrateur Rust, jamais
 * produites par le modèle de classification lui-même (confiance basse ou
 * JSON invalide — cf. doc de `EmailCategory` dans `src/bindings.ts`). Seul
 * endroit où cette distinction est câblée en dur : tout le reste de ce
 * module la dérive par soustraction depuis `fr.categories`, qui `satisfies
 * Record<EmailCategory, string>` et liste donc exhaustivement les 8 valeurs
 * réelles de `EmailCategory` — si Rust en ajoute/retire une, `fr.categories`
 * cesse de compiler avant que cette liste puisse diverger silencieusement.
 */
const FALLBACK_CATEGORIES = ["a_verifier", "a_revoir"] as const satisfies readonly EmailCategory[];
type FallbackCategory = (typeof FALLBACK_CATEGORIES)[number];

/** Catégorie que le modèle a le droit de produire (sous-ensemble de `EmailCategory`). */
export type ModelCategory = Exclude<EmailCategory, FallbackCategory>;

/**
 * Les 6 catégories que le modèle de classification a le droit de produire
 * (= `EmailCategory::MODEL_CATEGORIES` côté Rust,
 * `src-tauri/src/ipc/types.rs:157-164`). Source unique pour toute UI qui
 * propose une catégorie comme *cible de correction* (REQ-019,
 * `CategorySelect`) ou de *règle en langage naturel* (REQ-024, `Rules`) : le
 * backend (`corrections.rs:108`, `:199`, `reserved_category_err`) rejette
 * systématiquement toute valeur hors de cette liste — en particulier les
 * deux replis orchestrateur ci-dessus.
 *
 * Ne jamais redéclarer cette liste ailleurs (code-quality.md, single source
 * of truth ; revue M1, constat N-01) : `CategorySelect.tsx` (correction),
 * `Rules.tsx` (règles NL), `MoveMenu.tsx`/`NotSureBadge.tsx`/`boxes.ts`
 * (tableau de bord 3 boîtes, LOT-V2-22) importent tous `MODEL_CATEGORIES`
 * d'ici — jamais une copie locale. (`grouping.ts`, le regroupement
 * d'affichage par 8 catégories de l'ancien tableau de bord, a été retiré au
 * LOT-V2-22 — remplacé par le regroupement en 3 boîtes ci-dessous.)
 */
export const MODEL_CATEGORIES: readonly ModelCategory[] = (
  Object.keys(fr.categories) as EmailCategory[]
).filter(
  (category): category is ModelCategory =>
    !FALLBACK_CATEGORIES.includes(category as FallbackCategory),
);

/** `true` si `category` fait partie des 6 catégories modèle (donc une cible de correction valide). */
export function isModelCategory(category: EmailCategory): category is ModelCategory {
  return (MODEL_CATEGORIES as readonly EmailCategory[]).includes(category);
}

/**
 * `true` pour les deux replis orchestrateur (confiance sous le seuil REQ-016
 * ou JSON invalide après retry — REQ-014), jamais produits par le modèle.
 * Ces mails ne portent pas de catégorie fine fiable à afficher : l'UI leur
 * substitue le repère « Pas sûr » (`NotSureBadge`, LOT-V2-22) à la place
 * d'un libellé de catégorie. Simple négation de `isModelCategory` — pas une
 * seconde liste redéclarée.
 */
export function isUncertain(category: EmailCategory): boolean {
  return !isModelCategory(category);
}

/**
 * Boîte de regroupement du tableau de bord (REQ-048, amendement « recette 3
 * clics » 2026-10-21) : exactement 3 boîtes, dérivées des 8 valeurs de
 * `EmailCategory` par UNE définition (`CATEGORY_TO_BOX` ci-dessous, LOT-V2-22
 * étape 1) — jamais un mapping local redéclaré dans `BoxNav`/`MailList`/
 * `MoveMenu`/`NotSureBadge`/`boxes.ts` (code-quality.md, single source of
 * truth).
 */
export type DashboardBox = "a_traiter" | "a_garder" | "lecture";

/** Les 3 boîtes, dans l'ordre d'affichage de la barre (« À traiter » = défaut). */
export const DASHBOARD_BOXES: readonly DashboardBox[] = ["a_traiter", "a_garder", "lecture"];

/**
 * Mapping fixe catégorie → boîte. Urgent + À répondre → À traiter (vue par
 * défaut) ; Facture + Info → À garder ; Newsletter → Lecture. `Autre` et les
 * deux replis orchestrateur n'ont pas de « boîte la plus probable »
 * calculable côté UI — aucune catégorie candidate n'est exposée par l'IPC
 * (`Classification` ne porte que la catégorie retenue, voir HANDOFF
 * LOT-V2-22) — ils sont donc routés par défaut vers « À traiter » : le coût
 * d'une fausse alerte y est faible, celui d'un mail important raté dans une
 * boîte secondaire est élevé (REQ-016).
 */
const CATEGORY_TO_BOX = {
  urgent: "a_traiter",
  a_repondre: "a_traiter",
  facture: "a_garder",
  info: "a_garder",
  newsletter: "lecture",
  autre: "a_traiter",
  a_verifier: "a_traiter",
  a_revoir: "a_traiter",
} as const satisfies Record<EmailCategory, DashboardBox>;

/** Boîte d'affichage d'une catégorie (REQ-048) — seule source, voir `CATEGORY_TO_BOX`. */
export function categoryToBox(category: EmailCategory): DashboardBox {
  return CATEGORY_TO_BOX[category];
}

/**
 * Catégories modèle de chaque boîte, dérivées de `CATEGORY_TO_BOX` (jamais
 * une seconde liste) — ordre = `MODEL_CATEGORIES`. Sert à trier « Urgent en
 * tête » dans « À traiter » et à résoudre une catégorie cible lors d'un
 * glisser-déposer vers une boîte (la première catégorie de la boîte visée).
 */
export const BOX_MODEL_CATEGORIES: Readonly<Record<DashboardBox, readonly ModelCategory[]>> =
  (() => {
    const byBox: Record<DashboardBox, ModelCategory[]> = {
      a_traiter: [],
      a_garder: [],
      lecture: [],
    };
    for (const category of MODEL_CATEGORIES) byBox[CATEGORY_TO_BOX[category]].push(category);
    return byBox;
  })();

/**
 * Les 2 catégories proposées comme raccourcis par le repère « Pas sûr »
 * (AC-V2-093). Correctif revue LOT-V2-22 (constat H-01) : **ce ne sont pas
 * des candidates du modèle** — à ne plus jamais présenter comme telles côté
 * UI (`NotSureBadge`/`strings.ts` ne doivent plus écrire « hésite entre »).
 * Écart d'architecture documenté dans le HANDOFF LOT-V2-22 (dette backend,
 * non résolue par ce correctif) : `Classification` ne porte aucune catégorie
 * candidate — le backend ne calcule qu'un score agrégé pour la catégorie
 * retenue (`classify.rs::category_confidence`), les alternatives par token
 * ne sont pas persistées au-delà de ce scalaire. En l'absence de ce signal,
 * les 2 raccourcis proposés sont `Urgent` et `À répondre` — les deux
 * catégories qui composent réellement la boîte « À traiter » par REQ-048 (où
 * ces mails de repli sont de toute façon déjà routés par défaut).
 *
 * Point de branchement isolé pour une future vraie N-best backend : cette
 * seule constante est l'unique source lue par `NotSureBadge` — un futur lot
 * qui exposerait un vrai top-2 côté `Classification` n'a qu'à faire lire ce
 * module depuis la donnée réelle (ex. un paramètre optionnel sur
 * `NotSureBadge`, résolu par défaut à cette constante) sans toucher aucun
 * autre appelant.
 *
 * Volontairement **pas** `BOX_MODEL_CATEGORIES.a_traiter` tel quel : ce
 * tableau contient aussi `Autre` (3 éléments — `Autre` y est routé par
 * défaut au même titre que les replis, voir `CATEGORY_TO_BOX`), alors que ce
 * repère doit rester exactement 2 raccourcis. Toute autre catégorie
 * (y compris `Autre`) reste accessible via « Déplacer vers… ».
 */
export const UNCERTAIN_SHORTCUTS: readonly [ModelCategory, ModelCategory] = [
  BOX_MODEL_CATEGORIES.a_traiter[0], // urgent
  BOX_MODEL_CATEGORIES.a_traiter[1], // a_repondre
];
