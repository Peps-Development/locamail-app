/**
 * LOT-30 (D-021) — ergonomie du tableau de bord sur l'app montée (`App`, pas les
 * composants isolés) : AC-075 (masquer la liste), AC-076 (jamais de carte vide),
 * AC-077 (menu replié en rail d'icônes, mémorisé), AC-078 (une seule hauteur
 * pour les contrôles d'action, dans les trois apparences).
 *
 * LOT-31 (D-023) : AC-079 (menu sans saut, structure) et AC-080 (bouton de repli
 * en icône seule en haut à droite). Les mesures image par image sont dans
 * `outputs/lot/evidence/LOT-31/`.
 *
 * Non prouvé ici : les pixels (jsdom ne charge pas `index.css`, donc ni la
 * hauteur rendue ni la largeur animée du rail). Ils sont prouvés par les
 * captures et les mesures Chromium de `outputs/lot/evidence/LOT-30/`.
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { readFileSync } from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { buttonVariants } from "@/components/ui/button";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const NOT_IMPLEMENTED = { kind: "not_implemented", message: "Pas encore implémenté." };
const root = document.documentElement;

function classified(id: string, category: string) {
  return {
    gmail_id: id,
    email_meta_id: id.length * 100 + id.charCodeAt(0),
    sender: `Camille Durand <camille.${id}@client.fr>`,
    subject: `Objet ${id}`,
    date: "2026-12-05T08:00:00Z",
    classification: {
      category,
      confidence: 0.9,
      summary: `Résumé ${id}`,
      actions: [],
      needs_reply: true,
    },
  };
}

const MAILS = [
  classified("u1", "a_repondre"),
  classified("u2", "urgent"),
  classified("f1", "facture"),
  classified("v1", "a_verifier"),
];

beforeEach(() => {
  window.localStorage.clear();
  root.className = "";
  root.removeAttribute("data-apparence");
  window.matchMedia = vi.fn().mockImplementation((query: string) => ({
    matches: false,
    media: query,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  })) as unknown as typeof window.matchMedia;
  invoke.mockReset();
  const commands: Record<string, unknown> = {
    get_install_state: { step: "gpu", status: "done", progress_pct: 100, message: "Terminé." },
    get_account: { email: "camille@exemple.fr", status: "connected" },
    get_classifications: MAILS,
    get_style_analysis_state: { status: "done" },
    get_telemetry_setting: false,
  };
  invoke.mockImplementation((cmd: string) =>
    cmd in commands ? Promise.resolve(commands[cmd]) : Promise.reject(NOT_IMPLEMENTED),
  );
});

async function mountDashboard() {
  vi.resetModules();
  const { default: App } = await import("./App");
  const view = render(<App />);
  await screen.findByRole("heading", { level: 1, name: "Tableau de bord" });
  await screen.findByRole("listbox");
  return view;
}

const listToggle = () =>
  screen.getByRole("button", { name: /^(Masquer|Afficher) la liste$/ }) as HTMLButtonElement;
const paneToggle = () =>
  screen.getByRole("button", { name: /^(Masquer|Afficher) le panneau de lecture$/ });
const readingPane = () => screen.queryByLabelText("Panneau de lecture");

/** Jamais de carte vide : la liste ou le panneau de lecture est à l'écran. */
function expectNeverEmpty() {
  expect(screen.queryByRole("listbox") !== null || readingPane() !== null).toBe(true);
}

function selectFirstMail() {
  fireEvent.click(screen.getAllByRole("option")[0]!);
}

