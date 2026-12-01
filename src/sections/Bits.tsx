import { useMemo, useState } from "react";
import { Panel, Section } from "../components/Section";
import { type Card, SUITS_BY_LANE, cardIndex, engineBit, isRedSuit, parseCards, rankNotation, suitName, suitSymbol } from "../lib/cards";
import { CATEGORY_NAMES, categoryOf, evaluate } from "../lib/evaluator";

const MAX_CARDS = 7;
const LANE_BITS = 16;
const RANKS = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];

const PRESETS: Record<string, string> = {
  "Wheel straight": "As 2d 3c 4h 5s Kd 9c",
  Flush: "Ah Th 7h 4h 2h Kd 9c",
  "Full house": "Ks Kh Kd 9c 9s 4h 2d",
  "Two pair": "As Kh Kd 9c 9s 4h 2d",
};

function cardKey(card: Card): string {
  return `${card.rank}${card.suit}`;
}

function maskOf(cards: Card[]): bigint {
  return cards.reduce((mask, card) => mask | (1n << BigInt(engineBit(card))), 0n);
}

export function Bits() {
  const [cards, setCards] = useState<Card[]>(() => parseCards(PRESETS["Two pair"]));
  const selected = useMemo(() => new Set(cards.map(cardKey)), [cards]);
  const mask = maskOf(cards);
  const category = cards.length >= 5 ? CATEGORY_NAMES[categoryOf(evaluate(cards.map(cardIndex)))] : "Pick at least 5 cards";

  const toggle = (card: Card) =>
    setCards((current) => {
      if (selected.has(cardKey(card))) {
        return current.filter((other) => cardKey(other) !== cardKey(card));
      }
      return current.length < MAX_CARDS ? [...current, card] : current;
    });

  return (
    <Section
      id="bits"
      chapter="Chapter 4 · Bits"
      title="A hand is one 64-bit number"
      lead={
        <p>
          The evaluator runs millions of times per decision, so it never builds a list of cards. A set of cards is a
          single <span className="code-inline">u64</span>: each suit owns a 16-bit lane, and the bit inside the lane is
          the rank. Pairs, flushes and straights come from bit tricks on that number, with no allocation. Click the
          grid to change the seven cards.
        </p>
      }
    >
      <div className="tile overflow-hidden p-4 sm:p-6">
        <div className="mb-4 flex flex-wrap gap-2">
          {Object.entries(PRESETS).map(([name, notation]) => (
            <button key={name} type="button" className="pill-button" onClick={() => setCards(parseCards(notation))}>
              {name}
            </button>
          ))}
        </div>
        <div className="overflow-x-auto pb-2">
          <table className="mx-auto border-separate border-spacing-1 font-mono text-xs">
            <thead>
              <tr>
                <th className="w-20" />
                {Array.from({ length: LANE_BITS }, (_, bit) => LANE_BITS - 1 - bit).map((bit) => (
                  <th key={bit} className="w-8 pb-1 text-center font-normal text-console-steel">
                    {bit < RANKS.length ? rankNotation(RANKS[bit]) : "·"}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {[...SUITS_BY_LANE].reverse().map((suit) => (
                <tr key={suit}>
                  <th className={`pr-2 text-right text-sm font-bold ${isRedSuit(suit) ? "text-suit-red" : "text-suit-black"}`}>
                    {suitSymbol(suit)} <span className="text-[10px] font-normal text-console-steel">lane {SUITS_BY_LANE.indexOf(suit)}</span>
                  </th>
                  {Array.from({ length: LANE_BITS }, (_, bit) => LANE_BITS - 1 - bit).map((bit) => {
                    if (bit >= RANKS.length) {
                      return (
                        <td key={bit}>
                          <span className="block h-9 w-8 rounded-md bg-console-stripe" />
                        </td>
                      );
                    }
                    const card: Card = { rank: RANKS[bit], suit };
                    const isSet = selected.has(cardKey(card));
                    return (
                      <td key={bit}>
                        <button
                          type="button"
                          onClick={() => toggle(card)}
                          aria-pressed={isSet}
                          aria-label={`${rankNotation(card.rank)} of ${suitName(suit)}`}
                          className={`block h-9 w-8 rounded-md border text-sm font-bold transition ${
                            isSet
                              ? "border-sky-deep bg-sky text-white shadow-[0_2px_0_#0b8cc4]"
                              : "border-console-rim bg-white text-console-rim hover:border-sky hover:text-sky"
                          }`}
                        >
                          {isSet ? 1 : 0}
                        </button>
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className="mt-4 grid min-w-0 gap-3 sm:grid-cols-[1fr_auto]">
          <p className="break-all rounded-2xl bg-console-ink px-4 py-3 font-mono text-sm text-sky-glow">
            mask = 0x{mask.toString(16).padStart(16, "0")}
          </p>
          <p className="rounded-2xl border-2 border-sky bg-sky-glow px-4 py-3 text-center font-extrabold text-sky-ink">{category}</p>
        </div>
      </div>

      <div className="mt-10 grid min-w-0 gap-6 lg:grid-cols-2">
        <Panel title="Strength is a number you can compare">
          <p className="mb-5 text-sm leading-relaxed text-console-soft">
            <span className="code-inline">evaluate</span> returns a <span className="code-inline">u32</span> where a
            bigger value always beats a smaller one and equal values split the pot. Both rank fields are 13-bit masks,
            so comparing them as integers compares the highest differing rank first.
          </p>
          <div className="flex h-14 overflow-hidden rounded-2xl border border-console-rim font-mono text-[11px] font-bold">
            <div className="flex w-[16%] flex-col items-center justify-center bg-sky text-white">
              <span>category</span>
              <span className="font-normal opacity-80">bits 26+</span>
            </div>
            <div className="flex w-[42%] flex-col items-center justify-center border-x-2 border-white bg-sky-light text-console-ink">
              <span>primary ranks</span>
              <span className="font-normal opacity-80">bits 13 to 25</span>
            </div>
            <div className="flex w-[42%] flex-col items-center justify-center bg-sky-glow text-console-ink">
              <span>kicker ranks</span>
              <span className="font-normal opacity-80">bits 0 to 12</span>
            </div>
          </div>
        </Panel>
        <Panel title="Nine categories, highest wins">
          <ol className="grid min-w-0 grid-cols-1 gap-1.5 text-sm sm:grid-cols-3">
            {CATEGORY_NAMES.map((name, value) => (
              <li
                key={name}
                className={`flex items-center gap-2 rounded-xl px-2 py-1.5 ${name === category ? "bg-sky text-white" : "bg-console-white text-console-soft"}`}
              >
                <span className="font-mono text-xs opacity-70">{value}</span>
                <span className="font-bold">{name}</span>
              </li>
            ))}
          </ol>
        </Panel>
      </div>
    </Section>
  );
}
