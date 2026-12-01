import { useMemo, useState } from "react";
import { Panel, Section } from "../components/Section";

const PRIOR_WEIGHT = 30;
const HANDS = 300;

type Population = "play-money" | "regular";

const POPULATION_VPIP: Record<Population, number> = {
  "play-money": 0.4,
  regular: 0.23,
};

const PLAYER_TYPES = [
  { type: "Nit", vpip: "under 16", pfr: "under 13", adjustment: "Steal their blinds, fold to their raises, bluff more" },
  { type: "Regular", vpip: "18 to 25", pfr: "15 to 22", adjustment: "Stay close to the baseline" },
  { type: "Loose aggressive", vpip: "26 to 35", pfr: "21 to 30", adjustment: "3-bet and call down a bit wider" },
  { type: "Calling station", vpip: "over 35", pfr: "under 15", adjustment: "Never bluff, value bet thinner and bigger" },
  { type: "Maniac", vpip: "over 45", pfr: "over 35", adjustment: "Let them bet, call down lighter, trap" },
];

function seededRandom(seed: number): () => number {
  let state = seed;
  return () => {
    state = (state * 1664525 + 1013904223) % 4294967296;
    return state / 4294967296;
  };
}

interface StatPoint {
  hands: number;
  observed: number;
  shrunk: number;
}

function simulatePlayer(trueVpip: number, prior: number): StatPoint[] {
  const random = seededRandom(7);
  const points: StatPoint[] = [];
  let voluntary = 0;
  for (let hand = 1; hand <= HANDS; hand++) {
    voluntary += random() < trueVpip ? 1 : 0;
    points.push({
      hands: hand,
      observed: voluntary / hand,
      shrunk: (voluntary + prior * PRIOR_WEIGHT) / (hand + PRIOR_WEIGHT),
    });
  }
  return points;
}

