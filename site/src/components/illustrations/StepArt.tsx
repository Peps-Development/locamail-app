import { Check } from "lucide-react";
import type { ReactNode } from "react";

/**
 * Miniatures des trois boutons de l'app, tels que l'utilisateur les verra
 * (libellés exacts de SPEC-V2 REQ-033). Purement illustratives.
 */
export function AppButtonMock({ children, done = false }: { children: ReactNode; done?: boolean }) {
  return (
    <div
      aria-hidden="true"
      className="relative inline-flex select-none items-center gap-2 rounded-lg bg-primary px-4 py-2 text-[0.95rem] font-semibold text-primary-foreground shadow-xs"
    >
      {children}
      {done && (
        <span className="absolute -right-2.5 -top-2.5 grid h-6 w-6 place-items-center rounded-full border border-border bg-card text-success shadow-xs">
          <Check className="h-3.5 w-3.5" strokeWidth={3} />
        </span>
      )}
    </div>
  );
}

export function InstallArt() {
  return (
    <svg viewBox="0 0 200 110" className="h-auto w-full max-w-[220px]" aria-hidden="true" focusable="false">
      <rect x="20" y="14" width="160" height="80" rx="10" className="ill-paper ill-stroke" strokeWidth="2.5" />
      <rect x="40" y="58" width="120" height="12" rx="6" className="ill-keep" />
      <rect x="40" y="58" width="84" height="12" rx="6" className="ill-accent" />
      <text x="100" y="44" textAnchor="middle" className="ill-ink font-sans" fontSize="12" fontWeight="700">
        Installation de l’IA…
      </text>
    </svg>
  );
}

export function ConnectArt() {
  return (
    <svg viewBox="0 0 200 110" className="h-auto w-full max-w-[220px]" aria-hidden="true" focusable="false">
      <rect x="16" y="30" width="66" height="44" rx="6" className="ill-paper ill-stroke" strokeWidth="2.5" />
      <path d="M18 33 L49 56 L80 33" fill="none" className="ill-stroke" strokeWidth="2.5" strokeLinejoin="round" />
      <text x="49" y="92" textAnchor="middle" className="ill-muted font-sans" fontSize="11" fontWeight="700">
        Gmail
      </text>
      <path d="M90 52 H118" className="ill-stroke" strokeWidth="2.5" strokeDasharray="3 6" strokeLinecap="round" />
      <path d="M126 44 L158 20 L190 44 V84 H126 Z" className="ill-paper ill-stroke" strokeWidth="2.5" strokeLinejoin="round" />
      <path d="M120 48 L158 18 L196 48" fill="none" stroke="var(--primary)" strokeWidth="6" strokeLinecap="round" strokeLinejoin="round" />
      <text x="158" y="98" textAnchor="middle" className="ill-muted font-sans" fontSize="11" fontWeight="700">
        Votre Mac
      </text>
    </svg>
  );
}

export function SortArt() {
  return (
    <svg viewBox="0 0 200 110" className="h-auto w-full max-w-[220px]" aria-hidden="true" focusable="false">
      {[
        { x: 18, cls: "ill-act" },
        { x: 78, cls: "ill-keep" },
        { x: 138, cls: "ill-read" },
      ].map((t, i) => (
        <g key={t.x}>
          <rect x={t.x} y="30" width="46" height="66" rx="8" className={t.cls} />
          <rect x={t.x + 7} y={50 + i * 4} width="32" height="20" rx="3" className="ill-paper ill-stroke" strokeWidth="2" />
          <path d={`M${t.x + 8} ${52 + i * 4} L${t.x + 23} ${62 + i * 4} L${t.x + 38} ${52 + i * 4}`} fill="none" className="ill-stroke" strokeWidth="2" />
        </g>
      ))}
    </svg>
  );
}
