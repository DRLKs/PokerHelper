import { DECK_SIZE } from "./cards";
import { evaluate } from "./evaluator";

const HAND_SIZE = 2;
const FULL_BOARD = 5;
const MAX_SEVEN_CARDS = 7;

export interface Spot {
  readonly hero: readonly [number, number];
  readonly board: readonly number[];
  readonly opponents: number;
}

export type DealOutcome = "win" | "split" | "loss";

export interface DealRecord {
  readonly board: number[];
  readonly opponentHands: number[][];
  readonly outcome: DealOutcome;
}

export interface Estimate {
  readonly deals: number;
  readonly equity: number;
  readonly standardError: number;
}

function choose(n: number, r: number): number {
  if (r > n) {
    return 0;
  }
  let result = 1;
  for (let i = 0; i < r; i++) {
    result = (result * (n - i)) / (i + 1);
  }
  return result;
}

/**
 * Distinct deals the engine would have to enumerate: board completions times
 * the ways to hand two cards to each opponent. Same formula as `exact_deal_count`
 * in `poker_agent/src/probability.rs`.
 */
export function exactDealCount(deckLength: number, boardMissing: number, opponents: number): number {
  const cardsAfterBoard = deckLength - boardMissing;
  let pairings = 1;
  for (let opponent = 1; opponent <= opponents; opponent++) {
    pairings *= 2 * opponent - 1;
  }
  return Math.round(choose(deckLength, boardMissing) * choose(cardsAfterBoard, HAND_SIZE * opponents) * pairings);
}

/** A running Monte Carlo estimate of the hero's share of the pot. */
export class MonteCarloRun {
  private readonly deck: Uint8Array;
  private readonly boardMissing: number;
  private readonly needed: number;
  private readonly heroCards = new Uint8Array(MAX_SEVEN_CARDS);
  private readonly opponentCards = new Uint8Array(MAX_SEVEN_CARDS);
  private shareSum = 0;
  private shareSquareSum = 0;
  private dealCount = 0;

  constructor(private readonly spot: Spot) {
    const known = new Set<number>([...spot.hero, ...spot.board]);
    this.deck = Uint8Array.from({ length: DECK_SIZE }, (_, index) => index).filter((index) => !known.has(index));
    this.boardMissing = FULL_BOARD - spot.board.length;
    this.needed = this.boardMissing + HAND_SIZE * spot.opponents;
    this.heroCards[0] = spot.hero[0];
    this.heroCards[1] = spot.hero[1];
    spot.board.forEach((card, position) => {
      this.heroCards[HAND_SIZE + position] = card;
      this.opponentCards[HAND_SIZE + position] = card;
    });
  }

  get deckLength(): number {
    return this.deck.length;
  }

  /** Moves `needed` random cards to the front of the deck: a partial Fisher-Yates shuffle. */
  private shuffleFront(): void {
    for (let position = 0; position < this.needed; position++) {
      const swapWith = position + Math.floor(Math.random() * (this.deck.length - position));
      const card = this.deck[position];
      this.deck[position] = this.deck[swapWith];
      this.deck[swapWith] = card;
    }
  }

  private dealOne(): DealOutcome {
    this.shuffleFront();
    const knownBoard = this.spot.board.length;
    for (let drawn = 0; drawn < this.boardMissing; drawn++) {
      this.heroCards[HAND_SIZE + knownBoard + drawn] = this.deck[drawn];
      this.opponentCards[HAND_SIZE + knownBoard + drawn] = this.deck[drawn];
    }
    const heroStrength = evaluate(this.heroCards, MAX_SEVEN_CARDS);
    let ties = 0;
    for (let opponent = 0; opponent < this.spot.opponents; opponent++) {
      const first = this.boardMissing + opponent * HAND_SIZE;
      this.opponentCards[0] = this.deck[first];
      this.opponentCards[1] = this.deck[first + 1];
      const opponentStrength = evaluate(this.opponentCards, MAX_SEVEN_CARDS);
      if (opponentStrength > heroStrength) {
        this.record(0);
        return "loss";
      }
      ties += opponentStrength === heroStrength ? 1 : 0;
    }
    this.record(1 / (ties + 1));
    return ties === 0 ? "win" : "split";
  }

  private record(share: number): void {
    this.shareSum += share;
    this.shareSquareSum += share * share;
    this.dealCount++;
  }

  /** Plays `deals` more deals and returns the most recent one. */
  run(deals: number): DealRecord | undefined {
    let outcome: DealOutcome = "loss";
    for (let dealt = 0; dealt < deals; dealt++) {
      outcome = this.dealOne();
    }
    if (deals === 0) {
      return undefined;
    }
    const board = [...this.spot.board, ...this.deck.slice(0, this.boardMissing)];
    const opponentHands = Array.from({ length: this.spot.opponents }, (_, opponent) => {
      const first = this.boardMissing + opponent * HAND_SIZE;
      return [this.deck[first], this.deck[first + 1]];
    });
    return { board, opponentHands, outcome };
  }

  estimate(): Estimate {
    if (this.dealCount === 0) {
      return { deals: 0, equity: 0, standardError: 0 };
    }
    const mean = this.shareSum / this.dealCount;
    const variance = Math.max(0, this.shareSquareSum / this.dealCount - mean * mean);
    return { deals: this.dealCount, equity: mean, standardError: Math.sqrt(variance / this.dealCount) };
  }
}
