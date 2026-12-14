import type { TableSnapshot, TableUpdate } from './advisor';

export interface ReplayStep extends Pick<TableUpdate, 'street' | 'history' | 'advice' | 'advice_error'> {
  readonly table: TableSnapshot;
}

export interface ReplayHistory {
  readonly hands: readonly ReplayHand[];
  readonly has_current_hand: boolean;
  readonly warning: string | null;
}

export interface ReplayPosition {
  readonly handId: number;
  readonly stepIndex: number;
}

export interface ReplayHand {
  readonly id: number;
  readonly steps: readonly ReplayStep[];
}

export const selectReplayStep = (hands: readonly ReplayHand[], position: ReplayPosition | null) => {
  const current = hands[0];
  if (!current) return null;
  if (position) {
    const hand = hands.find((item) => item.id === position.handId);
    if (hand?.steps[position.stepIndex]) return { hand, stepIndex: position.stepIndex };
  }
  return { hand: current, stepIndex: current.steps.length - 1 };
};