export function Opponents() {
  const [trueVpip, setTrueVpip] = useState(18);
  const [population, setPopulation] = useState<Population>("play-money");
  const prior = POPULATION_VPIP[population];
  const points = useMemo(() => simulatePlayer(trueVpip / 100, prior), [trueVpip, prior]);

  return (
    <Section
      id="opponents"
      chapter="Chapter 8 · Opponents"
      title="Learning who you play against"
      lead={
        <p>
          The app counts what each opponent does: how often they put money in (VPIP), raise first (PFR), 3-bet, bet
          after the flop, fold to a continuation bet and reach showdown. Ten hands say little, so every stat starts from
          a population rate worth 30 hands and moves toward what the player actually does as hands come in. That is
          Bayesian shrinkage, and it replaces hard cut-offs like “ignore stats under 100 hands”.
        </p>
      }
    >
      <div className="tile p-5 sm:p-7">
        <div className="flex flex-wrap items-center gap-4">
          <label className="flex min-w-[14rem] flex-1 flex-col text-sm font-bold text-console-ink">
            <span className="flex justify-between">
              The player's real VPIP <span className="font-mono text-sky-ink">{trueVpip}%</span>
            </span>
            <input type="range" min={5} max={70} value={trueVpip} onChange={(event) => setTrueVpip(Number(event.target.value))} className="mt-2 accent-sky" />
          </label>
          <div className="flex gap-2">
            <button type="button" className="pill-button" aria-pressed={population === "play-money"} onClick={() => setPopulation("play-money")}>
              Play-money prior · 40%
            </button>
            <button type="button" className="pill-button" aria-pressed={population === "regular"} onClick={() => setPopulation("regular")}>
              Regular prior · 23%
            </button>
          </div>
        </div>
        <ShrinkageChart points={points} trueRate={trueVpip / 100} prior={prior} />
      </div>

      <Panel title="Player types are labels; the adjustments are continuous" className="mt-10">
        <div className="overflow-x-auto">
          <table className="w-full min-w-[560px] text-left text-sm">
            <thead>
              <tr className="text-xs uppercase tracking-widest text-console-steel">
                <th className="pb-2 font-extrabold">Type</th>
                <th className="pb-2 font-extrabold">VPIP %</th>
                <th className="pb-2 font-extrabold">PFR %</th>
                <th className="pb-2 font-extrabold">What changes</th>
              </tr>
            </thead>
            <tbody>
              {PLAYER_TYPES.map((row) => (
                <tr key={row.type} className="border-t border-console-stripe">
                  <td className="py-2.5 font-bold text-console-ink">{row.type}</td>
                  <td className="py-2.5 font-mono text-console-soft">{row.vpip}</td>
                  <td className="py-2.5 font-mono text-console-soft">{row.pfr}</td>
                  <td className="py-2.5 text-console-soft">{row.adjustment}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <p className="mt-4 text-sm leading-relaxed text-console-soft">
          Reads change only two inputs: the ranges dealt in the equity simulation, resized between 0.5 and 3 times by
          the player's rates, and the probability that a bet makes them fold. The decision math stays the same, so an
          exploit can never skip it.
        </p>
      </Panel>
    </Section>
  );
}

const WIDTH = 640;
const HEIGHT = 280;
const PADDING = { top: 16, right: 110, bottom: 50, left: 44 };
const PLOT_WIDTH = WIDTH - PADDING.left - PADDING.right;
const PLOT_HEIGHT = HEIGHT - PADDING.top - PADDING.bottom;
const MAX_RATE = 0.8;

function ShrinkageChart({ points, trueRate, prior }: { points: StatPoint[]; trueRate: number; prior: number }) {
  const [hovered, setHovered] = useState<StatPoint | null>(null);
  const x = (hands: number) => PADDING.left + (hands / HANDS) * PLOT_WIDTH;
  const y = (rate: number) => PADDING.top + (1 - Math.min(rate, MAX_RATE) / MAX_RATE) * PLOT_HEIGHT;
  const path = (key: "observed" | "shrunk") => points.map((point, index) => `${index === 0 ? "M" : "L"}${x(point.hands)},${y(point[key])}`).join("");
  const last = points[points.length - 1];

  const onPointerMove = (event: React.PointerEvent<SVGRectElement>) => {
    const bounds = event.currentTarget.ownerSVGElement?.getBoundingClientRect();
    if (!bounds) {
      return;
    }
    const hands = Math.round((((event.clientX - bounds.left) / bounds.width) * WIDTH - PADDING.left) / PLOT_WIDTH * HANDS);
    setHovered(points[Math.min(HANDS, Math.max(1, hands)) - 1]);
  };

  return (
    <div className="relative mt-6 overflow-x-auto">
      <div className="mb-2 flex flex-wrap gap-4 text-xs text-console-soft">
        <span className="flex items-center gap-1.5"><span className="h-0.5 w-5 bg-sky-deep" />Shrunk estimate</span>
        <span className="flex items-center gap-1.5"><span className="h-0.5 w-5 bg-console-steel" />Raw observed rate</span>
        <span className="flex items-center gap-1.5"><span className="w-5 border-t-2 border-dashed border-chip-gold" />Real rate</span>
      </div>
      <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} className="w-full min-w-[520px]" role="img" aria-label="Raw and shrunk VPIP estimates over 300 hands">
        {[0, 0.2, 0.4, 0.6, 0.8].map((tick) => (
          <g key={tick}>
            <line x1={PADDING.left} x2={PADDING.left + PLOT_WIDTH} y1={y(tick)} y2={y(tick)} stroke="#e3e7eb" />
            <text x={PADDING.left - 8} y={y(tick) + 4} textAnchor="end" className="fill-console-steel font-mono text-[11px]">
              {tick * 100}%
            </text>
          </g>
        ))}
        {[0, 100, 200, 300].map((tick) => (
          <text key={tick} x={x(tick)} y={HEIGHT - 28} textAnchor="middle" className="fill-console-steel font-mono text-[11px]">
            {tick}
          </text>
        ))}
        <text x={PADDING.left + PLOT_WIDTH / 2} y={HEIGHT - 6} textAnchor="middle" className="fill-console-steel text-[11px]">
          hands seen
        </text>
        <line x1={PADDING.left} x2={PADDING.left + PLOT_WIDTH} y1={y(trueRate)} y2={y(trueRate)} stroke="#f2b632" strokeWidth="2" strokeDasharray="6 5" />
        <line x1={PADDING.left} x2={PADDING.left + 26} y1={y(prior)} y2={y(prior)} stroke="#0b8cc4" strokeWidth="2" strokeOpacity="0.4" />
        <path d={path("observed")} fill="none" stroke="#9aa3ad" strokeWidth="1.5" />
        <path d={path("shrunk")} fill="none" stroke="#0b8cc4" strokeWidth="2.5" />
        <text x={x(HANDS) + 8} y={y(last.shrunk) + 4} className="fill-console-ink text-[11px] font-bold">
          {(last.shrunk * 100).toFixed(0)}% shrunk
        </text>
        <text x={x(HANDS) + 8} y={y(trueRate) + (Math.abs(trueRate - last.shrunk) < 0.03 ? 18 : 4)} className="fill-console-soft text-[11px]">
          {(trueRate * 100).toFixed(0)}% real
        </text>
        {hovered && (
          <g>
            <line x1={x(hovered.hands)} x2={x(hovered.hands)} y1={PADDING.top} y2={PADDING.top + PLOT_HEIGHT} stroke="#9aa3ad" strokeDasharray="3 3" />
            <circle cx={x(hovered.hands)} cy={y(hovered.shrunk)} r="5" fill="#0b8cc4" stroke="#fff" strokeWidth="2" />
            <circle cx={x(hovered.hands)} cy={y(hovered.observed)} r="4" fill="#9aa3ad" stroke="#fff" strokeWidth="2" />
          </g>
        )}
        <rect x={PADDING.left} y={PADDING.top} width={PLOT_WIDTH} height={PLOT_HEIGHT} fill="transparent" onPointerMove={onPointerMove} onPointerLeave={() => setHovered(null)} />
      </svg>
      {hovered && (
        <div
          className="pointer-events-none absolute top-8 rounded-xl border border-console-rim bg-white px-3 py-2 text-xs shadow-tile"
          style={{ left: `${Math.min(62, (x(hovered.hands) / WIDTH) * 100)}%` }}
        >
          <p className="font-bold text-console-ink">After {hovered.hands} hands</p>
          <p className="text-sky-ink">Shrunk {(hovered.shrunk * 100).toFixed(1)}%</p>
          <p className="text-console-soft">Raw {(hovered.observed * 100).toFixed(1)}%</p>
        </div>
      )}
    </div>
  );
}
