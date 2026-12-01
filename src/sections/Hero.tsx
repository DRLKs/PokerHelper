import type { ReactNode } from "react";
import { PlayingCard } from "../components/PlayingCard";
import { parseCards } from "../lib/cards";

interface ChannelTile {
  href: string;
  title: string;
  caption: string;
  art: ReactNode;
}

const CHANNELS: ChannelTile[] = [
  { href: "#pipeline", title: "Pipeline", caption: "Three programs, one JSON contract", art: <PipelineArt /> },
  { href: "#eyes", title: "Eyes", caption: "YOLO and OCR on a screenshot", art: <EyesArt /> },
  { href: "#bits", title: "Bits", caption: "A hand is one 64-bit integer", art: <BitsArt /> },
  { href: "#monte-carlo", title: "Monte Carlo", caption: "Deal it 10,000 times, count the wins", art: <MonteCarloArt /> },
  { href: "#ranges", title: "Ranges", caption: "Who raises with what", art: <RangesArt /> },
  { href: "#price", title: "Price & EV", caption: "Is the call worth it?", art: <PriceArt /> },
  { href: "#opponents", title: "Opponents", caption: "Stats that start from a prior", art: <OpponentsArt /> },
  { href: "#simulator", title: "Simulator", caption: "Measured in bb/100", art: <SimulatorArt /> },
];

export function Hero() {
  return (
    <header id="start" data-chapter="start" className="px-4 pb-16 pt-10 sm:px-8 lg:pr-64 xl:pr-72">
      <div className="mx-auto max-w-5xl">
        <div className="grid min-w-0 items-center gap-10 lg:grid-cols-[1.1fr_1fr]">
          <div>
            <p className="eyebrow">No-Limit Texas Hold'em · desktop advisor</p>
            <h1 className="mt-3 text-5xl font-extrabold tracking-tight text-console-ink sm:text-7xl">
              Poker<span className="text-sky">Helper</span>
            </h1>
            <p className="mt-6 max-w-xl text-lg leading-relaxed text-console-soft">
              PokerHelper reads the table, estimates how often your hand wins and tells you to fold, call or raise,
              with the exact amount. A Python program looks at the screen, a Rust engine does the math, and a React
              window shows the advice.
            </p>
            <p className="mt-4 max-w-xl text-sm leading-relaxed text-console-steel">
              The project is in development and has no installer yet. Manual table entry works today; screen reading
              is still being built. It is meant for study, play-money tables and home games, since real-money sites
              ban real-time assistance tools.
            </p>
          </div>
          <TablePreview />
        </div>

        <p className="mt-16 text-center text-sm font-bold uppercase tracking-[0.25em] text-console-steel">
          Pick a channel or scroll
        </p>
        <ul className="mt-5 grid min-w-0 grid-cols-2 gap-3 sm:grid-cols-4 sm:gap-4">
          {CHANNELS.map((channel) => (
            <li key={channel.href}>
              <a
                href={channel.href}
                className="group block h-full rounded-[22px] border-2 border-console-rim bg-white p-2 shadow-tile transition hover:-translate-y-1 hover:border-sky focus-visible:outline focus-visible:outline-4 focus-visible:outline-sky-light"
              >
                <span className="flex aspect-[16/10] items-center justify-center overflow-hidden rounded-[16px] bg-gradient-to-b from-sky-glow to-white">
                  {channel.art}
                </span>
                <span className="block px-2 pb-1 pt-3 text-base font-extrabold text-console-ink group-hover:text-sky-ink">
                  {channel.title}
                </span>
                <span className="block px-2 pb-2 text-xs leading-snug text-console-soft">{channel.caption}</span>
              </a>
            </li>
          ))}
        </ul>
      </div>
    </header>
  );
}

function TablePreview() {
  const hero = parseCards("As Kh");
  const board = parseCards("Kd 9c 4h");
  return (
    <div className="tile p-3">
      <div className="felt relative rounded-[22px] border-[6px] border-[#7a4b2a] p-6 shadow-[inset_0_0_40px_rgba(0,0,0,.35)]">
        <div className="flex justify-center gap-2">
          {board.map((card) => (
            <PlayingCard key={`${card.rank}${card.suit}`} card={card} size="sm" />
          ))}
          <PlayingCard size="sm" />
          <PlayingCard size="sm" />
        </div>
        <p className="mt-3 text-center text-xs font-bold uppercase tracking-widest text-white/80">Pot 120 · to call 40</p>
        <div className="mt-6 flex items-end justify-center gap-2">
          {hero.map((card) => (
            <PlayingCard key={`${card.rank}${card.suit}`} card={card} size="md" />
          ))}
        </div>
      </div>
      <div className="mt-3 grid min-w-0 grid-cols-3 gap-2 text-center">
        <Readout label="Equity" value="~89%" />
        <Readout label="Needs" value="25%" />
        <Readout label="Fold above" value="Never" accent />
      </div>
      <p className="mt-2 px-2 text-center text-[11px] text-console-steel">
        Top pair, top kicker on a dry flop against one opponent holding random cards.
      </p>
    </div>
  );
}

function Readout({ label, value, accent = false }: { label: string; value: string; accent?: boolean }) {
  return (
    <div className={`rounded-2xl border px-2 py-2 ${accent ? "border-sky bg-sky-glow" : "border-console-rim bg-console-white"}`}>
      <p className="text-[10px] font-extrabold uppercase tracking-widest text-console-steel">{label}</p>
      <p className={`text-xl font-extrabold ${accent ? "text-sky-ink" : "text-console-ink"}`}>{value}</p>
    </div>
  );
}