describe("AC-075 — masquer la liste pour lire le mail sur toute la largeur", () => {
  it("sans mail choisi, la bascule existe mais est désactivée et la liste reste affichée", async () => {
    await mountDashboard();
    expect(listToggle()).toBeDisabled();
    expect(listToggle()).toHaveAttribute("aria-pressed", "false");
    expect(listToggle()).toHaveAccessibleName("Masquer la liste");
    expect(screen.getByRole("listbox")).toBeVisible();
  });

  it("« Masquer la liste » : la liste disparaît, le panneau prend toute la carte, le bouton devient « Afficher la liste »", async () => {
    await mountDashboard();
    selectFirstMail();
    expect(listToggle()).toBeEnabled();

    fireEvent.click(listToggle());

    expect(screen.queryByRole("listbox")).toBeNull();
    expect(screen.queryByRole("separator")).toBeNull();
    expect(readingPane()).toBeVisible();
    expect(within(readingPane()!).getByRole("heading", { level: 2 })).toHaveTextContent("Objet u2");
    expect(listToggle()).toHaveAccessibleName("Afficher la liste");
    expect(listToggle()).toHaveAttribute("aria-pressed", "true");
    // Une seule colonne pleine largeur, texte plafonné à 42 rem (environ 75 caractères) et centré.
    expect(readingPane()!.closest("[style]")).toHaveStyle({
      gridTemplateColumns: "minmax(0, 1fr)",
    });
    expect(readingPane()!.className).toContain("[&>*]:max-w-[42rem]");
    expect(readingPane()!.className).toContain("[&>*]:mx-auto");
  });

  it("« Afficher la liste » rétablit la liste et la sélection inchangée", async () => {
    await mountDashboard();
    selectFirstMail();
    fireEvent.click(listToggle());
    fireEvent.click(listToggle());

    const options = screen.getAllByRole("option");
    expect(options[0]).toHaveAttribute("aria-selected", "true");
    expect(options[1]).toHaveAttribute("aria-selected", "false");
    expect(screen.getByRole("separator")).toBeVisible();
    expect(listToggle()).toHaveAccessibleName("Masquer la liste");
    expect(listToggle()).toHaveAttribute("aria-pressed", "false");
    expect(within(readingPane()!).getByRole("heading", { level: 2 })).toHaveTextContent("Objet u2");
    // Le panneau, lui, n'a pas gardé la largeur limitée à 42 rem.
    expect(readingPane()!.className).not.toContain("max-w-[42rem]");
  });

  it("la bascule se manœuvre au clavier : bouton natif, atteignable, jamais tabindex négatif", async () => {
    await mountDashboard();
    selectFirstMail();
    const toggle = listToggle();
    toggle.focus();
    expect(toggle).toHaveFocus();
    expect(toggle.tagName).toBe("BUTTON");
    expect(toggle).not.toHaveAttribute("tabindex", "-1");
  });
});

describe("AC-076 — jamais de carte vide", () => {
  it("changer de boîte liste masquée : la liste revient, la bascule se désactive", async () => {
    await mountDashboard();
    selectFirstMail();
    fireEvent.click(listToggle());
    expectNeverEmpty();

    fireEvent.click(screen.getByRole("button", { name: "À garder, 1 mail" }));

    expect(screen.getByRole("listbox")).toBeVisible();
    expect(listToggle()).toHaveAccessibleName("Masquer la liste");
    expect(listToggle()).toBeDisabled();
    expectNeverEmpty();

    // Le masquage ne revient pas en douce : choisir un mail de la nouvelle boîte laisse la liste.
    fireEvent.click(screen.getAllByRole("option")[0]!);
    expect(screen.getByRole("listbox")).toBeVisible();
    expect(listToggle()).toHaveAttribute("aria-pressed", "false");
    expect(listToggle()).toBeEnabled();
  });

  it("masquer le panneau liste masquée : la liste est réaffichée, le panneau seul masqué", async () => {
    await mountDashboard();
    selectFirstMail();
    fireEvent.click(listToggle());

    fireEvent.click(paneToggle());

    expect(screen.getByRole("listbox")).toBeVisible();
    expect(readingPane()).toBeNull();
    expect(listToggle()).toHaveAttribute("aria-pressed", "false");
    expect(paneToggle()).toHaveAccessibleName("Afficher le panneau de lecture");
    expectNeverEmpty();
  });

  it("masquer la liste panneau masqué : le panneau est réaffiché, la liste seule masquée", async () => {
    await mountDashboard();
    selectFirstMail();
    fireEvent.click(paneToggle());
    expect(readingPane()).toBeNull();

    fireEvent.click(listToggle());

    expect(screen.queryByRole("listbox")).toBeNull();
    expect(readingPane()).toBeVisible();
    expect(paneToggle()).toHaveAccessibleName("Masquer le panneau de lecture");
    expect(paneToggle()).toHaveAttribute("aria-pressed", "false");
    expectNeverEmpty();
  });

  it("quitter puis rouvrir le tableau de bord : liste affichée, rien de mémorisé", async () => {
    const first = await mountDashboard();
    selectFirstMail();
    fireEvent.click(listToggle());
    expect(screen.queryByRole("listbox")).toBeNull();
    first.unmount();

    await mountDashboard();
    expect(screen.getByRole("listbox")).toBeVisible();
    expect(listToggle()).toBeDisabled();
    expect(Object.keys(window.localStorage).filter((k) => k !== "locamail-apparence")).toEqual([]);
  });
});

