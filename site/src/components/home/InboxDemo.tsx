import { ArrowLeft, PenLine, ShieldCheck } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { TRAYS, type TrayId } from "@/content/trays";
import { buttonVariants } from "@/components/ui/button";
import { cn } from "@/lib/utils";

/**
 * Démonstration interactive, 100 % locale à la page : aucune donnée saisie,
 * aucun appel réseau, mails FICTIFS. Reproduit le parcours réel de l'app —
 * trois casiers, résumé, « Préparer une réponse » → brouillon modifiable,
 * jamais envoyé automatiquement (SPEC-V2 REQ-037/048/049).
 */

interface DemoMail {
  id: string;
  tray: TrayId;
  from: string;
  subject: string;
  tag: string;
  summary: string;
  draft?: string;
}

const MAILS: DemoMail[] = [
  {
    id: "devis",
    tray: "act",
    from: "Martin Plomberie",
    subject: "Votre devis pour la salle de bain",
    tag: "À répondre",
    summary: "Le devis s’élève à 1 240 €. M. Martin attend votre accord avant vendredi pour réserver une date.",
    draft:
      "Bonjour Monsieur Martin,\n\nMerci pour votre devis, il me convient. Pourriez-vous passer jeudi matin pour commencer ?\n\nBien cordialement,\nClaire",
  },
  {
    id: "ecole",
    tray: "act",
    from: "École des Tilleuls",
    subject: "Sortie au musée : autorisation à signer",
    tag: "Urgent",
    summary: "Une autorisation de sortie est à rendre avant le 12 décembre. Participation demandée : 8 €.",
    draft:
      "Bonjour Madame Leroy,\n\nC’est noté, Léo participera à la sortie. Je glisse l’autorisation signée et les 8 € dans son cartable demain.\n\nBonne journée,\nClaire",
  },
  {
    id: "facture",
    tray: "keep",
    from: "Votre fournisseur d’énergie",
    subject: "Votre facture de novembre",
    tag: "Facture",
    summary: "Montant : 86,40 €, prélevé automatiquement le 15. Rien à faire.",
  },
  {
    id: "mutuelle",
    tray: "keep",
    from: "Votre mutuelle",
    subject: "Remboursement effectué",
    tag: "Info",
    summary: "Un remboursement de 23,50 € a été versé sur votre compte. À garder pour vos papiers.",
  },
  {
    id: "journal",
    tray: "read",
    from: "La Gazette du quartier",
    subject: "Les marchés de Noël de la semaine",
    tag: "Lettre d’info",
    summary: "Trois marchés de Noël ce week-end, dont un nouveau place de la Mairie. À lire quand vous avez le temps.",
  },
];

