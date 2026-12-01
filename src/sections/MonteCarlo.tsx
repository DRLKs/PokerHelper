import { useCallback, useEffect, useRef, useState } from "react";
import { type ConvergencePoint, ConvergenceChart } from "../components/ConvergenceChart";
import { PlayingCard } from "../components/PlayingCard";
import { Panel, Section } from "../components/Section";
import { cardFromIndex, cardIndex, parseCards } from "../lib/cards";
import { type DealRecord, MonteCarloRun, exactDealCount } from "../lib/montecarlo";

const TARGET_DEALS = 20_000;
const FRAMES_TO_FINISH = 150;
const FIRST_FRAME_DEALS = 5;
const CHECKPOINT_GROWTH = 1.06;
const Z_95 = 1.96;
const CALCULATOR_BUDGET = 50_000;

interface SpotPreset {
  name: string;
  hero: string;
  board: string;
}

const SPOTS: SpotPreset[] = [
  { name: "A♠ K♥ preflop", hero: "As Kh", board: "" },
  { name: "Q♠ Q♥ preflop", hero: "Qs Qh", board: "" },
  { name: "7♠ 2♥ preflop", hero: "7s 2h", board: "" },
  { name: "Flush draw on the flop", hero: "Ah 5h", board: "Kh 9h 2c" },
  { name: "Top pair on the turn", hero: "As Kh", board: "Kd 9c 4h 2s" },
];

function toIndices(notation: string): number[] {
  return parseCards(notation).map(cardIndex);
}

function useSimulation(spot: SpotPreset, opponents: number) {
  const [points, setPoints] = useState<ConvergencePoint[]>([]);
  const [lastDeal, setLastDeal] = useState<DealRecord>();
  const [running, setRunning] = useState(false);
  const frame = useRef<number>();

  const stop = useCallback(() => {
    if (frame.current !== undefined) {
      cancelAnimationFrame(frame.current);
    }
    setRunning(false);
  }, []);

  const start = useCallback(() => {
    stop();
    const hero = toIndices(spot.hero);
    const run = new MonteCarloRun({ hero: [hero[0], hero[1]], board: toIndices(spot.board), opponents });
    const collected: ConvergencePoint[] = [];
    let nextCheckpoint = 1;
    setPoints([]);
    setRunning(true);

    const pushPoint = () => {
      const estimate = run.estimate();
      collected.push({
        deals: estimate.deals,
        equity: estimate.equity * 100,
        margin: Z_95 * estimate.standardError * 100,
      });
    };

    let frameNumber = 0;
    const step = () => {
      frameNumber++;
      const frameTarget = Math.min(TARGET_DEALS, Math.ceil(FIRST_FRAME_DEALS * (TARGET_DEALS / FIRST_FRAME_DEALS) ** (frameNumber / FRAMES_TO_FINISH)));
      let lastRecord: DealRecord | undefined;
      let played = run.estimate().deals;
      while (played < frameTarget) {
        lastRecord = run.run(Math.min(nextCheckpoint, frameTarget) - played) ?? lastRecord;
        played = run.estimate().deals;
        if (played >= nextCheckpoint) {
          pushPoint();
          nextCheckpoint = Math.ceil(nextCheckpoint * CHECKPOINT_GROWTH) + 1;
        }
      }
      if (played >= TARGET_DEALS && collected[collected.length - 1]?.deals !== played) {
        pushPoint();
      }
      setPoints([...collected]);
      setLastDeal(lastRecord);
      if (played < TARGET_DEALS) {
        frame.current = requestAnimationFrame(step);
      } else {
        setRunning(false);
      }
    };
    frame.current = requestAnimationFrame(step);
  }, [opponents, spot, stop]);

  useEffect(() => stop, [stop]);

  return { points, lastDeal, running, start };
}

