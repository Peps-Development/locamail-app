import { Link } from "react-router-dom";

import { LogoMark } from "@/components/Logo";
import { buttonVariants } from "@/components/ui/button";

export default function NotFound() {
  return (
    <div className="container flex max-w-2xl flex-col items-center gap-6 py-24 text-center">
      <div aria-hidden="true" className="stamp">
        <div className="stamp-edge bg-card">
          <div className="grid h-28 w-24 place-items-center bg-primary">
            <LogoMark className="h-14 w-14" />
          </div>
        </div>
      </div>
      <p className="text-sm font-semibold uppercase tracking-[0.14em] text-primary-ink">Erreur 404</p>
      <h1 className="text-4xl font-semibold sm:text-5xl">Cette lettre s’est égarée.</h1>
      <p className="text-xl text-muted-foreground">
        La page que vous cherchez n’existe pas ou plus. Pas d’inquiétude : on vous ramène à la maison.
      </p>
      <Link to="/" className={buttonVariants({ size: "lg" })}>
        Retour à l’accueil
      </Link>
    </div>
  );
}
