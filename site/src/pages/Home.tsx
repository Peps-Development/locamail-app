import { ArrowDown, Check } from "lucide-react";
import type { ReactNode } from "react";
import { Link } from "react-router-dom";

import { Faq } from "@/components/home/Faq";
import { InboxDemo } from "@/components/home/InboxDemo";
import { MacChecker } from "@/components/home/MacChecker";
import { FlowDiagram } from "@/components/illustrations/FlowDiagram";
import { HeroScene } from "@/components/illustrations/HeroScene";
import { AppButtonMock, ConnectArt, InstallArt, SortArt } from "@/components/illustrations/StepArt";
import { LogoMark } from "@/components/Logo";
import { buttonVariants } from "@/components/ui/button";
import { Reveal } from "@/components/Reveal";
import { SITE_CONFIG } from "@/config";
import { cn } from "@/lib/utils";

const REASSURANCES = ["Gratuit", "Sans compte", "Rien n’est envoyé sans vous"] as const;

const ETAPES = [
  {
    bouton: "Installer mon IA locale",
    titre: "Installez l’assistant",
    texte: "LocaMail installe son IA directement sur votre Mac. Vous n’avez rien à régler : une barre vous montre où il en est.",
    Art: InstallArt,
  },
  {
    bouton: "Connecter mon Gmail",
    titre: "Reliez votre Gmail",
    texte: "Google vous demande votre accord, comme pour n’importe quelle application. LocaMail peut lire vos mails et préparer des brouillons — jamais envoyer.",
    Art: ConnectArt,
  },
  {
    bouton: "Récupérer mes mails",
    titre: "Laissez-le ranger",
    texte: "Vos mails arrivent triés dans trois casiers, chacun avec un résumé en une phrase. Il ne vous reste qu’à les lire.",
    Art: SortArt,
  },
] as const;

const PROMESSES = [
  {
    titre: "Vos mails restent chez vous.",
    texte: "L’intelligence artificielle tourne sur votre Mac, pas sur nos serveurs — nous n’en avons d’ailleurs pas pour vos mails.",
  },
  {
    titre: "Rien ne part sans votre accord.",
    texte: "LocaMail prépare des brouillons. Il n’envoie jamais un mail tout seul : c’est inscrit dans son code.",
  },
  {
    titre: "Ni compte, ni abonnement.",
    texte: "Vous téléchargez, vous installez, c’est tout. Pas d’adresse à laisser, pas de carte bancaire.",
  },
  {
    titre: "Vous gardez la main.",
    texte: "Un mail mal rangé se déplace en un clic, et LocaMail retient la leçon. Un bouton suffit pour tout désinstaller.",
  },
] as const;

/** Sur-titre de section : texte simple, sans pastille ni cadre. */
function SectionLabel({ children }: { children: ReactNode }) {
  return <p className="mb-3 text-sm font-semibold uppercase tracking-[0.14em] text-primary-ink">{children}</p>;
}

/** Échelle typographique unique des titres de section (H2). */
const H2 = "text-[2rem] font-semibold leading-[1.12] sm:text-[2.6rem]";
/** Texte d'introduction sous un H2. */
const LEAD = "mt-4 text-xl text-muted-foreground";

function DownloadCta({ className = "" }: { className?: string }) {
  return (
    <Link to="/telechargement" className={cn(buttonVariants({ size: "lg" }), className)}>
      Télécharger {SITE_CONFIG.productName}
    </Link>
  );
}

