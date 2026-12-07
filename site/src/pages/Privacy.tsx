import { Link } from "react-router-dom";

import policy from "virtual:privacy-policy";
import { renderPolicy } from "@/privacy/renderPolicy";

/**
 * Politique de confidentialité publiée (LOT-V2-16, REQ-045) : rendu de
 * `PRIVACY.md`, source unique, importé tel quel au build — voir
 * `@/privacy/renderPolicy`.
 */
export default function Privacy() {
  return (
    <article className="container max-w-3xl space-y-5 py-16 [&_h1]:text-4xl [&_h1]:font-semibold sm:[&_h1]:text-5xl [&_h2]:pt-6 [&_h2]:text-2xl [&_h2]:font-semibold">
      {renderPolicy(policy)}
      <p className="pt-6 text-sm">
        <Link to="/" className="underline underline-offset-4">
          Retour à l'accueil
        </Link>
      </p>
    </article>
  );
}
