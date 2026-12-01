import { rankNotation } from "./cards";

export const GRID_RANKS = [14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2] as const;
const TOTAL_COMBOS = 1326;

export type HandShape = "pair" | "suited" | "offsuit";

export interface HandClass {
  readonly high: number;
  readonly low: number;
  readonly shape: HandShape;
}

export function handClassAt(row: number, column: number): HandClass {
  const rowRank = GRID_RANKS[row];
  const columnRank = GRID_RANKS[column];
  if (row === column) {
    return { high: rowRank, low: rowRank, shape: "pair" };
  }
  if (row < column) {
    return { high: rowRank, low: columnRank, shape: "suited" };
  }
  return { high: columnRank, low: rowRank, shape: "offsuit" };
}

export function handClassLabel(hand: HandClass): string {
  const ranks = rankNotation(hand.high) + rankNotation(hand.low);
  switch (hand.shape) {
    case "pair":
      return ranks;
    case "suited":
      return `${ranks}s`;
    case "offsuit":
      return `${ranks}o`;
  }
}

export function comboCount(hand: HandClass): number {
  switch (hand.shape) {
    case "pair":
      return 6;
    case "suited":
      return 4;
    case "offsuit":
      return 12;
  }
}

function rankFromNotation(symbol: string): number {
  const rank = "23456789TJQKA".indexOf(symbol) + 2;
  if (rank < 2) {
    throw new Error(`"${symbol}" is not a rank`);
  }
  return rank;
}

function expandToken(token: string): string[] {
  const high = rankFromNotation(token[0]);
  const low = rankFromNotation(token[1]);
  const isOpenEnded = token.endsWith("+");
  if (high === low) {
    const top = isOpenEnded ? 14 : high;
    return Array.from({ length: top - high + 1 }, (_, step) => rankNotation(high + step).repeat(2));
  }
  const suffix = token[2];
  const topKicker = isOpenEnded ? high - 1 : low;
  return Array.from(
    { length: topKicker - low + 1 },
    (_, step) => rankNotation(high) + rankNotation(low + step) + suffix,
  );
}

/** Hand classes in a range written in the engine's chart notation (`22+, A2s+, KQo`). */
export function parseRange(notation: string): Set<string> {
  return new Set(notation.split(",").map((token) => token.trim()).filter(Boolean).flatMap(expandToken));
}

export function rangeShare(hands: Set<string>): number {
  let combos = 0;
  for (let row = 0; row < GRID_RANKS.length; row++) {
    for (let column = 0; column < GRID_RANKS.length; column++) {
      const hand = handClassAt(row, column);
      if (hands.has(handClassLabel(hand))) {
        combos += comboCount(hand);
      }
    }
  }
  return combos / TOTAL_COMBOS;
}

export const OPENING_CHARTS = {
  UTG: "22+, A2s+, KTs+, QTs+, JTs, T9s, 98s, AJo+, KQo",
  HJ: "22+, A2s+, K9s+, Q9s+, J9s+, T9s, 98s, 87s, ATo+, KJo+",
  CO: "22+, A2s+, K6s+, Q8s+, J8s+, T8s+, 97s+, 86s+, 76s, 65s, 54s, A8o+, KTo+, QTo+, JTo",
  BTN: "22+, A2s+, K2s+, Q4s+, J6s+, T6s+, 96s+, 85s+, 74s+, 64s+, 53s+, 43s, A2o+, K8o+, Q9o+, J9o+, T8o+, 98o",
  SB: "22+, A2s+, K2s+, Q5s+, J7s+, T7s+, 97s+, 86s+, 75s+, 65s, 54s, A4o+, K9o+, QTo+, JTo",
} as const;

export type OpeningSeat = keyof typeof OPENING_CHARTS;
