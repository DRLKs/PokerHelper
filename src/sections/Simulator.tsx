import { useState } from "react";
import { CodeBlock, Panel, Section } from "../components/Section";

interface MatchResult {
  opponent: string;
  description: string;
  hands: number;
  bbPer100: number;
  margin: number;
}

const RESULTS: MatchResult[] = [
  { opponent: "Random", description: "Picks any legal action", hands: 120_000, bbPer100: 221.7, margin: 17.1 },
  { opponent: "Calling station", description: "Calls almost everything", hands: 1_800, bbPer100: 2065.5, margin: 422.1 },
  { opponent: "Nit", description: "About one hand in eight, bets two pair or better", hands: 1_800, bbPer100: 15.2, margin: 25.6 },
  { opponent: "Maniac", description: "Raises 70% preflop, bets the pot 70% after", hands: 1_800, bbPer100: 128.3, margin: 190.9 },
  { opponent: "Old engine", description: "All-in above 50% equity, else check or fold", hands: 1_800, bbPer100: -23.3, margin: 112.3 },
  { opponent: "Engine", description: "Itself, as a sanity check", hands: 1_800, bbPer100: 0, margin: 0 },
  { opponent: "Engine with reads", description: "Itself, with opponent stats", hands: 1_800, bbPer100: -5.9, margin: 10.3 },
];

const AXIS_MIN = -200;
const AXIS_MAX = 400;
const WIDTH = 640;
const ROW_HEIGHT = 44;
const LEFT = 150;
const RIGHT = 70;
const TOP = 24;
const PLOT_WIDTH = WIDTH - LEFT - RIGHT;
const HEIGHT = TOP + RESULTS.length * ROW_HEIGHT + 30;

const COMMAND = `cargo run --release -p poker_sim -- \\
  --bot all --deals 2000 --threads 4`;

function isSignificant(result: MatchResult): boolean {
  return result.margin > 0 && Math.abs(result.bbPer100) > result.margin;
}

export function Simulator() {
  return (
    <Section
      id="simulator"
      chapter="Chapter 9 · Simulator"
      title="Measured against bots"
      lead={
        <p>
          No strategy wins every hand, so the engine is judged by big blinds won per 100 hands over long matches. A
          separate crate, <span className="code-inline">poker_sim</span>, plays full No-Limit hands with blinds, side
          pots and showdowns, and seats the engine against a pool of bots at six-max with 100 big blind stacks.
        </p>
      }
    >
      <Panel title="Engine as hero at six-max, bb/100 with 95% interval">
        <ResultsChart />
        <p className="mt-3 text-xs leading-relaxed text-console-steel">
          Preliminary numbers from seed 1: 300 deals per bot (1,800 hands), 20,000 deals against the random bot. Intervals
          that cross zero need the full run, which takes over an hour on a desktop. The calling station result is off
          the scale.
        </p>
      </Panel>

      <div className="mt-6 grid min-w-0 gap-6 lg:grid-cols-2">
        <Panel title="Duplicate dealing cuts the luck">
          <DuplicateDiagram />
          <p className="mt-4 text-sm leading-relaxed text-console-soft">
            Each deck is played once per seat with the players rotated, so every player gets every seat's cards. Good
            and bad cards cancel out, and the engine against itself comes out at exactly zero.
          </p>
        </Panel>
        <Panel title="Run it yourself">
          <CodeBlock>{COMMAND}</CodeBlock>
          <p className="mt-4 text-sm leading-relaxed text-console-soft">
            Decks are split into shards played in parallel. The same seed and shard count deal the same cards and give
            the bots the same random choices on any number of threads. The simulator has already caught two bugs: a
            crash when estimated ranges could not be dealt together, and a deadlock in a lazily computed ranking.
          </p>
        </Panel>
      </div>
    </Section>
  );
}

