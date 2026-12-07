import type { ReactNode } from "react";
import { Link } from "react-router-dom";

import { SITE_CONFIG } from "@/config";

/**
 * Mentions légales (obligation d'identification de l'éditeur et de
 * l'hébergeur — voir service-public.gouv.fr, fiche F37351). Les valeurs
 * d'identité viennent de `SITE_CONFIG`, alignées sur `../PRIVACY.md`.
 */
const MISE_A_JOUR = "7 décembre 2026";

function Bloc({ titre, children }: { titre: string; children: ReactNode }) {
  return (
    <section className="border-t border-border py-7">
      <h2 className="text-2xl font-semibold">{titre}</h2>
      <div className="mt-3 space-y-2 text-muted-foreground">{children}</div>
    </section>
  );
}

const lien = "font-semibold text-foreground underline underline-offset-4 hover:text-primary-ink";

export default function LegalNotice() {
  return (
    <article className="container max-w-3xl py-16">
      <p className="mb-3 text-sm font-semibold uppercase tracking-[0.14em] text-primary-ink">Informations légales</p>
      <h1 className="text-4xl font-semibold sm:text-5xl">Mentions légales</h1>
      <p className="mt-4 text-base text-muted-foreground">Dernière mise à jour : {MISE_A_JOUR}</p>

      <div className="mt-10">
        <Bloc titre="Éditeur du site et de l’application">
          <p>
            Le site locamail.fr et l’application {SITE_CONFIG.productName} sont édités par{" "}
            <strong className="text-foreground">{SITE_CONFIG.publisherName}</strong>, personne physique établie en
            France.
          </p>
          <p>
            Contact :{" "}
            <a href={`mailto:${SITE_CONFIG.contactEmail}`} className={lien}>
              {SITE_CONFIG.contactEmail}
            </a>
          </p>
          <p>Directeur de la publication : {SITE_CONFIG.publisherName}.</p>
        </Bloc>

        <Bloc titre="Hébergement">
          <p>
            OVH SAS, 2 rue Kellermann, 59100 Roubaix, France (hébergement mutualisé) —{" "}
            <a href="https://www.ovhcloud.com" className={lien}>
              www.ovhcloud.com
            </a>
          </p>
          <p>
            Le site, la vérification anti-robot avant téléchargement et le compteur d’installation sont hébergés par OVH,
            en France. Le fichier d’installation de l’application est publié sur GitHub (GitHub, Inc., États-Unis), dans
            les Releases du dépôt public de {SITE_CONFIG.productName} : c’est GitHub qui le sert au visiteur.
          </p>
        </Bloc>

        <Bloc titre="Données personnelles et cookies">
          <p>
            Ce site ne pose aucun cookie et ne mesure pas l’audience. Le traitement des données, y compris le
            téléchargement de l’application, est décrit dans la{" "}
            <Link to="/confidentialite" className={lien}>
              politique de confidentialité
            </Link>
            .
          </p>
        </Bloc>

        <Bloc titre="Propriété intellectuelle">
          <p>
            Le code de {SITE_CONFIG.productName} est publié sous licence source-available PolyForm Internal Use 1.0.0,
            avec une permission additionnelle d’usage personnel. Ce n’est pas un logiciel open source. Licence
            commerciale sur demande à l’adresse de contact ci-dessus.
          </p>
          <p>
            Mac et macOS sont des marques d’Apple Inc., déposées aux États-Unis et dans d’autres pays. Gmail et Google
            Workspace sont des marques de Google LLC. {SITE_CONFIG.productName} n’est ni affilié à Apple ni à Google, ni
            approuvé par eux.
          </p>
          <p>
            Polices de caractères : Fraunces et Atkinson Hyperlegible Next, sous licence SIL Open Font License 1.1,
            hébergées sur ce site.
          </p>
        </Bloc>
      </div>
    </article>
  );
}