describe("AC-077 — menu replié en rail d'icônes", () => {
  const nav = () => screen.getByRole("navigation", { name: "Navigation principale" });
  const NOMS = ["Installation", "Connexion Gmail", "Tableau de bord", "Réglages"];

  it("déplié par défaut : une icône devant chaque libellé, bouton « Replier le menu »", async () => {
    await mountDashboard();
    const aside = nav().closest("aside")!;
    expect(aside).toHaveAttribute("data-collapsed", "false");
    expect(aside).toHaveClass("w-48");
    for (const name of NOMS) {
      const entry = within(nav()).getByRole("button", { name });
      expect(entry.querySelector("svg")).not.toBeNull();
      expect(entry).toHaveTextContent(name);
    }
    expect(screen.getByText("Tri Gmail par IA locale")).toBeVisible();
    expect(screen.getByRole("button", { name: "Replier le menu" })).toBeVisible();
    for (const name of NOMS) {
      expect(within(nav()).getByText(name)).toHaveAttribute("aria-hidden", "false");
    }
  });

  it("« Replier le menu » : rail de 64 px, logo seul, une icône par entrée avec nom accessible et infobulle", async () => {
    await mountDashboard();
    fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));

    const aside = nav().closest("aside")!;
    expect(aside).toHaveAttribute("data-collapsed", "true");
    expect(aside).toHaveClass("w-16");
    expect(aside).not.toHaveClass("w-48");
    // LOT-31 : les textes restent dans le DOM (rognés et fondus pendant la transition) mais masqués
    // aux lecteurs d'écran et transparents ; AC-079 prouve la structure.
    expect(screen.getByText("Tri Gmail par IA locale")).toHaveAttribute("aria-hidden", "true");
    expect(screen.getByText("Tri Gmail par IA locale")).toHaveClass("opacity-0");
    expect(screen.getByText("Mail", { selector: "em" }).parentElement).toHaveAttribute(
      "aria-hidden",
      "true",
    );
    for (const name of NOMS) {
      const entry = within(nav()).getByRole("button", { name });
      expect(entry).toHaveAttribute("aria-label", name);
      expect(entry).toHaveAttribute("title", name);
      expect(entry.querySelector("svg")).not.toBeNull();
      // Le libellé écrit est masqué aux lecteurs d'écran et transparent : le nom vient de `aria-label`.
      const label = within(entry).getByText(name);
      expect(label).toHaveAttribute("aria-hidden", "true");
      expect(label).toHaveClass("opacity-0");
      expect(entry).toHaveClass("min-h-11", "w-full");
      expect(entry).not.toHaveAttribute("tabindex", "-1");
    }
    const toggle = screen.getByRole("button", { name: "Déplier le menu" });
    expect(toggle).toHaveAttribute("title", "Déplier le menu");
  });

  it("le rail garde l'entrée active, la pastille prune de la barre (Peps) et les coches d'étape", async () => {
    window.localStorage.setItem("locamail-apparence", "peps");
    await mountDashboard();
    expect(root).toHaveClass("peps");
    // Menu déplié : coches d'étape sur « Installation » et « Connexion Gmail ».
    const before = within(nav())
      .getAllByRole("button")
      .filter((b) => b.querySelector("svg.lucide-circle-check") !== null)
      .map((b) => b.getAttribute("aria-label") ?? b.textContent);
    expect(before).toEqual(["Installation", "Connexion Gmail"]);

    fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));

    const aside = nav().closest("aside")!;
    expect(aside).toHaveClass("bg-sidebar", "text-sidebar-foreground", "border-sidebar-border");
    const active = within(nav()).getByRole("button", { name: "Tableau de bord" });
    expect(active).toHaveAttribute("aria-current", "page");
    expect(active).toHaveClass("bg-sidebar-active", "text-sidebar-active-foreground");
    expect(within(nav()).getByRole("button", { name: "Réglages" })).not.toHaveClass(
      "bg-sidebar-active",
    );
    const withCheck = within(nav())
      .getAllByRole("button")
      .filter((b) => b.querySelector('[data-testid="rail-check"]') !== null)
      .map((b) => b.getAttribute("aria-label"));
    expect(withCheck).toEqual(["Installation", "Connexion Gmail"]);
  });

  it("une entrée du rail navigue comme celle du menu déplié", async () => {
    await mountDashboard();
    fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));
    fireEvent.click(within(nav()).getByRole("button", { name: "Réglages" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Réglages" })).toBeVisible();
    expect(within(nav()).getByRole("button", { name: "Réglages" })).toHaveAttribute(
      "aria-current",
      "page",
    );
  });

  it("l'état replié est mémorisé au lancement suivant ; « Déplier le menu » le défait", async () => {
    const first = await mountDashboard();
    fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));
    expect(window.localStorage.getItem("locamail-menu-replie")).toBe("replie");
    first.unmount();

    await mountDashboard();
    expect(nav().closest("aside")).toHaveAttribute("data-collapsed", "true");
    fireEvent.click(screen.getByRole("button", { name: "Déplier le menu" }));
    expect(nav().closest("aside")).toHaveAttribute("data-collapsed", "false");
    expect(screen.getByText("Tri Gmail par IA locale")).toBeVisible();
    expect(window.localStorage.getItem("locamail-menu-replie")).toBe("deplie");
  });

  it("une valeur mémorisée inconnue laisse le menu déplié", async () => {
    window.localStorage.setItem("locamail-menu-replie", "n'importe quoi");
    await mountDashboard();
    expect(nav().closest("aside")).toHaveAttribute("data-collapsed", "false");
  });

  it("« Réduire les animations » : la largeur ne s'anime pas", async () => {
    await mountDashboard();
    expect(nav().closest("aside")).toHaveClass("motion-reduce:transition-none");
    const css = readFileSync(path.resolve(__dirname, "index.css"), "utf8");
    const reduced = css.slice(css.indexOf("@media (prefers-reduced-motion: reduce)"));
    expect(reduced).toContain("transition-duration: 0.01ms !important");
  });
});

