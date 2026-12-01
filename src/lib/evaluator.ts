import { RANKS_PER_SUIT } from "./cards";

export const CATEGORY_NAMES = [
  "High card",
  "Pair",
  "Two pair",
  "Three of a kind",
  "Straight",
  "Flush",
  "Full house",
  "Four of a kind",
  "Straight flush",
] as const;

const HighCard = 0;
const Pair = 1;
const TwoPair = 2;
const ThreeOfAKind = 3;
const Straight = 4;
const Flush = 5;
const FullHouse = 6;
const FourOfAKind = 7;
const StraightFlush = 8;

const ACE = 12;
const FIVE = 3;
const WHEEL_MASK = (1 << ACE) | 0b1111;
const NO_RANK = -1;

const rankCounts = new Uint8Array(RANKS_PER_SUIT);
const suitCounts = new Uint8Array(4);
const suitRankMasks = new Uint16Array(4);
const pickedRanks = new Int8Array(5);

function highestStraight(rankMask: number): number {
  for (let high = ACE; high >= 4; high--) {
    const window = 0b11111 << (high - 4);
    if ((rankMask & window) === window) {
      return high;
    }
  }
  return (rankMask & WHEEL_MASK) === WHEEL_MASK ? FIVE : NO_RANK;
}

function strength(category: number, ranks: ArrayLike<number>, count: number): number {
  let value = category;
  for (let slot = 0; slot < 5; slot++) {
    value = value * 16 + (slot < count ? ranks[slot] + 1 : 0);
  }
  return value;
}

function pickHighest(count: number, skipA: number, skipB: number, fromMask: number): number {
  let picked = 0;
  for (let rank = ACE; rank >= 0 && picked < count; rank--) {
    if (rank !== skipA && rank !== skipB && (fromMask >> rank) & 1) {
      pickedRanks[picked++] = rank;
    }
  }
  return picked;
}

function rankAtCount(wanted: number, skip: number): number {
  for (let rank = ACE; rank >= 0; rank--) {
    if (rank !== skip && rankCounts[rank] >= wanted) {
      return rank;
    }
  }
  return NO_RANK;
}

/**
 * Strength of the best five-card hand among `cards` (indices 0..51, at most 7).
 * A higher number always means a stronger hand; equal numbers split the pot.
 */
export function evaluate(cards: ArrayLike<number>, length: number = cards.length): number {
  rankCounts.fill(0);
  suitCounts.fill(0);
  suitRankMasks.fill(0);
  let rankMask = 0;
  for (let position = 0; position < length; position++) {
    const rank = cards[position] % RANKS_PER_SUIT;
    const suit = (cards[position] / RANKS_PER_SUIT) | 0;
    rankCounts[rank]++;
    suitCounts[suit]++;
    suitRankMasks[suit] |= 1 << rank;
    rankMask |= 1 << rank;
  }

  let flushMask = 0;
  for (let suit = 0; suit < 4; suit++) {
    if (suitCounts[suit] >= 5) {
      flushMask = suitRankMasks[suit];
    }
  }
  if (flushMask) {
    const straightFlushHigh = highestStraight(flushMask);
    if (straightFlushHigh !== NO_RANK) {
      return strength(StraightFlush, [straightFlushHigh], 1);
    }
  }

  const quads = rankAtCount(4, NO_RANK);
  if (quads !== NO_RANK) {
    pickHighest(1, quads, NO_RANK, rankMask);
    return strength(FourOfAKind, [quads, pickedRanks[0]], 2);
  }

  const trips = rankAtCount(3, NO_RANK);
  const pairUnderTrips = trips === NO_RANK ? NO_RANK : rankAtCount(2, trips);
  if (trips !== NO_RANK && pairUnderTrips !== NO_RANK) {
    return strength(FullHouse, [trips, pairUnderTrips], 2);
  }

  if (flushMask) {
    const count = pickHighest(5, NO_RANK, NO_RANK, flushMask);
    return strength(Flush, pickedRanks, count);
  }

  const straightHigh = highestStraight(rankMask);
  if (straightHigh !== NO_RANK) {
    return strength(Straight, [straightHigh], 1);
  }

  if (trips !== NO_RANK) {
    pickHighest(2, trips, NO_RANK, rankMask);
    return strength(ThreeOfAKind, [trips, pickedRanks[0], pickedRanks[1]], 3);
  }

  const topPair = rankAtCount(2, NO_RANK);
  const secondPair = topPair === NO_RANK ? NO_RANK : rankAtCount(2, topPair);
  if (secondPair !== NO_RANK) {
    pickHighest(1, topPair, secondPair, rankMask);
    return strength(TwoPair, [topPair, secondPair, pickedRanks[0]], 3);
  }

  if (topPair !== NO_RANK) {
    pickHighest(3, topPair, NO_RANK, rankMask);
    return strength(Pair, [topPair, pickedRanks[0], pickedRanks[1], pickedRanks[2]], 4);
  }

  const count = pickHighest(5, NO_RANK, NO_RANK, rankMask);
  return strength(HighCard, pickedRanks, count);
}

export function categoryOf(handStrength: number): number {
  return Math.floor(handStrength / 16 ** 5);
}
