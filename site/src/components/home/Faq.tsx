import { Plus } from "lucide-react";
import type { ReactNode } from "react";

import { isDeploymentPlaceholder, SITE_CONFIG } from "@/config";

/**
 * Questions fréquentes, en langage courant. `<details>` natif : accessible au
 * clavier et aux lecteurs d'écran sans JavaScript. Chaque réponse est
 * vérifiée contre SPEC-V2 / LICENSE / PRIVACY.md — rien n'est promis que
 * l'app ne fasse pas.
 */
const QUESTIONS: { q: string; a: ReactNode }[] = [
  {
    q: "Est-ce vraiment gratuit ?",
    a: "Oui. Pas d’abonnement, pas de compte à créer, pas de carte bancaire. LocaMail est gratuit pour votre usage personnel. Seules les entreprises qui voudraient le revendre ou le proposer à leurs clients ont besoin d’une licence commerciale.",
  },
  {
    q: "Faut-il s’y connaître en informatique ?",
    a: "Non. Une fois LocaMail ouvert, tout tient en trois boutons : installer l’IA, connecter Gmail, récupérer vos mails. Aucune ligne de commande, aucun réglage compliqué.",
  },
  {
    q: "Qui peut lire mes mails ?",
    a: "Vous, et personne d’autre. L’IA tourne sur votre Mac : vos mails ne sont envoyés ni à nous, ni à une entreprise d’intelligence artificielle. LocaMail ne parle qu’à Gmail (pour lire vos mails et déposer vos brouillons) et télécharge son IA une seule fois, à l’installation.",
  },
  {
    q: "LocaMail peut-il envoyer un mail à ma place ?",
    a: "Jamais. Il prépare un brouillon, que vous relisez et modifiez. L’envoi, c’est vous qui le faites, depuis Gmail. Cette interdiction est inscrite dans le code de l’application elle-même.",
  },
  {
    q: "Comment fait-il pour écrire « comme moi » ?",
    a: "Au premier lancement, LocaMail lit vos 300 derniers mails envoyés pour retenir votre ton, vos formules de politesse, la longueur de vos messages. Il n’en garde qu’un petit portrait de votre style, sur votre Mac ; les mails eux-mêmes ne sont pas conservés.",
  },
  {
    q: "Ça marche avec Outlook, Orange, Yahoo… ?",
    a: "Pas pour l’instant : LocaMail fonctionne avec Gmail, que votre adresse se termine par @gmail.com ou par le nom de votre entreprise (Google Workspace).",
  },
  {
    q: "Et sur un PC Windows ou un iPhone ?",
    a: "Pour le moment, LocaMail existe uniquement pour les Mac récents (puce Apple). Une version Windows, puis Linux, est prévue plus tard.",
  },
  {
    q: "Combien de temps dure l’installation ?",
    a: "Le plus long est de télécharger l’IA (environ 6 Go), une seule fois. Selon votre connexion, comptez de quelques minutes à une demi-heure. Ensuite, LocaMail démarre en quelques secondes.",
  },
  {
    q: "Pourquoi une bêta limitée à 100 personnes ?",
    a: "Google vérifie toute application qui accède à Gmail. Tant que cette vérification est en cours, LocaMail est limité à 100 testeurs, et Google vous demandera de reconnecter votre compte environ une fois par semaine. C’est normal, et cela disparaîtra à la fin de la vérification.",
  },
  {
    q: "Et si je veux arrêter ?",
    a: "Dans les Réglages de LocaMail, un bouton « Désinstaller LocaMail » retire l’IA et efface toutes les données que l’application avait gardées sur votre Mac. Vos mails, eux, restent dans Gmail, intacts.",
  },
  {
    q: "Peut-on voir comment c’est fait ?",
    a: (
      <>
        {isDeploymentPlaceholder(SITE_CONFIG.sourceRepoUrl) ? (
          <>
            Bientôt. Le code de LocaMail sera consultable par tous à l’ouverture de son dépôt public
            (« source-available » : on pourra le lire, mais ce n’est pas un logiciel libre au sens « open source »).
          </>
        ) : (
          <>
            Oui. Le code de LocaMail est consultable par tous (« source-available » : on peut le lire, mais ce n’est
            pas un logiciel libre au sens « open source »).{" "}
            <a href={SITE_CONFIG.sourceRepoUrl} className="font-semibold text-foreground underline underline-offset-4">
              Voir le code source
            </a>
            .
          </>
        )}
      </>
    ),
  },
];

export function Faq() {
  return (
    <div className="divide-y divide-border border-y border-border">
      {QUESTIONS.map(({ q, a }) => (
        <details key={q} className="group">
          <summary className="flex min-h-16 cursor-pointer list-none items-center justify-between gap-6 py-5 text-left text-lg font-semibold leading-snug transition-colors hover:text-primary-ink sm:text-xl [&::-webkit-details-marker]:hidden">
            {q}
            <span className="grid h-9 w-9 shrink-0 place-items-center rounded-full border border-border text-foreground transition-transform duration-200 group-open:rotate-45">
              <Plus aria-hidden="true" className="h-5 w-5" />
            </span>
          </summary>
          <div className="max-w-[65ch] pb-6 pr-12 text-muted-foreground">{a}</div>
        </details>
      ))}
    </div>
  );
}
