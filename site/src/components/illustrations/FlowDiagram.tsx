/**
 * Comparaison « IA en ligne » vs « LocaMail » en un dessin : où vont vos
 * mails ? Décoratif (aria-hidden) — chaque dessin est doublé d'un texte.
 */

function House({ x, y }: { x: number; y: number }) {
  return (
    <g transform={`translate(${x} ${y})`}>
      <path d="M0 52 L60 8 L120 52 V128 H0 Z" className="ill-paper ill-stroke" strokeWidth="2.5" strokeLinejoin="round" />
      <path d="M-8 58 L60 2 L128 58" fill="none" stroke="var(--primary)" strokeWidth="7" strokeLinecap="round" strokeLinejoin="round" />
      <text x="60" y="120" textAnchor="middle" className="ill-muted font-sans" fontSize="11" fontWeight="700">
        Chez vous
      </text>
    </g>
  );
}

function SmallEnvelope({ x, y, filled = false }: { x: number; y: number; filled?: boolean }) {
  return (
    <g transform={`translate(${x} ${y})`}>
      <rect width="34" height="22" rx="3" className={filled ? "ill-accent" : "ill-paper ill-stroke"} strokeWidth="2" />
      <path
        d="M2 2 L17 13 L32 2"
        fill="none"
        stroke={filled ? "var(--primary-foreground)" : "var(--foreground)"}
        strokeWidth="2"
        strokeLinejoin="round"
      />
    </g>
  );
}

function Cloud({ x, y, crossed = false }: { x: number; y: number; crossed?: boolean }) {
  return (
    <g transform={`translate(${x} ${y})`} opacity={crossed ? 0.45 : 1}>
      <path
        d="M24 70 C2 70 0 42 22 38 C20 14 52 6 64 26 C74 8 108 12 106 38 C128 40 126 70 104 70 Z"
        className="ill-keep ill-stroke"
        strokeWidth="2.5"
        strokeLinejoin="round"
      />
      <text x="64" y="58" textAnchor="middle" className="ill-ink font-sans" fontSize="11" fontWeight="700">
        Serveurs
      </text>
      {crossed && <path d="M18 10 L110 76 M110 10 L18 76" stroke="var(--foreground)" strokeWidth="3.5" strokeLinecap="round" />}
    </g>
  );
}

export function FlowDiagram({ variant }: { variant: "cloud" | "local" }) {
  if (variant === "cloud") {
    return (
      <svg viewBox="0 0 360 190" className="h-auto w-full" aria-hidden="true" focusable="false">
        <House x={16} y={42} />
        <path d="M146 104 C 180 70, 210 70, 236 84" fill="none" className="ill-stroke" strokeWidth="2.2" strokeDasharray="3 7" strokeLinecap="round" />
        <SmallEnvelope x={160} y={64} />
        <SmallEnvelope x={198} y={52} />
        <Cloud x={224} y={44} />
        <text x="288" y="140" textAnchor="middle" className="ill-muted font-sans" fontSize="11" fontWeight="700">
          Chez quelqu’un d’autre
        </text>
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 360 190" className="h-auto w-full" aria-hidden="true" focusable="false">
      <House x={16} y={42} />
      <SmallEnvelope x={34} y={100} filled />
      <SmallEnvelope x={78} y={100} />
      <path d="M146 104 C 170 90, 186 88, 200 90" fill="none" className="ill-stroke" strokeWidth="2.2" strokeDasharray="3 7" strokeLinecap="round" opacity="0.5" />
      <rect x="204" y="62" width="8" height="64" rx="4" className="ill-accent" />
      <Cloud x={224} y={44} crossed />
      <text x="288" y="140" textAnchor="middle" className="ill-muted font-sans" fontSize="11" fontWeight="700">
        Rien n’y part
      </text>
    </svg>
  );
}