function PipelineArt() {
  return (
    <svg viewBox="0 0 160 100" className="h-full w-full" aria-hidden="true">
      <rect x="10" y="38" width="36" height="24" rx="8" fill="#fff" stroke="#34beed" strokeWidth="3" />
      <rect x="62" y="38" width="36" height="24" rx="8" fill="#34beed" />
      <rect x="114" y="38" width="36" height="24" rx="8" fill="#fff" stroke="#34beed" strokeWidth="3" />
      <path d="M46 50h16M98 50h16" stroke="#9aa3ad" strokeWidth="3" strokeDasharray="3 4" />
      <circle r="4" fill="#f2b632">
        <animateMotion dur="2.4s" repeatCount="indefinite" path="M28 50H132" />
      </circle>
    </svg>
  );
}

function EyesArt() {
  return (
    <svg viewBox="0 0 160 100" className="h-full w-full" aria-hidden="true">
      <rect x="20" y="20" width="120" height="60" rx="30" fill="#1f7a4d" />
      <rect x="56" y="38" width="16" height="22" rx="3" fill="#fff" />
      <rect x="76" y="38" width="16" height="22" rx="3" fill="#fff" />
      <rect x="52" y="34" width="44" height="30" rx="4" fill="none" stroke="#f2b632" strokeWidth="3" strokeDasharray="6 4">
        <animate attributeName="stroke-dashoffset" from="0" to="20" dur="1s" repeatCount="indefinite" />
      </rect>
      <rect x="20" y="20" width="120" height="3" fill="#8fdaf6">
        <animate attributeName="y" values="20;77;20" dur="3s" repeatCount="indefinite" />
      </rect>
    </svg>
  );
}

function BitsArt() {
  const cells = Array.from({ length: 4 * 13 }, (_, index) => index);
  const lit = new Set([12, 24, 30, 41, 47]);
  return (
    <svg viewBox="0 0 160 100" className="h-full w-full" aria-hidden="true">
      {cells.map((cell) => (
        <rect
          key={cell}
          x={14 + (cell % 13) * 10.2}
          y={24 + Math.floor(cell / 13) * 14}
          width="8"
          height="10"
          rx="2"
          fill={lit.has(cell) ? "#34beed" : "#d5d9de"}
        />
      ))}
    </svg>
  );
}

function MonteCarloArt() {
  return (
    <svg viewBox="0 0 160 100" className="h-full w-full" aria-hidden="true">
      <path d="M12 80 L30 22 L44 66 L58 40 L74 58 L92 46 L112 54 L132 49 L150 51" fill="none" stroke="#34beed" strokeWidth="3" strokeLinejoin="round" />
      <path d="M12 51H150" stroke="#9aa3ad" strokeWidth="1.5" strokeDasharray="4 4" />
    </svg>
  );
}

function RangesArt() {
  const size = 9;
  return (
    <svg viewBox="0 0 160 100" className="h-full w-full" aria-hidden="true">
      {Array.from({ length: size * size }, (_, index) => {
        const row = Math.floor(index / size);
        const column = index % size;
        const inRange = row === column || (row < column && column - row < 5) || (row > column && row - column < 2) || column === 0 || row === 0;
        return (
          <rect key={index} x={44 + column * 8} y={14 + row * 8} width="7" height="7" rx="1.5" fill={inRange ? "#34beed" : "#e3e7eb"} />
        );
      })}
    </svg>
  );
}

function PriceArt() {
  return (
    <svg viewBox="0 0 160 100" className="h-full w-full" aria-hidden="true">
      <path d="M80 18v64M44 34h72" stroke="#6b737c" strokeWidth="3" strokeLinecap="round" />
      <path d="M44 34l-14 24h28zM116 34l-14 24h28z" fill="#fff" stroke="#6b737c" strokeWidth="2" />
      <circle cx="44" cy="52" r="7" fill="#f2b632" />
      <circle cx="112" cy="50" r="7" fill="#34beed" />
      <circle cx="122" cy="50" r="7" fill="#34beed" />
      <rect x="64" y="80" width="32" height="6" rx="3" fill="#9aa3ad" />
    </svg>
  );
}

function OpponentsArt() {
  return (
    <svg viewBox="0 0 160 100" className="h-full w-full" aria-hidden="true">
      {[40, 80, 120].map((x, index) => (
        <g key={x}>
          <circle cx={x} cy="40" r="12" fill={index === 1 ? "#34beed" : "#fff"} stroke="#9aa3ad" strokeWidth="2" />
          <rect x={x - 16} y="56" width="32" height="20" rx="10" fill={index === 1 ? "#34beed" : "#fff"} stroke="#9aa3ad" strokeWidth="2" />
        </g>
      ))}
    </svg>
  );
}

function SimulatorArt() {
  return (
    <svg viewBox="0 0 160 100" className="h-full w-full" aria-hidden="true">
      {[
        [30, 30],
        [60, 52],
        [90, 22],
        [120, 46],
      ].map(([x, height]) => (
        <rect key={x} x={x} y={80 - height} width="18" height={height} rx="4" fill="#34beed" />
      ))}
      <path d="M20 80h124" stroke="#9aa3ad" strokeWidth="2" />
    </svg>
  );
}
