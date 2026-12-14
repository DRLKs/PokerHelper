import assert from 'node:assert/strict';
import test from 'node:test';
import { selectReplayStep } from '../src/domain/replay.ts';

const preflop = {
  street: 'Preflop',
  table: { pot: 0, board: [], hero_cards: ['7c', '7s'] },
  history: [],
  advice: { instruction: 'Call 2', ev_by_action: [] },
};

const flop = {
  street: 'Flop',
  table: { ...preflop.table, pot: 4, board: ['Ah', 'Ks', '2h'] },
  history: [{ seat: 1, street: 'Preflop', action: { Call: { to: 2 } } }],
  advice: { instruction: 'Check', ev_by_action: [{ instruction: 'Check', ev: 1.25 }] },
};

const saved = { id: 8, steps: [preflop, flop] };
const current = { id: 9, steps: [preflop] };

test('starts empty and opens the newest saved step before any new observation', () => {
  assert.equal(selectReplayStep([], null), null);
  assert.deepEqual(selectReplayStep([saved], null), { hand: saved, stepIndex: 1 });
  assert.deepEqual(selectReplayStep([current, saved], null), { hand: current, stepIndex: 0 });
});

test('a selection in a saved hand survives the first new observation', () => {
  const position = { handId: 8, stepIndex: 1 };
  const selection = selectReplayStep([current, saved], position);
  assert.deepEqual(selection.hand.steps[selection.stepIndex], flop);
});

test('a missing hand or step falls back to the latest observation', () => {
  const latest = { hand: saved, stepIndex: 1 };
  assert.deepEqual(selectReplayStep([saved], { handId: 1, stepIndex: 0 }), latest);
  assert.deepEqual(selectReplayStep([saved], { handId: 8, stepIndex: 2 }), latest);
});