describe("AC-079 — le menu se replie et se déplie sans rien déplacer (structure)", () => {
  // jsdom ne fait pas de mise en page : ici la structure qui empêche le saut ; les ordonnées, les
  // abscisses et les lignes de texte image par image sont mesurées sur Chromium
  // (`outputs/lot/evidence/LOT-31/mesures-apres.json`).
  const aside = () =>
    screen.getByRole("navigation", { name: "Navigation principale" }).closest("aside")!;
  const textes = (scope: HTMLElement) => [
    ...within(scope).getAllByTestId("nav-label"),
    screen.getByText("Tri Gmail par IA locale"),
    screen.getByText("Mail", { selector: "em" }).parentElement!,
  ];

  it("aucun texte de la barre ne passe à la ligne : une ligne, rogné par la barre, dans les deux états", async () => {
    await mountDashboard();
    expect(aside()).toHaveClass("overflow-x-hidden");
    for (const etat of ["deplie", "replie"]) {
      if (etat === "replie")
        fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));
      const liste = textes(aside());
      expect(liste).toHaveLength(6);
      for (const t of liste) expect(t).toHaveClass("whitespace-nowrap");
    }
  });

  it("les entrées gardent exactement les mêmes classes de mise en page dans les deux états (icônes immobiles)", async () => {
    await mountDashboard();
    const entrees = () =>
      within(aside())
        .getAllByRole("button")
        .filter((b) => b.closest("nav"));
    const avant = entrees().map((b) => b.className);
    fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));
    const apres = entrees().map((b) => b.className);
    expect(apres).toEqual(avant);
    for (const classes of apres) {
      // Plus de centrage ni de marge qui change selon l'état : l'icône reste dans sa colonne de 47 px.
      expect(classes).not.toContain("justify-center");
      expect(classes).toContain("pl-[13.5px]");
      expect(classes).toContain("overflow-hidden");
    }
  });

  it("l'en-tête a la même hauteur fixe dans les deux états, le logo garde sa taille et sa classe", async () => {
    await mountDashboard();
    const entete = () => aside().firstElementChild as HTMLElement;
    const logo = () => aside().querySelector("svg")!;
    expect(entete()).toHaveClass("h-[88px]");
    const logoAvant = logo().getAttribute("class");
    fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));
    expect(entete()).toHaveClass("h-[88px]");
    expect(logo().getAttribute("class")).toBe(logoAvant);
    expect(logo().parentElement).toHaveClass("pl-[5.5px]");
  });

  it("les textes fondent : visibles et opaques déplié, transparents et masqués aux lecteurs d'écran replié ; délai d'apparition coupé sous mouvement réduit", async () => {
    await mountDashboard();
    for (const t of textes(aside())) {
      expect(t).toHaveClass(
        "opacity-100",
        "delay-100",
        "motion-reduce:delay-0",
        "motion-reduce:transition-none",
      );
      expect(t).toHaveAttribute("aria-hidden", "false");
    }
    fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));
    for (const t of textes(aside())) {
      // Replié : disparition aussitôt (pas de délai), jamais lue par un lecteur d'écran.
      expect(t).toHaveClass("opacity-0", "delay-0");
      expect(t).not.toHaveClass("delay-100");
      expect(t).toHaveAttribute("aria-hidden", "true");
    }
  });

  it("la coche d'étape ne pousse aucune ligne : pastille sur l'icône (rail, fenêtre compacte) ou coche d'extrémité sur une seule ligne", async () => {
    await mountDashboard();
    const entree = within(aside()).getByRole("button", { name: "Installation" });
    const coche = entree.querySelector("svg.lucide-circle-check")!;
    expect(coche).toHaveClass("ml-auto", "shrink-0", "whitespace-nowrap");
    expect(coche).toHaveClass("max-[1023px]:hidden");
    expect(within(entree).getByTestId("rail-check")).toHaveClass("absolute", "min-[1024px]:hidden");
    fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));
    expect(within(entree).getByTestId("rail-check")).not.toHaveClass("min-[1024px]:hidden");
  });

  it("« Réduire les animations » : largeur, textes et bouton sans transition", async () => {
    await mountDashboard();
    expect(aside()).toHaveClass("motion-reduce:transition-none");
    const toggle = screen.getByRole("button", { name: "Replier le menu" });
    expect(toggle).toHaveClass("motion-reduce:transition-none");
    for (const t of textes(aside())) expect(t).toHaveClass("motion-reduce:transition-none");
  });
});

