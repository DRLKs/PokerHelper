export type Suit = "h" | "d" | "c" | "s";

export const SUITS_BY_LANE: readonly Suit[] = ["h", "d", "c", "s"];
export const RANKS_PER_SUIT = 13;
export const DECK_SIZE = 52;

export interface Card {
  readonly rank: number;
  readonly suit: Suit;
}

const SUIT_SYMBOLS: Record<Suit, string> = { h: "♥", d: "♦", c: "♣", s: "♠" };
const SUIT_NAMES: Record<Suit, string> = { h: "hearts", d: "diamonds", c: "clubs", s: "spades" };
const FACE_LABELS: Record<number, string> = { 14: "A", 13: "K", 12: "Q", 11: "J", 10: "10" };
const NOTATION_RANKS = "23456789TJQKA";

export function suitSymbol(suit: Suit): string {
  return SUIT_SYMBOLS[suit];
}

export function suitName(suit: Suit): string {
  return SUIT_NAMES[suit];
}

export function isRedSuit(suit: Suit): boolean {
  return suit === "h" || suit === "d";
}

export function rankLabel(rank: number): string {
  return FACE_LABELS[rank] ?? String(rank);
}

export function rankNotation(rank: number): string {
  return NOTATION_RANKS[rank - 2];
}

/** Parses cards written as rank + suit, such as `"As"` or `"Td"`. Throws on anything else. */
export function parseCard(text: string): Card {
  const rank = NOTATION_RANKS.indexOf(text[0]) + 2;
  const suit = text[1] as Suit;
  if (rank < 2 || !SUITS_BY_LANE.includes(suit) || text.length !== 2) {
    throw new Error(`"${text}" is not a card`);
  }
  return { rank, suit };
}

export function parseCards(text: string): Card[] {
  return text.split(" ").filter(Boolean).map(parseCard);
}

/** Index 0..51, laid out like the engine: one block of 13 ranks per suit lane. */
export function cardIndex(card: Card): number {
  return SUITS_BY_LANE.indexOf(card.suit) * RANKS_PER_SUIT + card.rank - 2;
}

export function cardFromIndex(index: number): Card {
  return {
    rank: (index % RANKS_PER_SUIT) + 2,
    suit: SUITS_BY_LANE[Math.floor(index / RANKS_PER_SUIT)],
  };
}

/** Bit of the card in the engine's 64-bit mask: suit lane × 16 + rank − 2. */
export function engineBit(card: Card): number {
  return SUITS_BY_LANE.indexOf(card.suit) * 16 + card.rank - 2;
}