export function MonteCarlo() {
  const [spot, setSpot] = useState(SPOTS[0]);
  const [opponents, setOpponents] = useState(1);
  const { points, lastDeal, running, start } = useSimulation(spot, opponents);
  const latest = points[points.length - 1];

  return (
    <Section
      id="monte-carlo"
      chapter="Chapter 5 · Monte Carlo"
      title="Deal it twenty thousand times"
      lead={
        <>
          <p>
            Equity is the share of the pot a hand wins on average. Counting every possible deal is exact but often far
            too slow: before the flop against one opponent there are about 2.1 billion ways to finish the board and deal
            the other hand. So the engine deals random completions, scores each one, and averages the results. That is
            a Monte Carlo estimate, and its error shrinks with the square root of the number of deals.
          </p>
          <p>
            The simulator below runs the same algorithm in your browser, against opponents holding random hands as in
            the app's equity calculator. Pick a spot and watch the estimate settle and the 95% band narrow. The advisor
            deals opponent hands from ranges instead, which the next chapter covers.
          </p>
        </>
      }
    >
      <div className="tile p-4 sm:p-6">
        <div className="flex flex-wrap gap-2">
          {SPOTS.map((preset) => (
            <button key={preset.name} type="button" className="pill-button" aria-pressed={preset === spot} onClick={() => setSpot(preset)}>
              {preset.name}
            </button>
          ))}
        </div>
        <div className="mt-4 flex flex-wrap items-center gap-3">
          <span className="text-sm font-bold text-console-soft">Opponents</span>
          <div className="flex gap-1">
            {[1, 2, 3, 4, 5].map((count) => (
              <button
                key={count}
                type="button"
                className="pill-button h-10 w-10 px-0"
                aria-pressed={count === opponents}
                onClick={() => setOpponents(count)}
              >
                {count}
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={start}
            disabled={running}
            className="ml-auto inline-flex items-center gap-2 rounded-full border-2 border-sky-deep bg-sky px-6 py-2.5 font-extrabold text-white shadow-[0_3px_0_#0b8cc4,0_8px_16px_rgba(52,190,237,.35)] transition hover:brightness-105 active:translate-y-[2px] disabled:opacity-60"
          >
            {running ? "Dealing…" : "Deal 20,000 hands"}
          </button>
        </div>

        <div className="mt-6 grid min-w-0 gap-6 lg:grid-cols-[1.6fr_1fr]">
          <div className="rounded-[20px] border border-console-rim bg-console-white p-2">
            {points.length === 0 ? (
              <div className="flex aspect-[640/300] items-center justify-center text-sm text-console-steel">
                Press “Deal 20,000 hands” to start.
              </div>
            ) : (
              <ConvergenceChart points={points} maxDeals={TARGET_DEALS} />
            )}
          </div>
          <div className="flex flex-col gap-4">
            <div className="grid min-w-0 grid-cols-2 gap-3">
              <Stat label="Deals" value={latest ? latest.deals.toLocaleString("en-US") : "0"} />
              <Stat label="Equity" value={latest ? `${latest.equity.toFixed(1)}%` : "-"} accent />
              <Stat label="95% band" value={latest ? `± ${latest.margin.toFixed(2)}` : "-"} />
              <Stat label="Hero" value={spot.hero.replace(/s/g, "♠").replace(/h/g, "♥")} />
            </div>
            <LastDeal spot={spot} deal={lastDeal} />
          </div>
        </div>
      </div>

      <div className="mt-10 grid min-w-0 gap-6 lg:grid-cols-2">
        <Panel title="Shuffle only what you need">
          <ShuffleDiagram />
          <p className="mt-4 text-sm leading-relaxed text-console-soft">
            A deal needs the missing board cards plus two per opponent: seven cards preflop heads-up. The engine runs a
            partial Fisher-Yates shuffle that swaps just those seven random cards to the front of the 50 left in the
            deck. The deck stays a permutation of the same cards, so the next deal reuses it without a reset or an
            allocation.
          </p>
        </Panel>
        <Panel title="Split the work, keep the result reproducible">
          <ChunkDiagram />
          <p className="mt-4 text-sm leading-relaxed text-console-soft">
            Deals are cut into chunks of 2,048 and spread over every core with rayon. Each chunk has its own fast random
            generator seeded with <span className="code-inline">base_seed + chunk</span>. With a fixed base seed the
            simulator gets the same deals on any number of threads.
          </p>
        </Panel>
      </div>

      <div className="mt-6 grid min-w-0 gap-6 lg:grid-cols-[1.2fr_1fr]">
        <Panel title="When counting beats sampling">
          <p className="mb-4 text-sm leading-relaxed text-console-soft">
            Before sampling, the equity calculator counts the distinct deals: board completions times the ways to hand
            out two cards per opponent. When that count fits in its budget of {CALCULATOR_BUDGET.toLocaleString("en-US")}{" "}
            deals, it enumerates them all and the answer is exact.
          </p>
          <ExactTable />
        </Panel>
        <Panel title="Error against deals, at 50% equity">
          <ErrorBars />
          <p className="mt-4 text-sm leading-relaxed text-console-soft">
            The 95% margin is 1.96 × √(p(1 − p) / n). Ten times more deals buys about three times more precision, so
            20,000 deals (± 0.7 points) is the advisor's trade-off between accuracy and a decision in a few milliseconds.
          </p>
        </Panel>
      </div>
    </Section>
  );
}

function Stat({ label, value, accent = false }: { label: string; value: string; accent?: boolean }) {
  return (
    <div className={`rounded-2xl border px-3 py-2 ${accent ? "border-sky bg-sky-glow" : "border-console-rim bg-white"}`}>
      <p className="text-[10px] font-extrabold uppercase tracking-widest text-console-steel">{label}</p>
      <p className={`font-mono text-lg font-bold tabular-nums ${accent ? "text-sky-ink" : "text-console-ink"}`}>{value}</p>
    </div>
  );
}

const OUTCOME_STYLES = {
  win: "bg-sky text-white",
  split: "bg-chip-gold text-console-ink",
  loss: "bg-console-stripe text-console-soft",
} as const;

function LastDeal({ spot, deal }: { spot: SpotPreset; deal?: DealRecord }) {
  const knownBoard = toIndices(spot.board).length;
  return (
    <div className="rounded-[20px] border border-console-rim bg-white p-4">
      <div className="flex items-center justify-between">
        <p className="text-xs font-extrabold uppercase tracking-widest text-console-steel">Latest deal</p>
        {deal && <span className={`rounded-full px-3 py-0.5 text-xs font-extrabold uppercase ${OUTCOME_STYLES[deal.outcome]}`}>{deal.outcome}</span>}
      </div>
      <div className="mt-3 flex flex-wrap gap-1">
        {Array.from({ length: 5 }, (_, position) => {
          const card = deal?.board[position];
          return (
            <PlayingCard
              key={position}
              size="xs"
              card={card === undefined ? undefined : cardFromIndex(card)}
              highlighted={card !== undefined && position >= knownBoard}
            />
          );
        })}
      </div>
      <div className="mt-3 space-y-1">
        {(deal?.opponentHands ?? []).map((hand, opponent) => (
          <div key={opponent} className="flex items-center gap-2">
            <span className="w-24 text-xs text-console-steel">Opponent {opponent + 1}</span>
            {hand.map((card) => (
              <PlayingCard key={card} size="xs" card={cardFromIndex(card)} />
            ))}
          </div>
        ))}
      </div>
      <p className="mt-3 text-[11px] text-console-steel">Highlighted board cards were dealt by the simulation.</p>
    </div>
  );
}

function ShuffleDiagram() {
  const cells = 14;
  const needed = 7;
  return (
    <svg viewBox="0 0 520 150" className="w-full" role="img" aria-label="The first seven positions of the deck receive random cards; the rest are left as they are">
      {Array.from({ length: cells }, (_, index) => (
        <g key={index}>
          <rect
            x={10 + index * 36}
            y="56"
            width="30"
            height="40"
            rx="5"
            fill={index < needed ? "#34beed" : "#fff"}
            stroke={index < needed ? "#0b8cc4" : "#d5d9de"}
            strokeWidth="1.5"
          />
          <text x={25 + index * 36} y="81" textAnchor="middle" className={`font-mono text-[11px] ${index < needed ? "fill-white" : "fill-console-steel"}`}>
            {index}
          </text>
        </g>
      ))}
      <text x={10 + cells * 36} y="81" className="fill-console-steel font-mono text-[12px]">
        … 49
      </text>
      {[0, 2, 4].map((from, step) => {
        const to = [9, 12, 10][step];
        const startX = 25 + from * 36;
        const endX = 25 + to * 36;
        return (
          <path
            key={from}
            d={`M${startX},52 C${startX},${14 - step * 2} ${endX},${14 - step * 2} ${endX},52`}
            fill="none"
            stroke="#f2b632"
            strokeWidth="2"
            markerEnd="url(#swap-arrow)"
          />
        );
      })}
      <defs>
        <marker id="swap-arrow" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
          <path d="M0 0L10 5L0 10z" fill="#f2b632" />
        </marker>
      </defs>
      <path d="M10 112h246" stroke="#0b8cc4" strokeWidth="2" />
      <text x="133" y="132" textAnchor="middle" className="fill-sky-ink text-[12px] font-bold">
        swap position i with a random j ≥ i
      </text>
      <text x="390" y="132" textAnchor="middle" className="fill-console-steel text-[12px]">
        never touched this deal
      </text>
    </svg>
  );
}

function ChunkDiagram() {
  const chunks = [2048, 2048, 2048, 2048, 2048, 2048, 2048, 2048, 2048, 1568];
  return (
    <svg viewBox="0 0 520 150" className="w-full" role="img" aria-label="Twenty thousand deals cut into ten chunks, spread across worker threads and summed">
      <rect x="10" y="10" width="500" height="26" rx="13" fill="#e3f6fd" stroke="#8fdaf6" />
      <text x="260" y="28" textAnchor="middle" className="fill-sky-ink text-[12px] font-bold">
        20,000 deals
      </text>
      {chunks.map((size, index) => {
        const x = 10 + index * 50.5;
        const width = (size / 2048) * 46;
        return (
          <g key={index}>
            <path d={`M260 36 L${x + width / 2} 58`} stroke="#d5d9de" />
            <rect x={x} y="58" width={width} height="30" rx="6" fill={index % 2 === 0 ? "#34beed" : "#0b8cc4"} />
            <text x={x + width / 2} y="77" textAnchor="middle" className="fill-white font-mono text-[9px]">
              s+{index}
            </text>
            <path d={`M${x + width / 2} 88 L260 116`} stroke="#d5d9de" />
          </g>
        );
      })}
      <rect x="190" y="116" width="140" height="28" rx="14" fill="#3c4148" />
      <text x="260" y="135" textAnchor="middle" className="fill-white font-mono text-[11px]">
        Σ wins / 20,000
      </text>
    </svg>
  );
}

const EXACT_ROWS: { spot: string; boardMissing: number; deckLength: number; opponents: number }[] = [
  { spot: "Preflop, 1 opponent", boardMissing: 5, deckLength: 50, opponents: 1 },
  { spot: "Flop, 1 opponent", boardMissing: 2, deckLength: 47, opponents: 1 },
  { spot: "Turn, 1 opponent", boardMissing: 1, deckLength: 46, opponents: 1 },
  { spot: "River, 1 opponent", boardMissing: 0, deckLength: 45, opponents: 1 },
  { spot: "River, 2 opponents", boardMissing: 0, deckLength: 45, opponents: 2 },
];

function ExactTable() {
  return (
    <table className="w-full text-left text-sm">
      <thead>
        <tr className="text-xs uppercase tracking-widest text-console-steel">
          <th className="pb-2 font-extrabold">Spot</th>
          <th className="pb-2 text-right font-extrabold">Distinct deals</th>
          <th className="pb-2 text-right font-extrabold">Method</th>
        </tr>
      </thead>
      <tbody>
        {EXACT_ROWS.map((row) => {
          const deals = exactDealCount(row.deckLength, row.boardMissing, row.opponents);
          const isExact = deals <= CALCULATOR_BUDGET;
          return (
            <tr key={row.spot} className="border-t border-console-stripe">
              <td className="py-2 text-console-ink">{row.spot}</td>
              <td className="py-2 text-right font-mono tabular-nums text-console-soft">{deals.toLocaleString("en-US")}</td>
              <td className="py-2 text-right">
                <span className={`rounded-full px-2.5 py-0.5 text-xs font-extrabold ${isExact ? "bg-sky text-white" : "bg-console-stripe text-console-soft"}`}>
                  {isExact ? "Exact" : "Sample"}
                </span>
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

const ERROR_ROWS = [100, 1_000, 10_000, 20_000, 100_000];

function ErrorBars() {
  const widest = Z_95 * Math.sqrt(0.25 / ERROR_ROWS[0]) * 100;
  return (
    <ul className="space-y-2">
      {ERROR_ROWS.map((deals) => {
        const margin = Z_95 * Math.sqrt(0.25 / deals) * 100;
        return (
          <li key={deals} className="grid min-w-0 grid-cols-[5.5rem_1fr_4rem] items-center gap-3 text-sm">
            <span className="text-right font-mono tabular-nums text-console-soft">{deals.toLocaleString("en-US")}</span>
            <span className="relative h-5 rounded-full bg-console-stripe">
              <span
                className="absolute inset-y-0 left-1/2 rounded-full bg-sky"
                style={{ width: `${(margin / widest) * 50}%`, transform: "translateX(-50%)" }}
              />
            </span>
            <span className="font-mono tabular-nums text-console-ink">± {margin.toFixed(1)}</span>
          </li>
        );
      })}
    </ul>
  );
}
