import type { CSSProperties } from "react";

import { TRAYS } from "@/content/trays";
import { originOf, useTheme } from "@/theme/useTheme";

/**
 * Illustration signature du hero : une maison (votre Mac) dans laquelle les
 * mails arrivent et se rangent seuls dans trois casiers. Jour : soleil ;
 * nuit : lune, étoiles et fenêtre allumée. Animation coupée si le visiteur
 * a demandé à réduire les animations (les casiers sont alors déjà remplis).
 * Le dessin est décoratif (le message est porté par le texte du hero), sauf
 * l'astre : un vrai bouton, posé par-dessus, bascule Jour ↔ Nuit — un petit
 * secret pour qui clique sur la lune (ou le soleil).
 */

/** Zone cliquable de l'astre, en % de la scène (viewBox 560 × 500, astre en 478,78, rayons à 62). */
const SKY_HIT = { left: "74.3%", top: "3.2%", width: "22.1%", height: "24.8%" } as const;

const TRAY_X = [128, 236, 344] as const;
const TRAY_FILL = { act: "ill-act", keep: "ill-keep", read: "ill-read" } as const;

function Envelope({
  x,
  y,
  w = 62,
  h = 38,
  tilt = 0,
}: {
  x: number;
  y: number;
  w?: number;
  h?: number;
  tilt?: number;
}) {
  return (
    <g transform={`translate(${x} ${y}) rotate(${tilt} ${w / 2} ${h / 2})`}>
      <rect width={w} height={h} rx="4" className="ill-paper ill-stroke" strokeWidth="2.2" />
      <path
        d={`M2 3 L${w / 2} ${h * 0.58} L${w - 2} 3`}
        fill="none"
        className="ill-stroke"
        strokeWidth="2.2"
        strokeLinejoin="round"
      />
    </g>
  );
}

function FlyingEnvelope({
  x,
  y,
  fx,
  fy,
  delayClass,
}: {
  x: number;
  y: number;
  fx: number;
  fy: number;
  delayClass: string;
}) {
  const style = { "--fx": `${fx}px`, "--fy": `${fy}px` } as CSSProperties;
  return (
    <g className={`fly ${delayClass}`} style={style}>
      <g transform={`translate(${x} ${y})`}>
        <rect width="62" height="38" rx="4" className="ill-accent" />
        <path
          d="M2 3 L31 22 L60 3"
          fill="none"
          stroke="var(--primary-foreground)"
          strokeWidth="2.4"
          strokeLinejoin="round"
        />
      </g>
    </g>
  );
}

export function HeroScene({ className }: { className?: string }) {
  const { dark, toggle } = useTheme();
  return (
    <div className={`relative ${className ?? ""}`}>
      <button
        type="button"
        onClick={(event) => toggle(originOf(event.currentTarget))}
        aria-label={dark ? "Passer le site en affichage jour" : "Passer le site en affichage nuit"}
        title={dark ? "Rallumer le soleil" : "Faire tomber la nuit"}
        className="sky-toggle absolute z-10 cursor-pointer rounded-full"
        style={SKY_HIT}
      />
      <SceneArt />
    </div>
  );
}

