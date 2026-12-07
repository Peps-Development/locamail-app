import { Check } from "lucide-react";
import { Link } from "react-router-dom";

import { LogoMark } from "@/components/Logo";
import { Reveal } from "@/components/Reveal";
import { isDeploymentPlaceholder, SITE_CONFIG } from "@/config";
import { GatedDownloadButton } from "@/download/GatedDownloadButton";

const SANS = ["Sans compte", "Sans paiement", "Sans connexion obligatoire"] as const;

/** Nom de fichier de repli si la réponse serveur n'en précise pas (voir `useGatedDownload`). */
const ARTEFACT_NOM_REPLI = "LocaMail.dmg";

const CONFIGURATION_REQUISE = [
  "Un Mac avec puce Apple (M1, M2, M3, M4…)",
  "16 Go de mémoire ou plus",
  "Environ 15 Go d’espace libre",
  "macOS 14 Sonoma ou plus récent, avec FileVault activé",
] as const;

const ENSUITE = [
  {
    titre: "Ouvrez le fichier",
    texte:
      "Il se trouve dans votre dossier Téléchargements et s’appelle LocaMail.dmg. Double-cliquez dessus.",
  },
  {
    titre: "Glissez LocaMail dans Applications",
    texte:
      "Une petite fenêtre s’ouvre : faites glisser l’icône LocaMail sur le dossier Applications.",
  },
  {
    titre: "Ouvrez LocaMail",
    texte:
      "Depuis le Launchpad ou le dossier Applications. L’application est vérifiée par Apple : elle s’ouvre normalement.",
  },
  {
    titre: "Suivez les trois boutons",
    texte: "Installer mon IA locale, Connecter mon Gmail, Récupérer mes mails. C’est tout.",
  },
] as const;

