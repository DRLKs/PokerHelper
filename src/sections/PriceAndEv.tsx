import { useState } from "react";
import { CodeBlock, Panel, Section } from "../components/Section";

type Seating = "in-position" | "out-of-position";

const REALIZATION: Record<Seating, number> = {
  "in-position": 1,
  "out-of-position": 0.85,
};

const EV_FORMULA = `EV(bet) = fold_probability × P
  + (1 − fold_probability)
    × (realized_equity × (P + B + call) − B)`;

function maxCallableBet(pot: number, equity: number): number | "any" {
  if (equity >= 0.5) {
    return "any";
  }
  return (equity * pot) / (1 - 2 * equity);
}

export function PriceAndEv() {
  const [pot, setPot] = useState(100);
  const [bet, setBet] = useState(50);
  const [equityPercent, setEquityPercent] = useState(30);
  const [seating, setSeating] = useState<Seating>("in-position");

  const realized = (equityPercent / 100) * REALIZATION[seating];
  const required = bet / (pot + 2 * bet);
  const callEv = realized * (pot + 2 * bet) - bet;
  const limit = maxCallableBet(pot, realized);
  const isCall = realized >= required;

  return (
    <Section
      id="price"
      chapter="Chapter 7 · Price & EV"
      title="Is the call worth the chips?"
      lead={
        <p>
          Equity alone does not decide anything. A call has a price, and the price sets the equity you need. Calling a
          bet of B into a pot of P risks B to win P + B, so the call breaks even at B / (P + 2B). The engine also
          discounts equity out of position, because a hand that acts first gets folded before showdown more often.
        </p>
      }
    >
      <div className="tile grid gap-8 p-5 sm:p-7 lg:grid-cols-[1fr_1.1fr]">
        <div className="space-y-6">
          <Slider label="Pot before the bet" value={pot} min={10} max={400} step={10} onChange={setPot} unit=" chips" />
          <Slider label="Opponent bets" value={bet} min={5} max={400} step={5} onChange={setBet} unit=" chips" />
          <Slider label="Your equity" value={equityPercent} min={1} max={99} step={1} onChange={setEquityPercent} unit="%" />
          <div className="flex flex-wrap gap-2">
            <button type="button" className="pill-button" aria-pressed={seating === "in-position"} onClick={() => setSeating("in-position")}>
              In position · R = 1.00
            </button>
            <button type="button" className="pill-button" aria-pressed={seating === "out-of-position"} onClick={() => setSeating("out-of-position")}>
              Out of position · R = 0.85
            </button>
          </div>
        </div>

        <div>
          <EquityGauge realized={realized} required={required} />
          <div className="mt-6 grid min-w-0 grid-cols-2 gap-3">
            <Readout label="Needed to call" value={`${(required * 100).toFixed(1)}%`} />
            <Readout label="Realized equity" value={`${(realized * 100).toFixed(1)}%`} />
            <Readout label="EV of calling" value={`${callEv >= 0 ? "+" : ""}${callEv.toFixed(1)} chips`} />
            <Readout label="Fold above" value={limit === "any" ? "never" : `${Math.floor(limit)} chips`} />
          </div>
          <p
            className={`mt-4 rounded-2xl px-4 py-3 text-center text-lg font-extrabold ${
              isCall ? "bg-sky text-white" : "bg-console-ink text-white"
            }`}
          >
            {isCall ? "Call" : "Fold"}: you need {(required * 100).toFixed(0)}% and have about {(realized * 100).toFixed(0)}%
          </p>
        </div>
      </div>

      <div className="mt-10 grid min-w-0 gap-6 lg:grid-cols-2">
        <Panel title="The fold-above number">
          <p className="text-sm leading-relaxed text-console-soft">
            Before an opponent acts, the advice already says the largest bet worth calling. Solving B / (P + 2B) ≤ e for
            B gives e × P / (1 − 2e). From 50% equity on, any bet is a call. With 30% equity in a pot of 100, call up to
            75 and fold to anything bigger.
          </p>
        </Panel>
        <Panel title="Every candidate action gets an EV">
          <CodeBlock>{EV_FORMULA}</CodeBlock>
          <p className="mt-4 text-sm leading-relaxed text-console-soft">
            After the flop the engine scores fold, check or call, and two to four bet sizes picked from the street and
            the board texture, then plays the highest. Opponents continue against a bet with the share of their range
            that has the equity to call, so a pure bluff never shows a profit unless the opponent model says they fold
            too often.
          </p>
        </Panel>
      </div>
    </Section>
  );
}

interface SliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  unit: string;
  onChange: (value: number) => void;
}

function Slider({ label, value, min, max, step, unit, onChange }: SliderProps) {
  return (
    <label className="block">
      <span className="flex justify-between text-sm font-bold text-console-ink">
        {label}
        <span className="font-mono text-sky-ink">
          {value}
          {unit}
        </span>
      </span>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
        className="mt-2 w-full accent-sky"
      />
    </label>
  );
}

function Readout({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-2xl border border-console-rim bg-white px-3 py-2">
      <p className="text-[10px] font-extrabold uppercase tracking-widest text-console-steel">{label}</p>
      <p className="font-mono text-lg font-bold tabular-nums text-console-ink">{value}</p>
    </div>
  );
}

function EquityGauge({ realized, required }: { realized: number; required: number }) {
  return (
    <div>
      <div className="relative h-10 rounded-full border border-console-rim bg-console-stripe">
        <div className="h-full rounded-full bg-sky transition-[width] duration-300" style={{ width: `${realized * 100}%` }} />
        <div className="absolute -top-2 bottom-[-8px] w-1 rounded-full bg-console-ink transition-[left] duration-300" style={{ left: `calc(${required * 100}% - 2px)` }} />
      </div>
      <div className="mt-2 flex justify-between text-xs text-console-steel">
        <span>0%</span>
        <span>
          <span className="mr-1 inline-block h-2 w-2 rounded-full bg-sky" />
          realized equity
          <span className="ml-3 mr-1 inline-block h-2 w-1 bg-console-ink" />
          price of the call
        </span>
        <span>100%</span>
      </div>
    </div>
  );
}
