import { useMemo, useState } from "react";
import { Panel, Section } from "../components/Section";
import { GRID_RANKS, OPENING_CHARTS, type OpeningSeat, handClassAt, handClassLabel, parseRange, rangeShare } from "../lib/ranges";

const SEAT_NAMES: Record<OpeningSeat, string> = {
  UTG: "Under the gun",
  HJ: "Hijack",
  CO: "Cutoff",
  BTN: "Button",
  SB: "Small blind",
};

const NARROWING_STEPS = [
  { action: "Calls", keep: 0.55, note: "keeps the strongest 55% by made hand" },
  { action: "Bets", keep: 0.45, note: "keeps the strongest 45%" },
  { action: "Raises", keep: 0.25, note: "keeps the strongest 25%" },
];

export function Ranges() {
  const [seat, setSeat] = useState<OpeningSeat>("UTG");
  const hands = useMemo(() => parseRange(OPENING_CHARTS[seat]), [seat]);
  const share = rangeShare(hands);

  return (
    <Section
      id="ranges"
      chapter="Chapter 6 · Ranges"
      title="Nobody raises with random cards"
      lead={
        <p>
          Equity against random hands overestimates every contested pot. A player who raises from the first seat holds
          about one hand in six, and the engine has to deal from those hands. So each opponent gets a range: a weight
          for each of the 1,326 two-card combos, built from what they did. Preflop ranges come from charts stored as
          text, in the usual notation, and are compiled into the binary.
        </p>
      }
    >
      <div className="tile p-4 sm:p-6">
        <div className="flex flex-wrap items-center gap-2">
          {(Object.keys(OPENING_CHARTS) as OpeningSeat[]).map((key) => (
            <button key={key} type="button" className="pill-button" aria-pressed={key === seat} onClick={() => setSeat(key)}>
              {key}
            </button>
          ))}
          <p className="ml-auto text-sm text-console-soft">
            {SEAT_NAMES[seat]} opens <span className="font-mono text-lg font-bold text-sky-ink">{(share * 100).toFixed(1)}%</span> of hands
          </p>
        </div>
        <div className="mt-5 grid min-w-0 gap-6 lg:grid-cols-[auto_1fr]">
          <div
            className="mx-auto grid w-full max-w-[468px] gap-[3px]"
            style={{ gridTemplateColumns: "repeat(13, minmax(0, 1fr))" }}
            role="img"
            aria-label={`Opening range from the ${SEAT_NAMES[seat]}: ${OPENING_CHARTS[seat]}`}
          >
            {GRID_RANKS.map((_, row) =>
              GRID_RANKS.map((__, column) => {
                const label = handClassLabel(handClassAt(row, column));
                const inRange = hands.has(label);
                const isPair = row === column;
                return (
                  <span
                    key={label}
                    title={label}
                    className={`flex aspect-square items-center justify-center rounded-[5px] font-mono text-[8px] font-bold transition-colors duration-300 sm:text-[10px] ${
                      inRange
                        ? isPair
                          ? "bg-sky-deep text-white"
                          : "bg-sky text-white"
                        : "bg-console-stripe text-console-steel"
                    }`}
                  >
                    {label}
                  </span>
                );
              }),
            )}
          </div>
          <div className="space-y-4 text-sm leading-relaxed text-console-soft">
            <p>
              Pairs run down the diagonal. Suited hands sit above it and offsuit hands below, because a suited class has
              4 combos and an offsuit class has 12.
            </p>
            <p className="rounded-2xl bg-console-ink p-4 font-mono text-xs leading-relaxed text-sky-glow">
              rfi.{seat} = {OPENING_CHARTS[seat]}
            </p>
            <p>
              The share widens from about 16% under the gun to 45% on the button. Later seats act after more players have
              folded and play the rest of the hand in position.
            </p>
          </div>
        </div>
      </div>

      <div className="mt-10 grid min-w-0 gap-6 lg:grid-cols-2">
        <Panel title="After the flop, every action narrows the range">
          <div className="space-y-3">
            <Bar label="Preflop range" keep={1} note="from the chart for their action" />
            {NARROWING_STEPS.map((step) => (
              <Bar key={step.action} label={step.action} keep={step.keep} note={step.note} />
            ))}
          </div>
          <p className="mt-5 text-sm leading-relaxed text-console-soft">
            Combos with 8 or more outs stay in on top of the kept share, so strong draws survive a call. Checks do not
            narrow the range.
          </p>
        </Panel>
        <Panel title="Dealing from a weighted range">
          <SamplingDiagram />
          <p className="mt-4 text-sm leading-relaxed text-console-soft">
            Each range keeps a running sum of its weights. One random number times the total, and a binary search on the
            sums, picks a combo in proportion to its weight. A combo that collides with a card already dealt is redrawn.
            When estimated ranges cannot be dealt together at all, every combo gets a floor weight of 0.001 and the
            equity is computed again.
          </p>
        </Panel>
      </div>
    </Section>
  );
}

function Bar({ label, keep, note }: { label: string; keep: number; note: string }) {
  return (
    <div>
      <div className="flex justify-between text-sm">
        <span className="font-bold text-console-ink">{label}</span>
        <span className="font-mono text-console-soft">{Math.round(keep * 100)}%</span>
      </div>
      <div className="mt-1 h-4 rounded-full bg-console-stripe">
        <div className="h-full rounded-full bg-sky" style={{ width: `${keep * 100}%` }} />
      </div>
      <p className="mt-0.5 text-xs text-console-steel">{note}</p>
    </div>
  );
}

function SamplingDiagram() {
  const weights = [0.2, 1, 1, 0.5, 1, 0.3, 1, 0.7];
  const total = weights.reduce((sum, weight) => sum + weight, 0);
  const pick = 0.62;
  let running = 0;
  return (
    <svg viewBox="0 0 500 120" className="w-full" role="img" aria-label="Combos laid end to end by weight; a random point picks the combo it falls in">
      {weights.map((weight, index) => {
        const x = 10 + (running / total) * 480;
        const width = (weight / total) * 480;
        running += weight;
        const isPicked = pick * total >= running - weight && pick * total < running;
        return (
          <g key={index}>
            <rect x={x + 1} y="40" width={width - 2} height="36" rx="6" fill={isPicked ? "#f2b632" : "#34beed"} fillOpacity={0.35 + weight * 0.65} />
            <text x={x + width / 2} y="63" textAnchor="middle" className="fill-console-ink font-mono text-[10px]">
              {weight}
            </text>
          </g>
        );
      })}
      <path d={`M${10 + pick * 480} 18 V84`} stroke="#3c4148" strokeWidth="2" />
      <text x={10 + pick * 480} y="12" textAnchor="middle" className="fill-console-ink font-mono text-[11px]">
        rng × total
      </text>
      <text x="10" y="104" className="fill-console-steel text-[11px]">
        combo weights laid end to end
      </text>
    </svg>
  );
}