export default function Download() {
  return (
    <div className="overflow-x-clip">
      <section className="paper-grain">
        <div className="container grid gap-12 py-14 md:py-20 lg:grid-cols-[1.2fr_1fr] lg:items-start">
          <header className="space-y-6">
            <p className="inline-flex items-center gap-2 rounded-full border border-border bg-card px-3.5 py-1 text-sm font-semibold text-muted-foreground shadow-xs">
              <span aria-hidden="true" className="h-2 w-2 rounded-full bg-primary" />
              Bêta publique gratuite · version {SITE_CONFIG.appVersion}
            </p>
            <h1 className="text-[2.6rem] font-semibold leading-[1.05] [hyphens:manual] sm:text-[3.5rem]">
              Téléchargement direct<span className="display-italic">, sans détour.</span>
            </h1>
            <p className="max-w-xl text-xl text-muted-foreground">
              Le même fichier pour tout le monde. Aucun compte à créer, aucun paiement, aucune
              adresse à laisser.
            </p>
            <ul className="flex flex-wrap gap-x-6 gap-y-2 text-base font-semibold">
              {SANS.map((item) => (
                <li key={item} className="flex items-center gap-2">
                  <Check aria-hidden="true" className="h-5 w-5 text-success" strokeWidth={2.5} />
                  {item}
                </li>
              ))}
            </ul>
          </header>

          {/* Ticket de téléchargement */}
          <section
            aria-label="Télécharger"
            className="relative rounded-3xl border border-border bg-card p-6 shadow-lift sm:p-8"
          >
            <div aria-hidden="true" className="stamp absolute -top-7 right-4">
              <div className="stamp-edge bg-card">
                <div className="grid h-20 w-16 place-items-center bg-primary">
                  <LogoMark className="h-10 w-10" />
                </div>
              </div>
            </div>
            <p className="pr-20 font-display text-2xl font-semibold">
              {SITE_CONFIG.productName} pour Mac
            </p>
            <p className="mb-6 mt-1 pr-20 text-base text-muted-foreground">
              Fichier .dmg pour Mac à puce Apple
            </p>
            {/*
              Turnstile (REQ-039, LOT-V2-13) : le bouton ne pointe pas vers une
              URL d'artefact connue du client — l'emplacement réel du fichier
              n'existe à aucun moment dans ce bundle (voir
              `site/functions/verify-turnstile.ts` et `site/README.md`).
            */}
            <GatedDownloadButton
              productName={SITE_CONFIG.productName}
              artifactFilenameFallback={ARTEFACT_NOM_REPLI}
            />
            <p className="mt-5 text-sm text-muted-foreground">
              Une vérification anti-robot invisible (Cloudflare Turnstile), sans cookie de suivi,
              précède le téléchargement — voir la{" "}
              <Link
                to="/confidentialite"
                className="font-semibold text-foreground underline underline-offset-4"
              >
                politique de confidentialité
              </Link>
              .
            </p>
            <p className="mt-3 rounded-xl bg-secondary p-3 text-sm">
              <strong>Bêta limitée à 100 testeurs</strong> pendant que Google vérifie l’application.
              Pendant cette période, Google vous demandera de reconnecter votre Gmail environ une
              fois par semaine.
            </p>
          </section>
        </div>
      </section>

      <section aria-labelledby="config-titre" className="border-y border-border bg-secondary">
        <div className="container grid gap-8 py-14 md:grid-cols-[1fr_1.4fr] md:items-center">
          <div>
            <h2 id="config-titre" className="text-[2rem] font-semibold leading-[1.12]">
              Ce qu’il vous <span className="display-italic">faut</span>
            </h2>
            <p className="mt-3 text-lg text-muted-foreground">
              Un doute ?{" "}
              <a
                href="/#compatible"
                className="font-semibold text-foreground underline underline-offset-4"
              >
                Vérifiez en une minute si votre Mac est compatible
              </a>
              .
            </p>
          </div>
          <ul className="grid gap-3 sm:grid-cols-2">
            {CONFIGURATION_REQUISE.map((item) => (
              <li
                key={item}
                className="flex items-start gap-3 rounded-2xl border border-border bg-card p-4 text-lg shadow-xs"
              >
                <Check aria-hidden="true" className="mt-1 h-5 w-5 shrink-0 text-success" />
                {item}
              </li>
            ))}
          </ul>
        </div>
      </section>

      <section aria-labelledby="ensuite-titre" className="container py-16 md:py-24">
        <h2
          id="ensuite-titre"
          className="text-[2rem] font-semibold leading-[1.12] sm:text-[2.6rem]"
        >
          Et ensuite ? <span className="display-italic">Quatre gestes.</span>
        </h2>
        <ol className="mt-12 grid gap-6 sm:grid-cols-2 lg:grid-cols-4">
          {ENSUITE.map((etape, i) => (
            <li key={etape.titre}>
              <Reveal
                delay={i * 80}
                className="h-full rounded-2xl border border-border bg-card p-6 shadow-xs"
              >
                <span
                  aria-hidden="true"
                  className="grid h-10 w-10 place-items-center rounded-full bg-primary-soft font-display text-lg font-semibold text-primary-ink"
                >
                  {i + 1}
                </span>
                <h3 className="mt-4 text-xl font-semibold leading-snug">{etape.titre}</h3>
                <p className="mt-2 text-lg text-muted-foreground">{etape.texte}</p>
              </Reveal>
            </li>
          ))}
        </ol>
      </section>

      {!isDeploymentPlaceholder(SITE_CONFIG.sourceRepoUrl) && (
        <section aria-labelledby="code-titre" className="container pb-20">
          <div className="rounded-2xl border border-border bg-card p-6 sm:p-8">
            <h2 id="code-titre" className="text-2xl font-semibold">
              Préférez lire le code d’abord ?
            </h2>
            <p className="mt-2 max-w-3xl text-lg text-muted-foreground">
              {SITE_CONFIG.productName} est publié en{" "}
              <strong className="text-foreground">source-available</strong> (PolyForm Internal Use
              1.0.0, usage personnel autorisé, licence commerciale sur demande) : pas open source,
              mais lisible par tous.{" "}
              <a
                href={SITE_CONFIG.sourceRepoUrl}
                className="font-semibold text-foreground underline underline-offset-4"
              >
                Consultez le dépôt
              </a>
              .
            </p>
          </div>
        </section>
      )}
    </div>
  );
}