function ResultsChart() {
  const [hovered, setHovered] = useState<MatchResult | null>(null);
  const x = (value: number) => LEFT + ((Math.min(AXIS_MAX, Math.max(AXIS_MIN, value)) - AXIS_MIN) / (AXIS_MAX - AXIS_MIN)) * PLOT_WIDTH;
  const ticks = [-200, -100, 0, 100, 200, 300, 400];

  return (
    <div className="relative">
      <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} className="w-full" role="img" aria-label="Big blinds won per 100 hands by the engine against each bot">
        {ticks.map((tick) => (
          <g key={tick}>
            <line x1={x(tick)} x2={x(tick)} y1={TOP - 8} y2={HEIGHT - 26} stroke={tick === 0 ? "#9aa3ad" : "#e3e7eb"} strokeWidth={tick === 0 ? 1.5 : 1} />
            <text x={x(tick)} y={HEIGHT - 8} textAnchor="middle" className="fill-console-steel font-mono text-[11px]">
              {tick > 0 ? `+${tick}` : tick}
            </text>
          </g>
        ))}
        {RESULTS.map((result, index) => {
          const centerY = TOP + index * ROW_HEIGHT + ROW_HEIGHT / 2;
          const significant = isSignificant(result);
          const offScale = result.bbPer100 > AXIS_MAX;
          const color = significant ? "#0b8cc4" : "#9aa3ad";
          return (
            <g key={result.opponent} onPointerEnter={() => setHovered(result)} onPointerLeave={() => setHovered(null)}>
              <rect x="0" y={centerY - ROW_HEIGHT / 2} width={WIDTH} height={ROW_HEIGHT} fill={hovered === result ? "#e3f6fd" : "transparent"} />
              <text x={LEFT - 12} y={centerY + 4} textAnchor="end" className="fill-console-ink text-[13px] font-bold">
                {result.opponent}
              </text>
              {offScale ? (
                <g>
                  <path d={`M${x(AXIS_MAX) - 30} ${centerY}H${x(AXIS_MAX) - 4}`} stroke={color} strokeWidth="2" />
                  <path d={`M${x(AXIS_MAX) - 10} ${centerY - 6}L${x(AXIS_MAX)} ${centerY}L${x(AXIS_MAX) - 10} ${centerY + 6}`} fill={color} />
                </g>
              ) : (
                <g>
                  <line x1={x(result.bbPer100 - result.margin)} x2={x(result.bbPer100 + result.margin)} y1={centerY} y2={centerY} stroke={color} strokeWidth="2" />
                  {[result.bbPer100 - result.margin, result.bbPer100 + result.margin].map((end) => (
                    <line key={end} x1={x(end)} x2={x(end)} y1={centerY - 6} y2={centerY + 6} stroke={color} strokeWidth="2" />
                  ))}
                  <circle cx={x(result.bbPer100)} cy={centerY} r="6" fill={color} stroke="#fff" strokeWidth="2" />
                </g>
              )}
              <text x={WIDTH - RIGHT + 8} y={centerY + 4} className="fill-console-ink font-mono text-[12px] font-bold">
                {result.bbPer100 > 0 ? "+" : ""}
                {result.bbPer100.toLocaleString("en-US")}
              </text>
            </g>
          );
        })}
      </svg>
      {hovered && (
        <div className="pointer-events-none absolute right-2 top-2 max-w-[16rem] rounded-xl border border-console-rim bg-white px-3 py-2 text-xs shadow-tile">
          <p className="font-bold text-console-ink">{hovered.opponent}</p>
          <p className="text-console-soft">{hovered.description}</p>
          <p className="mt-1 font-mono text-console-ink">
            {hovered.bbPer100} ± {hovered.margin} bb/100 · {hovered.hands.toLocaleString("en-US")} hands
          </p>
          <p className="text-console-steel">{isSignificant(hovered) ? "Clear of zero" : "Interval includes zero"}</p>
        </div>
      )}
      <div className="mt-2 flex flex-wrap gap-4 text-xs text-console-soft">
        <span className="flex items-center gap-1.5"><span className="h-3 w-3 rounded-full bg-sky-deep" />Interval clear of zero</span>
        <span className="flex items-center gap-1.5"><span className="h-3 w-3 rounded-full bg-console-steel" />Interval includes zero</span>
      </div>
    </div>
  );
}

function DuplicateDiagram() {
  const seats = 6;
  const players = ["E", "B", "B", "B", "B", "B"];
  return (
    <svg viewBox="0 0 520 170" className="w-full" role="img" aria-label="The same deck is replayed with the engine moved one seat each time">
      {Array.from({ length: 3 }, (_, round) => (
        <g key={round} transform={`translate(${10 + round * 172} 10)`}>
          <ellipse cx="78" cy="70" rx="72" ry="52" fill="#1f7a4d" stroke="#7a4b2a" strokeWidth="5" />
          <text x="78" y="74" textAnchor="middle" className="fill-white/80 font-mono text-[10px]">
            deck #1
          </text>
          {Array.from({ length: seats }, (_, seat) => {
            const angle = (seat / seats) * Math.PI * 2 - Math.PI / 2;
            const cx = 78 + Math.cos(angle) * 72;
            const cy = 70 + Math.sin(angle) * 52;
            const player = players[(seat - round + seats) % seats];
            const isEngine = player === "E";
            return (
              <g key={seat}>
                <circle cx={cx} cy={cy} r="13" fill={isEngine ? "#34beed" : "#fff"} stroke={isEngine ? "#0b8cc4" : "#9aa3ad"} strokeWidth="2" />
                <text x={cx} y={cy + 4} textAnchor="middle" className={`text-[10px] font-extrabold ${isEngine ? "fill-white" : "fill-console-soft"}`}>
                  {player}
                </text>
              </g>
            );
          })}
          <text x="78" y="148" textAnchor="middle" className="fill-console-soft text-[11px] font-bold">
            pass {round + 1}: engine in seat {round + 1}
          </text>
        </g>
      ))}
    </svg>
  );
}
