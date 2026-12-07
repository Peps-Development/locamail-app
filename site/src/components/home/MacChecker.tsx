import { CheckCircle2, CircleAlert, RotateCcw } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";

import { buttonVariants } from "@/components/ui/button";
import { cn } from "@/lib/utils";

/**
 * « Mon Mac est-il compatible ? » — trois questions, en mots simples, avec
 * l'endroit exact où trouver la réponse. Aucune détection automatique (un
 * navigateur ne peut pas lire fiablement la puce ni la mémoire du Mac) et
 * aucun champ de saisie : seulement des boutons (REQ-042, aucune collecte).
 * Exigences : SPEC-V2 §6.5 (Apple Silicon, 16 Go, 15 Go libres, macOS 14).
 */

interface Question {
  id: string;
  question: string;
  where: string;
  look: string;
  no: string;
}

const QUESTIONS: Question[] = [
  {
    id: "puce",
    question: "Votre Mac a-t-il une puce Apple (M1, M2, M3, M4…) ?",
    where: "Cliquez sur le logo Pomme, tout en haut à gauche de l’écran, puis sur « À propos de ce Mac ».",
    look: "Regardez la ligne « Puce » : si elle indique « Apple M1 », « M2 », « M3 », « M4 »… c’est oui. Si vous lisez « Processeur » suivi de « Intel », c’est non.",
    no: "LocaMail ne fonctionne pas encore sur les Mac à processeur Intel. Une version Windows, puis Linux, est prévue plus tard.",
  },
  {
    id: "memoire",
    question: "A-t-il au moins 16 Go de mémoire ?",
    where: "Dans la même fenêtre « À propos de ce Mac ».",
    look: "Regardez la ligne « Mémoire » : 16 Go, 24 Go, 32 Go ou plus, c’est oui. 8 Go, c’est non.",
    no: "L’IA de LocaMail travaille directement sur votre Mac, sans serveur : elle a besoin d’au moins 16 Go de mémoire pour fonctionner confortablement.",
  },
  {
    id: "disque",
    question: "Avez-vous environ 15 Go d’espace libre ?",
    where: "Menu Pomme → Réglages Système → Général → Stockage.",
    look: "La barre du haut indique l’espace disponible. 15 Go ou plus, c’est oui.",
    no: "Libérez un peu de place (anciens téléchargements, vidéos…), puis revenez : LocaMail a besoin d’environ 15 Go pour installer son IA.",
  },
];

type Answer = "yes" | "no";

export function MacChecker() {
  const [answers, setAnswers] = useState<Answer[]>([]);
  const step = answers.length;
  const failedAt = answers.indexOf("no");
  const finished = failedAt !== -1 || step === QUESTIONS.length;

  function answer(value: Answer) {
    setAnswers((prev) => [...prev, value]);
  }

  return (
    <div className="rounded-3xl border border-border bg-card p-5 shadow-card sm:p-8">
      {/* Progression */}
      <ol className="mb-6 flex items-center gap-2" aria-label="Progression">
        {QUESTIONS.map((q, i) => (
          <li
            key={q.id}
            aria-current={i === step && !finished ? "step" : undefined}
            className={cn(
              "h-1.5 flex-1 rounded-full",
              answers[i] === "yes" && "bg-success",
              answers[i] === "no" && "bg-primary",
              answers[i] === undefined && (i === step ? "bg-foreground" : "bg-secondary"),
            )}
          >
            <span className="sr-only">
              Question {i + 1} : {answers[i] === "yes" ? "oui" : answers[i] === "no" ? "non" : "en attente"}
            </span>
          </li>
        ))}
      </ol>

      <div aria-live="polite">
        {!finished && (
          <div key={QUESTIONS[step].id} className="space-y-4">
            <p className="text-sm font-semibold uppercase tracking-[0.14em] text-primary-ink">
              Question {step + 1} sur {QUESTIONS.length}
            </p>
            <h3 className="text-2xl font-semibold leading-snug">{QUESTIONS[step].question}</h3>
            <div className="space-y-2 rounded-2xl bg-secondary p-4 text-base">
              <p>
                <span className="font-bold">Où regarder : </span>
                {QUESTIONS[step].where}
              </p>
              <p className="text-muted-foreground">{QUESTIONS[step].look}</p>
            </div>
            <div className="flex flex-wrap gap-3 pt-1">
              <button
                type="button"
                onClick={() => answer("yes")}
                className={cn(buttonVariants(), "min-w-28 bg-foreground text-background hover:bg-foreground/85")}
              >
                Oui
              </button>
              <button
                type="button"
                onClick={() => answer("no")}
                className={cn(buttonVariants({ variant: "outline" }), "min-w-28")}
              >
                Non
              </button>
            </div>
          </div>
        )}

        {finished && failedAt === -1 && (
          <div className="space-y-4">
            <CheckCircle2 aria-hidden="true" className="h-10 w-10 text-success" />
            <h3 className="text-2xl font-semibold">Bonne nouvelle : votre Mac est prêt.</h3>
            <p className="text-muted-foreground">
              Au moment de l’installation, LocaMail vérifiera aussi que la version de macOS (14 Sonoma ou plus
              récente) et le chiffrement du disque (FileVault) sont en ordre, et vous dira quoi faire si besoin.
            </p>
            <Link to="/telechargement" className={buttonVariants()}>
              Télécharger LocaMail
            </Link>
          </div>
        )}

        {finished && failedAt !== -1 && (
          <div className="space-y-4">
            <CircleAlert aria-hidden="true" className="h-10 w-10 text-primary-ink" />
            <h3 className="text-2xl font-semibold">Pas encore, malheureusement.</h3>
            <p className="text-muted-foreground">{QUESTIONS[failedAt].no}</p>
          </div>
        )}
      </div>

      {step > 0 && (
        <button
          type="button"
          onClick={() => setAnswers([])}
          className="mt-6 inline-flex min-h-10 items-center gap-2 text-base font-semibold text-muted-foreground underline underline-offset-4 hover:text-foreground"
        >
          <RotateCcw aria-hidden="true" className="h-4 w-4" />
          Recommencer
        </button>
      )}
    </div>
  );
}