function prefersReducedMotion() {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** Affiche `text` progressivement (instantanément si mouvement réduit). */
function useTypewriter(text: string | null) {
  const [progress, setProgress] = useState({ source: text, count: 0 });
  if (progress.source !== text) setProgress({ source: text, count: 0 });
  const instant = prefersReducedMotion();

  useEffect(() => {
    if (!text || instant) return;
    let count = 0;
    const timer = window.setInterval(() => {
      count = Math.min(count + 2, text.length);
      setProgress({ source: text, count });
      if (count >= text.length) window.clearInterval(timer);
    }, 18);
    return () => window.clearInterval(timer);
  }, [text, instant]);

  if (!text) return "";
  return instant ? text : text.slice(0, progress.count);
}

export function InboxDemo() {
  const [tray, setTray] = useState<TrayId>("act");
  const [openId, setOpenId] = useState<string | null>(null);
  const [draftFor, setDraftFor] = useState<string | null>(null);
  const readerRef = useRef<HTMLDivElement>(null);

  const visible = MAILS.filter((mail) => mail.tray === tray);
  const open = MAILS.find((mail) => mail.id === openId) ?? null;
  const draftText = open && draftFor === open.id ? (open.draft ?? null) : null;
  const typed = useTypewriter(draftText);
  const typing = draftText !== null && typed.length < draftText.length;

  function chooseTray(next: TrayId) {
    setTray(next);
    setOpenId(null);
    setDraftFor(null);
  }

  function openMail(id: string) {
    setOpenId(id);
    setDraftFor(null);
    // Sur mobile, le panneau de lecture est sous la liste : on y amène le regard.
    window.requestAnimationFrame(() => readerRef.current?.focus({ preventScroll: false }));
  }

  return (
    <div className="overflow-hidden rounded-3xl border border-border bg-card shadow-lift">
      {/* Barre de fenêtre */}
      <div className="flex items-center gap-2 border-b border-border bg-secondary px-4 py-3">
        <span className="h-3 w-3 rounded-full bg-primary" aria-hidden="true" />
        <span className="h-3 w-3 rounded-full border border-foreground/40 bg-tray-keep" aria-hidden="true" />
        <span className="h-3 w-3 rounded-full border border-foreground/40 bg-tray-read" aria-hidden="true" />
        <span className="ml-3 text-sm font-semibold text-muted-foreground">LocaMail — démonstration (mails fictifs)</span>
      </div>

      {/* Casiers */}
      <div role="group" aria-label="Casiers de tri" className="flex flex-wrap gap-2 border-b border-border p-3 sm:p-4">
        {TRAYS.map((t) => {
          const count = MAILS.filter((mail) => mail.tray === t.id).length;
          const active = t.id === tray;
          return (
            <button
              key={t.id}
              type="button"
              aria-pressed={active}
              onClick={() => chooseTray(t.id)}
              className={cn(
                "inline-flex min-h-11 items-center gap-2 rounded-full border px-4 text-base font-semibold transition-colors",
                active
                  ? "border-foreground bg-foreground text-background"
                  : "border-border bg-background text-foreground hover:border-foreground",
              )}
            >
              <span aria-hidden="true" className={cn("h-3 w-3 rounded-full border border-foreground/30", t.swatch)} />
              {t.label}
              <span className={cn("text-sm font-semibold", active ? "text-background/75" : "text-muted-foreground")}>
                {count}
              </span>
            </button>
          );
        })}
      </div>

      <div className="grid md:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
        {/* Liste */}
        <ul aria-label={`Mails du casier ${TRAYS.find((t) => t.id === tray)?.label}`} className="divide-y divide-border border-b border-border md:border-b-0 md:border-r">
          {visible.map((mail) => {
            const active = mail.id === openId;
            return (
              <li key={mail.id}>
                <button
                  type="button"
                  aria-current={active ? "true" : undefined}
                  onClick={() => openMail(mail.id)}
                  className={cn(
                    "flex w-full flex-col items-start gap-1 px-4 py-4 text-left transition-colors sm:px-5",
                    active ? "bg-primary-soft" : "hover:bg-secondary",
                  )}
                >
                  <span className="flex w-full items-center justify-between gap-3">
                    <span className="font-bold">{mail.from}</span>
                    <span className="shrink-0 rounded-full border border-foreground/25 px-2.5 py-0.5 text-xs font-bold">
                      {mail.tag}
                    </span>
                  </span>
                  <span className="text-base text-muted-foreground">{mail.subject}</span>
                </button>
              </li>
            );
          })}
        </ul>

        {/* Lecture */}
        <div
          ref={readerRef}
          tabIndex={-1}
          aria-label="Panneau de lecture"
          className="min-h-[22rem] p-5 outline-none sm:p-7"
        >
          {!open ? (
            <div className="flex h-full flex-col items-start justify-center gap-3 text-muted-foreground">
              <ArrowLeft aria-hidden="true" className="hidden h-6 w-6 md:block" />
              <p className="max-w-xs text-lg">
                <span className="font-bold text-foreground">Choisissez un mail</span> pour voir le résumé que
                LocaMail en fait.
              </p>
            </div>
          ) : (
            <div className="space-y-5">
              <div>
                <p className="text-sm font-semibold text-muted-foreground">{open.from}</p>
                <h3 className="mt-1 text-2xl font-semibold leading-tight">{open.subject}</h3>
              </div>
              <div className="rounded-2xl bg-secondary p-4">
                <p className="text-sm font-semibold uppercase tracking-[0.14em] text-primary-ink">En bref</p>
                <p className="mt-1">{open.summary}</p>
              </div>

              {open.draft ? (
                draftFor === open.id ? (
                  <div className="space-y-3">
                    <div className="letter-paper rounded-2xl border border-border p-4">
                      <p className="mb-2 flex items-center gap-2 text-sm font-bold text-primary-ink">
                        <PenLine aria-hidden="true" className="h-4 w-4" /> Brouillon, dans votre style
                      </p>
                      <p className={cn("whitespace-pre-line leading-[2.15rem]", typing && "caret")}>{typed}</p>
                    </div>
                    <p role="status" className="flex items-start gap-2 text-sm text-muted-foreground">
                      <ShieldCheck aria-hidden="true" className="mt-0.5 h-4 w-4 shrink-0 text-success" />
                      {typing
                        ? "LocaMail rédige…"
                        : "Vous pouvez le modifier, puis le placer dans vos brouillons Gmail. Il ne part jamais tout seul : c’est vous qui l’envoyez."}
                    </p>
                  </div>
                ) : (
                  <button
                    type="button"
                    onClick={() => setDraftFor(open.id)}
                    className={buttonVariants()}
                  >
                    <PenLine aria-hidden="true" className="h-5 w-5" />
                    Préparer une réponse
                  </button>
                )
              ) : (
                <p className="text-muted-foreground">Pas besoin de répondre : LocaMail l’a simplement rangé au bon endroit.</p>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
