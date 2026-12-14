import assert from 'node:assert/strict';
import test from 'node:test';
import { recordReplayStep, selectReplayStep } from '../src/domain/replay.ts';

const preflop = {
  table: { pot: 0, board: [], blinds: { small: 1, big: 2 } },
  update: {
    street: 'Preflop',
    recorded_a_finished_hand: false,
    history: [],
    advice: { instruction: 'Call 2', ev_by_action: [] },
  },
};

const flop = {
  table: { ...preflop.table, pot: 4, board: ['Ah', 'Ks', '2h'] },
  update: {
    street: 'Flop',
    recorded_a_finished_hand: false,
    history: [{ seat: 1, street: 'Preflop', action: { Call: { to: 2 } } }],
    advice: { instruction: 'Check', ev_by_action: [{ instruction: 'Check', ev: 1.25 }] },
  },
};

const nextHand = { ...preflop, update: { ...preflop.update, recorded_a_finished_hand: true } };

test('starts empty and follows the newest recorded step by default', () => {
  assert.equal(selectReplayStep([], null), null);
  const first = recordReplayStep([], preflop);
  const hands = recordReplayStep(first, flop);
  assert.equal(first[0].steps.length, 1);
  assert.equal(hands.length, 1);
  assert.deepEqual(selectReplayStep(hands, null), { hand: hands[0], stepIndex: 1 });
  assert.deepEqual(hands[0].steps, [preflop, flop]);
});

test('keeps same-street updates and snapshots with no decision in order', () => {
  const waiting = { ...flop, update: { ...flop.update, advice: null } };
  const failed = { ...waiting, update: { ...waiting.update, advice_error: 'Missing range' } };
  const hands = [flop, waiting, failed].reduce(recordReplayStep, []);
  assert.deepEqual(hands[0].steps, [flop, waiting, failed]);
});

test('a new hand on the same street preserves a selected step in the older hand', () => {
  const hands = [preflop, nextHand, flop].reduce(recordReplayStep, []);
  assert.deepEqual(hands.map((hand) => hand.id), [2, 1]);
  const selected = selectReplayStep(hands, { handId: 1, stepIndex: 0 });
  assert.deepEqual(selected.hand.steps[selected.stepIndex], preflop);
  assert.deepEqual(hands[0].steps, [nextHand, flop]);
});

test('retains the current hand and 19 previous hands, including every step', () => {
  let hands = recordReplayStep([], preflop);
  for (let index = 0; index < 20; index++) {
    hands = recordReplayStep(hands, nextHand);
    hands = recordReplayStep(hands, flop);
  }
  assert.equal(hands.length, 20);
  assert.equal(hands[0].id, 21);
  assert.equal(hands.at(-1).id, 2);
  assert(hands.every((hand) => hand.steps.length === 2));
  assert.deepEqual(selectReplayStep(hands, { handId: 1, stepIndex: 0 }), { hand: hands[0], stepIndex: 1 });
});
