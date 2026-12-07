import { Menu, X } from "lucide-react";
import { useState } from "react";
import { Link, NavLink, useLocation } from "react-router-dom";

import { Logo } from "@/components/Logo";
import { buttonVariants } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import { ThemeToggle } from "@/theme/ThemeToggle";

const NAV = [
  { href: "/#comment", label: "Comment ça marche" },
  { href: "/#demo", label: "Essayer" },
  { href: "/#compatible", label: "Compatibilité" },
  { href: "/#questions", label: "Questions" },
] as const;

const navLinkClass =
  "inline-flex min-h-11 items-center rounded-lg px-3 text-base font-semibold text-foreground/75 transition-colors hover:bg-secondary hover:text-foreground";

/**
 * En-tête collant à fond PLEIN (pas de verre dépoli — design-system Rule 3.6).
 * Mobile : menu déroulant qui pousse le contenu (pas de calque qui le masque),
 * avec le choix Jour / Nuit à portée de pouce. Sur grand écran, ce choix vit
 * dans le pied de page : l'en-tête ne garde que la navigation et l'action.
 */
export function SiteHeader() {
  const [open, setOpen] = useState(false);
  const location = useLocation();

  // Referme le menu à chaque changement de page (ajustement pendant le rendu,
  // sans effet — https://react.dev/learn/you-might-not-need-an-effect).
  const routeKey = location.pathname + location.hash;
  const [lastRouteKey, setLastRouteKey] = useState(routeKey);
  if (routeKey !== lastRouteKey) {
    setLastRouteKey(routeKey);
    setOpen(false);
  }

  return (
    <header className="sticky top-0 z-40 border-b border-border bg-background">
      <div className="container flex h-[4.5rem] items-center justify-between gap-4">
        <Link to="/" aria-label="LocaMail, accueil" className="rounded-lg">
          <Logo />
        </Link>

        <nav aria-label="Navigation principale" className="hidden items-center gap-1 lg:flex">
          {NAV.map((item) => (
            <a key={item.href} href={item.href} className={navLinkClass}>
              {item.label}
            </a>
          ))}
        </nav>

        <div className="flex items-center gap-2">
          <NavLink to="/telechargement" className={cn(buttonVariants(), "hidden sm:inline-flex")}>
            Télécharger
          </NavLink>
          <button
            type="button"
            aria-expanded={open}
            aria-controls="menu-mobile"
            onClick={() => setOpen((v) => !v)}
            className={cn(buttonVariants({ variant: "outline" }), "px-3 lg:hidden")}
          >
            {open ? <X aria-hidden="true" className="h-5 w-5" /> : <Menu aria-hidden="true" className="h-5 w-5" />}
            Menu
          </button>
        </div>
      </div>

      <div id="menu-mobile" hidden={!open} className="border-t border-border bg-background lg:hidden">
        <nav aria-label="Navigation mobile" className="container flex flex-col gap-1 py-4">
          {NAV.map((item) => (
            <a key={item.href} href={item.href} className={cn(navLinkClass, "text-lg")} onClick={() => setOpen(false)}>
              {item.label}
            </a>
          ))}
          <Link
            to="/telechargement"
            className={cn(buttonVariants({ size: "lg" }), "mt-2 sm:hidden")}
          >
            Télécharger LocaMail
          </Link>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <span className="text-base font-semibold text-muted-foreground">Apparence :</span>
            <ThemeToggle />
          </div>
        </nav>
      </div>
    </header>
  );
}
