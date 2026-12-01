import type { Card } from "./lib/cards";

export interface Chapter {
  readonly id: string;
  readonly title: string;
  readonly card: Card;
}

export const CHAPTERS: readonly Chapter[] = [
  { id: "start", title: "Start", card: { rank: 14, suit: "s" } },
  { id: "pipeline", title: "Pipeline", card: { rank: 2, suit: "h" } },
  { id: "eyes", title: "Eyes", card: { rank: 3, suit: "d" } },
  { id: "bits", title: "Bits", card: { rank: 4, suit: "c" } },
  { id: "monte-carlo", title: "Monte Carlo", card: { rank: 5, suit: "s" } },
  { id: "ranges", title: "Ranges", card: { rank: 6, suit: "h" } },
  { id: "price", title: "Price & EV", card: { rank: 7, suit: "d" } },
  { id: "opponents", title: "Opponents", card: { rank: 8, suit: "c" } },
  { id: "simulator", title: "Simulator", card: { rank: 9, suit: "s" } },
];
