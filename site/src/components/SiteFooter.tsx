import { Link } from "react-router-dom";

import { Logo } from "@/components/Logo";
import { isDeploymentPlaceholder, SITE_CONFIG } from "@/config";
import { ThemeToggle } from "@/theme/ThemeToggle";

const linkClass = "text-inkband-muted transition-colors hover:text-inkband-foreground hover:underline";

/**
 * Pied de page : identité de l'éditeur et contact (Stanford Web Credibility
 * Guidelines #2 et #5), liens légaux, version publiée, rappel de séparation
 * stricte des données (REQ-042) et licence (REQ-043 — « source-available »,
 * jamais « open source »). Le lien « Code source » n'apparaît que lorsque
 * l'URL du dépôt public est renseignée (jamais de lien mort).
 */
export function SiteFooter() {
  const year = new Date().getFullYear();
  const showSource = !isDeploymentPlaceholder(SITE_CONFIG.sourceRepoUrl);

  return (
    <footer className="bg-inkband text-inkband-foreground">
      <div className="container grid gap-10 py-14 sm:grid-cols-2 lg:grid-cols-[1.6fr_1fr_1fr_1fr]">
        <div className="space-y-4">
          <Logo />
          <p className="max-w-sm text-base text-inkband-muted">
            Une IA qui range votre boîte Gmail et prépare vos réponses, sans jamais quitter votre Mac.
          </p>
          <p className="text-sm text-inkband-muted">
            Version bêta {SITE_CONFIG.appVersion} · Aucun compte, aucun paiement, aucun cookie sur ce site.
          </p>
        </div>

        <nav aria-label="Produit" className="space-y-3">
          <p className="text-sm font-semibold uppercase tracking-[0.14em]">Produit</p>
          <ul className="space-y-2 text-base">
            <li>
              <Link to="/telechargement" className={linkClass}>
                Téléchargement
              </Link>
            </li>
            <li>
              <a href="/#comment" className={linkClass}>
                Comment ça marche
              </a>
            </li>
            <li>
              <a href="/#questions" className={linkClass}>
                Questions fréquentes
              </a>
            </li>
            {showSource && (
              <li>
                <a href={SITE_CONFIG.sourceRepoUrl} className={linkClass}>
                  Code source
                </a>
              </li>
            )}
          </ul>
        </nav>

        <nav aria-label="Informations légales" className="space-y-3">
          <p className="text-sm font-semibold uppercase tracking-[0.14em]">Légal</p>
          <ul className="space-y-2 text-base">
            <li>
              <Link to="/mentions-legales" className={linkClass}>
                Mentions légales
              </Link>
            </li>
            <li>
              <Link to="/confidentialite" className={linkClass}>
                Confidentialité
              </Link>
            </li>
          </ul>
        </nav>

        <div className="space-y-3">
          <p className="text-sm font-semibold uppercase tracking-[0.14em]">Contact</p>
          <p className="text-base">
            <a href={`mailto:${SITE_CONFIG.contactEmail}`} className={linkClass}>
              {SITE_CONFIG.contactEmail}
            </a>
          </p>
          <p className="text-sm text-inkband-muted">Questions, données personnelles, licence commerciale.</p>
        </div>
      </div>

      <div className="container flex flex-col gap-4 border-t border-inkband-foreground/15 py-6 text-sm text-inkband-muted lg:flex-row lg:items-center lg:justify-between">
        <div className="space-y-1">
          <p>
            © {year} {SITE_CONFIG.publisherName}. {SITE_CONFIG.productName} est un logiciel source-available (PolyForm
            Internal Use 1.0.0), pas open source.
          </p>
          <p>
            {SITE_CONFIG.productName} ne reçoit jamais le contenu de vos mails ni leurs métadonnées. Mac et macOS sont
            des marques d’Apple Inc. ; Gmail est une marque de Google LLC.
          </p>
        </div>
        <ThemeToggle className="hidden self-start lg:inline-flex lg:self-auto" />
      </div>
    </footer>
  );
}
