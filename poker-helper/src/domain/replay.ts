import type { TableUpdate } from './advisor';
import type { TableDraft } from './tableDraft';

export const REPLAY_HAND_LIMIT = 20;

export interface ReplayStep {
  readonly table: TableDraft;
  readonly update: TableUpdate;
}

export interface ReplayPosition {
  readonly handId: number;
  readonly stepIndex: number;
}

export interface ReplayHand {
  readonly id: number;
  readonly steps: readonly ReplayStep[];
}

export const recordReplayStep = (hands: readonly ReplayHand[], step: ReplayStep): readonly ReplayHand[] => {
  const current = hands[0];
  if (!current || step.update.recorded_a_finished_hand) {
    const hand = { id: (current?.id ?? 0) + 1, steps: [step] };
    return [hand, ...hands.slice(0, REPLAY_HAND_LIMIT - 1)];
  }
  return [{ ...current, steps: [...current.steps, step] }, ...hands.slice(1)];
};

export const selectReplayStep = (hands: readonly ReplayHand[], position: ReplayPosition | null) => {
  const current = hands[0];
  if (!current) return null;
  if (position) {
    const hand = hands.find((item) => item.id === position.handId);
    if (hand?.steps[position.stepIndex]) return { hand, stepIndex: position.stepIndex };
  }
  return { hand: current, stepIndex: current.steps.length - 1 };
};
