import type { Chips, Recommendation, WagerBounds, WagerResponse } from './advisor';

export const parseWager = (input: string, bounds: WagerBounds): Chips | null => {
  const text = input.trim();
  if (!/^\d+$/.test(text)) return null;
  const total = Number(text);
  return Number.isSafeInteger(total) && total >= bounds.min_to && total <= bounds.max_to
    ? total
    : null;
};

export const matchesWager = (reply: WagerResponse, action: Recommendation, total: Chips): boolean => {
  if (reply.opponent_total !== total) return false;
  switch (action.kind) {
    case 'check':
      return reply.after.kind === 'check';
    case 'bet_to':
    case 'raise_to':
      return reply.after.kind === action.kind && reply.after.total === action.total;
    default:
      return false;
  }
};