function SceneArt() {
  return (
    <svg viewBox="0 0 560 500" className="block h-auto w-full" aria-hidden="true" focusable="false">
      {/* Ciel — jour */}
      <g className="ill-day">
        <g className="celestial">
          <circle cx="478" cy="78" r="36" className="ill-sky" />
          {Array.from({ length: 8 }, (_, i) => {
            const a = (i * Math.PI) / 4;
            return (
              <line
                key={i}
                x1={478 + Math.cos(a) * 48}
                y1={78 + Math.sin(a) * 48}
                x2={478 + Math.cos(a) * 60}
                y2={78 + Math.sin(a) * 60}
                stroke="var(--sky-body)"
                strokeWidth="5"
                strokeLinecap="round"
              />
            );
          })}
        </g>
      </g>
      {/* Ciel — nuit */}
      <g className="ill-night">
        <g className="celestial">
          <circle cx="478" cy="78" r="34" className="ill-sky" />
          <circle cx="494" cy="66" r="30" className="ill-bg" />
        </g>
        <circle cx="400" cy="34" r="3" className="ill-sky twinkle" />
        <circle cx="530" cy="150" r="2.5" className="ill-sky twinkle twinkle-2" />
        <circle cx="120" cy="96" r="2.5" className="ill-sky twinkle twinkle-2" />
        <circle cx="200" cy="40" r="2" className="ill-sky twinkle" />
      </g>

      {/* Mails entrants depuis Gmail */}
      <text x="18" y="34" className="ill-muted font-sans" fontSize="14" fontWeight="600">
        Vos mails Gmail arrivent…
      </text>
      <path
        d="M36 48 C 70 120, 120 140, 168 214"
        fill="none"
        className="ill-stroke"
        strokeWidth="2"
        strokeDasharray="2 8"
        strokeLinecap="round"
        opacity="0.55"
      />

      {/* Cheminée puis maison */}
      <rect
        x="392"
        y="86"
        width="34"
        height="70"
        rx="3"
        className="ill-paper ill-stroke"
        strokeWidth="3"
      />
      <path
        d="M70 200 L280 54 L490 200 V450 H70 Z"
        className="ill-paper ill-stroke"
        strokeWidth="3"
        strokeLinejoin="round"
      />
      <path
        d="M46 216 L280 46 L514 216"
        fill="none"
        stroke="var(--primary)"
        strokeWidth="12"
        strokeLinecap="round"
        strokeLinejoin="round"
      />

      {/* Lucarne : allumée la nuit */}
      <circle cx="280" cy="140" r="24" className="ill-window-light ill-stroke" strokeWidth="3" />
      <path d="M280 116 V164 M256 140 H304" className="ill-stroke" strokeWidth="3" />

      {/* Écran du Mac */}
      <rect
        x="110"
        y="200"
        width="340"
        height="196"
        rx="12"
        className="ill-bg ill-stroke"
        strokeWidth="3"
      />
      <line
        x1="110"
        y1="228"
        x2="450"
        y2="228"
        className="ill-stroke"
        strokeWidth="2"
        opacity="0.4"
      />
      <circle cx="130" cy="214" r="4.5" className="ill-accent" />
      <circle cx="146" cy="214" r="4.5" className="ill-keep ill-stroke" strokeWidth="1" />
      <circle cx="162" cy="214" r="4.5" className="ill-read ill-stroke" strokeWidth="1" />
      <text
        x="290"
        y="219"
        textAnchor="middle"
        className="ill-muted font-sans"
        fontSize="12"
        fontWeight="600"
      >
        …et se rangent sur votre Mac
      </text>

      {TRAYS.map((tray, i) => (
        <g key={tray.id}>
          <rect
            x={TRAY_X[i]}
            y="244"
            width="92"
            height="138"
            rx="10"
            className={TRAY_FILL[tray.id]}
          />
          <text
            x={TRAY_X[i] + 46}
            y="266"
            textAnchor="middle"
            className="ill-ink font-sans"
            fontSize="13"
            fontWeight="700"
          >
            {tray.label}
          </text>
          <Envelope x={TRAY_X[i] + 15} y={322} tilt={i === 1 ? -4 : 3} />
          <Envelope x={TRAY_X[i] + 15} y={280} tilt={i === 2 ? 5 : -3} />
        </g>
      ))}

      {/* Enveloppes en vol, chacune vers son casier */}
      <FlyingEnvelope x={143} y={280} fx={-150} fy={-250} delayClass="" />
      <FlyingEnvelope x={251} y={280} fx={-250} fy={-250} delayClass="fly-2" />
      <FlyingEnvelope x={359} y={280} fx={-350} fy={-250} delayClass="fly-3" />

      {/* Pied de l'ordinateur et sol */}
      <path
        d="M92 396 H468 L494 414 H66 Z"
        className="ill-paper ill-stroke"
        strokeWidth="3"
        strokeLinejoin="round"
      />
      <line
        x1="14"
        y1="450"
        x2="546"
        y2="450"
        className="ill-stroke"
        strokeWidth="3"
        strokeLinecap="round"
      />

      {/* Brouillon prêt, qui attend votre feu vert */}
      <g className="float-slow">
        <g transform="translate(404 288) rotate(6)">
          <rect
            width="142"
            height="78"
            rx="10"
            className="ill-paper ill-stroke"
            strokeWidth="2.5"
          />
          <text x="14" y="25" className="ill-ink font-sans" fontSize="13" fontWeight="700">
            Brouillon prêt
          </text>
          <rect
            x="14"
            y="36"
            width="104"
            height="5"
            rx="2.5"
            className="ill-muted"
            opacity="0.45"
          />
          <rect x="14" y="47" width="80" height="5" rx="2.5" className="ill-muted" opacity="0.45" />
          <text
            x="14"
            y="68"
            fontSize="11"
            fontWeight="700"
            fill="var(--primary-ink)"
            className="font-sans"
          >
            jamais envoyé sans vous
          </text>
        </g>
      </g>

      <text
        x="280"
        y="482"
        textAnchor="middle"
        className="ill-ink font-display"
        fontSize="17"
        fontStyle="italic"
      >
        Rien ne sort de la maison.
      </text>
    </svg>
  );
}