export default function Home() {
  return (
    <div className="overflow-x-clip">
      {/* ——— Hero : asymétrique, un seul CTA fort + lien d'ancre discret ——— */}
      <section className="paper-grain relative">
        <div className="container grid items-center gap-10 pb-16 pt-10 md:pt-16 lg:grid-cols-[1.05fr_1fr] lg:gap-6 lg:pb-24">
          <div>
            <p className="mb-6 inline-flex items-center gap-2 rounded-full border border-border bg-card px-3.5 py-1 text-sm font-semibold text-muted-foreground shadow-xs">
              <span aria-hidden="true" className="h-2 w-2 rounded-full bg-primary" />
              {SITE_CONFIG.productName} pour Mac · Bêta gratuite
            </p>
            <h1 className="text-[2.6rem] font-semibold leading-[1.04] sm:text-6xl lg:text-[4.25rem]">
              Vos mails Gmail, <span className="display-italic">triés chez vous.</span>
            </h1>
            <p className="mt-6 max-w-[34rem] text-xl leading-relaxed text-muted-foreground">
              {SITE_CONFIG.productName} range votre boîte mail et vous prépare des réponses qui vous ressemblent.
              Tout se passe sur votre Mac : vos mails ne partent nulle part.
            </p>
            <div className="mt-8 flex flex-wrap items-center gap-3">
              <DownloadCta />
              <a href="#comment" className={buttonVariants({ variant: "outline", size: "lg" })}>
                Voir comment ça marche
                <ArrowDown aria-hidden="true" />
              </a>
            </div>
            <ul className="mt-7 flex flex-wrap gap-x-6 gap-y-2 text-base font-semibold">
              {REASSURANCES.map((r) => (
                <li key={r} className="flex items-center gap-2">
                  <Check aria-hidden="true" className="h-5 w-5 text-success" strokeWidth={2.5} />
                  {r}
                </li>
              ))}
            </ul>
            <p className="mt-3 text-sm text-muted-foreground">
              Version bêta {SITE_CONFIG.appVersion} · Mac à puce Apple, macOS 14 Sonoma ou plus récent
            </p>
          </div>
          <HeroScene className="mx-auto h-auto w-full max-w-[600px]" />
        </div>
      </section>

      {/* ——— Le constat : bandeau inversé, éditorial ——— */}
      <section aria-labelledby="constat-titre" className="bg-inkband text-inkband-foreground">
        <div className="container py-20 md:py-28">
          <Reveal>
            <h2 id="constat-titre" className={cn(H2, "max-w-4xl")}>
              Votre boîte déborde. Mais confier vos mails à une IA en ligne, c’est les{" "}
              <span className="display-italic">envoyer chez quelqu’un d’autre.</span>
            </h2>
          </Reveal>
          <div className="mt-12 grid gap-6 md:grid-cols-2">
            <Reveal className="rounded-3xl border border-inkband-foreground/15 p-6 sm:p-8">
              <p className="text-sm font-semibold uppercase tracking-[0.14em] text-inkband-muted">Une IA en ligne classique</p>
              <div className="my-5 rounded-2xl bg-background p-3 text-foreground">
                <FlowDiagram variant="cloud" />
              </div>
              <p className="text-lg text-inkband-muted">
                Chaque mail est copié vers les ordinateurs d’une entreprise pour y être analysé. Vous ne savez pas
                vraiment qui le lit, ni combien de temps il y reste.
              </p>
            </Reveal>
            <Reveal delay={120} className="rounded-3xl border border-inkband-accent/60 bg-inkband-foreground/[0.04] p-6 sm:p-8">
              <p className="text-sm font-semibold uppercase tracking-[0.14em] text-inkband-accent">Avec LocaMail</p>
              <div className="my-5 rounded-2xl bg-background p-3 text-foreground">
                <FlowDiagram variant="local" />
              </div>
              <p className="text-lg">
                L’IA vit dans votre Mac. Elle lit, trie et rédige <strong>sur place</strong>. Vos mails ne quittent
                jamais la maison.
              </p>
            </Reveal>
          </div>
        </div>
      </section>

      {/* ——— Comment ça marche : 3 clics, une route postale ——— */}
      <section id="comment" aria-labelledby="comment-titre" className="container py-20 md:py-28">
        <Reveal className="max-w-3xl">
          <SectionLabel>Comment ça marche</SectionLabel>
          <h2 id="comment-titre" className={H2}>
            Trois clics, <span className="display-italic">et c’est rangé.</span>
          </h2>
          <p className={LEAD}>
            Pas de réglages, pas de jargon. Une fois LocaMail ouvert, vous ne verrez que ces trois boutons, l’un après
            l’autre.
          </p>
        </Reveal>

        <div className="relative mt-14">
          <div aria-hidden="true" className="absolute left-0 right-0 top-[1.375rem] hidden border-t border-border lg:block" />
          <ol className="relative grid gap-12 lg:grid-cols-3 lg:gap-10">
          {ETAPES.map(({ bouton, titre, texte, Art }, i) => (
            <li key={bouton} className="relative">
              <Reveal delay={i * 100} className="flex flex-col items-start gap-4">
                <span
                  aria-hidden="true"
                  className="grid h-11 w-11 place-items-center rounded-full border border-border bg-card font-display text-xl font-semibold text-primary-ink shadow-xs"
                >
                  {i + 1}
                </span>
                <h3 className="mt-2 text-2xl font-semibold">
                  <span className="sr-only">Étape {i + 1} : </span>
                  {titre}
                </h3>
                <AppButtonMock done={i < 2}>{bouton}</AppButtonMock>
                <p className="max-w-sm text-lg text-muted-foreground">{texte}</p>
                <Art />
              </Reveal>
            </li>
          ))}
          </ol>
        </div>
      </section>

      {/* ——— Démonstration interactive ——— */}
      <section id="demo" aria-labelledby="demo-titre" className="border-y border-border bg-secondary">
        <div className="container grid gap-12 py-20 md:py-28 lg:grid-cols-[1fr_1.6fr] lg:items-center">
          <Reveal>
            <SectionLabel>Essayez, ici même</SectionLabel>
            <h2 id="demo-titre" className={H2}>
              Un coup d’œil, <span className="display-italic">et vous savez quoi faire.</span>
            </h2>
            <p className={LEAD}>
              Cliquez sur un casier, ouvrez un mail, puis demandez une réponse. C’est exactement ce que vous verrez
              dans l’application.
            </p>
            <p className="mt-4 text-base text-muted-foreground">
              Démonstration avec des mails inventés : rien de ce que vous faites ici ne quitte cette page.
            </p>
          </Reveal>
          <Reveal delay={120}>
            <InboxDemo />
          </Reveal>
        </div>
      </section>

      {/* ——— Promesses : une lettre signée, pas une grille de cartes ——— */}
      <section aria-labelledby="promesses-titre" className="container py-20 md:py-28">
        <div className="grid gap-12 lg:grid-cols-[1fr_1.25fr] lg:items-start">
          <Reveal className="lg:sticky lg:top-28">
            <SectionLabel>Nos engagements</SectionLabel>
            <h2 id="promesses-titre" className={H2}>
              Noir sur blanc, <span className="display-italic">et signé.</span>
            </h2>
            <p className={cn(LEAD, "max-w-md")}>
              La confiance ne se décrète pas. Alors voici, simplement, ce que LocaMail fait — et ce qu’il ne fera
              jamais.
            </p>
          </Reveal>

          <Reveal delay={120}>
            <article className="relative rounded-3xl border border-border bg-card p-7 shadow-lift sm:p-12">
              <div aria-hidden="true" className="stamp absolute -top-5 right-6 sm:right-10">
                <div className="stamp-edge bg-card">
                  <div className="grid h-[4.5rem] w-14 place-items-center bg-primary">
                    <LogoMark className="h-9 w-9" />
                  </div>
                </div>
              </div>
              <ol className="space-y-7">
                {PROMESSES.map((p, i) => (
                  <li key={p.titre} className="flex gap-4">
                    <span aria-hidden="true" className="w-6 shrink-0 pt-0.5 font-display text-xl font-semibold text-primary-ink">
                      {i + 1}.
                    </span>
                    <div>
                      <p className="font-display text-xl font-semibold leading-snug">{p.titre}</p>
                      <p className="mt-1 text-lg text-muted-foreground">{p.texte}</p>
                    </div>
                  </li>
                ))}
              </ol>
              <div className="mt-10 border-t border-border pt-5">
                <p className="font-display text-xl italic">{SITE_CONFIG.publisherName}</p>
                <p className="text-base text-muted-foreground">Éditeur de {SITE_CONFIG.productName}</p>
              </div>
            </article>
          </Reveal>
        </div>
      </section>

      {/* ——— Compatibilité ——— */}
      <section id="compatible" aria-labelledby="compatible-titre" className="border-y border-border bg-secondary">
        <div className="container grid gap-12 py-20 md:py-28 lg:grid-cols-[1fr_1.3fr] lg:items-center">
          <Reveal>
            <SectionLabel>Avant de télécharger</SectionLabel>
            <h2 id="compatible-titre" className={H2}>
              Mon Mac est‑il <span className="display-italic">compatible ?</span>
            </h2>
            <p className={LEAD}>
              Trois petites questions, une minute. On vous montre exactement où trouver chaque réponse.
            </p>
          </Reveal>
          <Reveal delay={120}>
            <MacChecker />
          </Reveal>
        </div>
      </section>

      {/* ——— Questions ——— */}
      <section id="questions" aria-labelledby="questions-titre" className="container py-20 md:py-28">
        <div className="grid gap-12 lg:grid-cols-[1fr_2fr]">
          <Reveal>
            <SectionLabel>Questions fréquentes</SectionLabel>
            <h2 id="questions-titre" className={H2}>
              Vos questions, <span className="display-italic">nos réponses.</span>
            </h2>
            <p className="mt-4 text-lg text-muted-foreground">
              Une autre question ? Écrivez-nous à{" "}
              <a
                href={`mailto:${SITE_CONFIG.contactEmail}`}
                className="font-semibold text-foreground underline underline-offset-4 hover:text-primary-ink"
              >
                {SITE_CONFIG.contactEmail}
              </a>
              .
            </p>
          </Reveal>
          <Reveal delay={120}>
            <Faq />
          </Reveal>
        </div>
      </section>

      {/* ——— Clôture : un seul CTA ——— */}
      <section aria-labelledby="fin-titre" className="container pb-24">
        <Reveal>
          <div className="rounded-3xl bg-inkband px-6 py-14 text-inkband-foreground shadow-lift sm:px-14 sm:py-16">
            <div className="max-w-2xl">
              <h2 id="fin-titre" className={H2}>
                Votre courrier, <span className="display-italic">à la maison.</span>
              </h2>
              <p className="mt-4 text-xl text-inkband-muted">Téléchargement direct. Sans compte. Sans paiement.</p>
              <DownloadCta className="mt-8" />
            </div>
          </div>
        </Reveal>
      </section>
    </div>
  );
}