describe("AC-080 — bouton de repli : une icône seule, en haut à droite de la barre", () => {
  const nav = () => screen.getByRole("navigation", { name: "Navigation principale" });
  const toggle = (name: string) => screen.getByRole("button", { name });

  for (const [etat, nom, top] of [
    ["déplié", "Replier le menu", "top-0"],
    ["replié", "Déplier le menu", "top-11"],
  ] as const) {
    it(`menu ${etat} : « ${nom} » est une icône sans texte, de 44 px, nommée et avec infobulle, en tête de barre`, async () => {
      await mountDashboard();
      if (etat === "replié") fireEvent.click(toggle("Replier le menu"));
      const b = toggle(nom);
      expect(b.textContent).toBe("");
      expect(b.querySelector("svg")).not.toBeNull();
      expect(b).toHaveAttribute("aria-label", nom);
      expect(b).toHaveAttribute("title", nom);
      expect(b).toHaveClass("size-11", "absolute", "right-[1.5px]", top);
      // En tête de barre, dans l'en-tête, avant la navigation : jamais dans le pied de barre.
      const aside = nav().closest("aside")!;
      expect(b.parentElement).toBe(aside.firstElementChild);
      expect(b.compareDocumentPosition(nav()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      expect(b).not.toHaveAttribute("tabindex", "-1");
    });
  }

  it("la bascule déplie et replie dans les deux sens, l'icône change, la clé mémorisée est inchangée", async () => {
    await mountDashboard();
    const ouvert = toggle("Replier le menu").querySelector("svg")!.getAttribute("class");
    fireEvent.click(toggle("Replier le menu"));
    expect(window.localStorage.getItem("locamail-menu-replie")).toBe("replie");
    expect(toggle("Déplier le menu").querySelector("svg")!.getAttribute("class")).not.toBe(ouvert);
    expect(toggle("Déplier le menu").querySelector("svg")).toHaveClass("lucide-panel-left-open");
    fireEvent.click(toggle("Déplier le menu"));
    expect(window.localStorage.getItem("locamail-menu-replie")).toBe("deplie");
    expect(toggle("Replier le menu").querySelector("svg")).toHaveClass("lucide-panel-left-close");
  });

  it("plus aucun bouton de repli en bas de la barre : pied de barre sans bouton, un seul bouton de repli", async () => {
    await mountDashboard();
    for (const etat of ["deplie", "replie"]) {
      if (etat === "replie") fireEvent.click(toggle("Replier le menu"));
      const aside = nav().closest("aside")!;
      const pied = aside.lastElementChild as HTMLElement;
      expect(pied).toHaveClass("mt-auto");
      expect(within(pied).queryAllByRole("button")).toHaveLength(0);
      const boutons = within(aside).getAllByRole("button", { name: /(Replier|Déplier) le menu/ });
      expect(boutons).toHaveLength(1);
    }
  });
});

describe("AC-078 — une seule hauteur pour les contrôles d'action, dans les trois apparences", () => {
  for (const apparence of ["peps", "clair", "sombre"] as const) {
    it(`apparence ${apparence} : onglets, Actualiser, bascules, Déplacer vers…, pastille et boutons du mail ont min-h-11, le même rayon et le même texte`, async () => {
      window.localStorage.setItem("locamail-apparence", apparence);
      await mountDashboard();
      expect(root.getAttribute("data-apparence")).toBe(apparence);
      selectFirstMail();
      await screen.findByRole("button", { name: "Préparer une réponse" });
      const pane = readingPane()!;

      const controls: Record<string, HTMLElement> = {
        "À traiter": screen.getByRole("button", { name: /^À traiter, / }),
        "À garder": screen.getByRole("button", { name: /^À garder, / }),
        Lecture: screen.getByRole("button", { name: /^Lecture, / }),
        Actualiser: screen.getByRole("button", { name: "Actualiser" }),
        "Masquer la liste": listToggle(),
        "Masquer le panneau": paneToggle(),
        "Déplacer vers…": within(pane).getByRole("button", { name: /Déplacer vers/ }),
        // Pastille de catégorie du panneau (étiquette, pas un bouton) : le seul « Urgent » du panneau.
        "pastille de catégorie": within(pane).getByText("Urgent"),
        "Préparer une réponse": within(pane).getByRole("button", { name: "Préparer une réponse" }),
        "Lire le mail complet": within(pane).getByRole("button", { name: "Lire le mail complet" }),
      };

      for (const [name, el] of Object.entries(controls)) {
        const classes = el.className.split(/\s+/);
        expect(classes, `${name} : hauteur`).toContain("min-h-11");
        expect(classes, `${name} : jamais la hauteur compacte`).not.toContain("min-h-9");
        expect(classes, `${name} : jamais min-h-6`).not.toContain("min-h-6");
        expect(classes, `${name} : rayon`).toContain("rounded-[var(--radius-button)]");
        expect(classes, `${name} : texte`).toContain("text-base");
        expect(classes, `${name} : texte compact`).not.toContain("text-sm");
        expect(classes, `${name} : texte compact`).not.toContain("text-xs");
        expect(classes, `${name} : pilule figée`).not.toContain("rounded-full");
      }
    });
  }

  it("la pastille « Pas sûr » du panneau a aussi la taille des boutons ; celle des lignes reste compacte", async () => {
    await mountDashboard();
    // Mail à vérifier : boîte « À traiter » (repli du modèle).
    const row = screen.getAllByRole("option").find((o) => within(o).queryByText("Pas sûr"));
    expect(row).toBeDefined();
    const rowBadge = within(row!).getByRole("button", { name: "Pas sûr" });
    expect(rowBadge).toHaveClass("min-h-6", "text-xs", "rounded-full");
    fireEvent.click(row!);

    const paneBadge = within(readingPane()!).getByRole("button", { name: "Pas sûr" });
    expect(paneBadge).toHaveClass("min-h-11", "text-base", "rounded-[var(--radius-button)]");
  });

  it("les badges des lignes de la liste gardent leur taille compacte", async () => {
    await mountDashboard();
    const row = screen.getAllByRole("option")[0]!;
    const badge = within(row).getByText("Urgent");
    expect(badge).toHaveClass("text-xs", "rounded-full", "px-2.5", "py-0.5");
    expect(badge).not.toHaveClass("min-h-11");
  });

  it("la variante `sm` globale n'a pas changé (d'autres écrans l'utilisent)", () => {
    const sm = buttonVariants({ size: "sm" });
    expect(sm).toContain("min-h-9");
    expect(sm).toContain("text-sm");
    expect(sm).toContain("rounded-[var(--radius-button-sm)]");
    expect(buttonVariants({ size: "default" })).toContain("min-h-11");
  });

  it("aucun contrôle d'action du tableau de bord n'est en size=\"sm\" (pas de min-h-9 dans la barre d'outils ni le panneau)", async () => {
    await mountDashboard();
    selectFirstMail();
    await screen.findByRole("button", { name: "Préparer une réponse" });
    const scope = [screen.getByTestId("dashboard-boxes").parentElement!, readingPane()!];
    for (const zone of scope) {
      for (const button of within(zone).getAllByRole("button")) {
        expect(button.className, button.textContent ?? "").not.toContain("min-h-9");
      }
    }
    await waitFor(() => expect(invoke).toHaveBeenCalled());
  });
});
