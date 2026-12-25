import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import {
  correctedReading,
  emptyTableReading,
  inferredSeatStatus,
  inferredStreet,
  reviewedDraft,
} from '../src/domain/screenshot.ts';

const fixture = name => JSON.parse(readFileSync(new URL(`../computer_vision/tests/tables/${name}.json`, import.meta.url)));
const preflop = fixture('preflop');
const review = fixture('preflop-review');

const fields = {
  hero: 'Js 9d', board: '', heroSeat: '3', dealer: '2', street: 'Preflop', pot: '350', call: '50',
  small: '50', big: '100', ante: '0',
};
preflop.table.seats.forEach(({ stack, bet }, index) => {
  fields[`stack-${index}`] = stack;
  fields[`bet-${index}`] = bet;
  fields[`status-${index}`] = review.statuses[index];
});

test('sends the reviewed fields and original evidence without the image', () => {
  const request = correctedReading(preflop.table, fields);
  assert.deepEqual(request.review, review);
  assert.deepEqual(request.observation, { ...preflop, board_candidate: [] });
});

test('preserves displayed units and keeps corrections separate from the detector output', () => {
  const flop = fixture('flop-bet');
  const corrected = { ...fields, hero: '  10s  2d ', board: '7h 3c 2c', collected: '113,400', 'stack-0': '$12.50' };
  const { observation } = correctedReading(flop.table, corrected);
  assert.equal(observation.table.seats[0].stack, '$12.50');
  assert.equal(observation.table.collected_pot, '113,400');
  assert.deepEqual(observation.hero_candidate, ['10s', '2d']);
  assert.deepEqual(observation.board_candidate, flop.board_candidate);
  assert.deepEqual(flop, fixture('flop-bet'));
  assert.throws(() => correctedReading(flop.table, fields));
});

test('missing values and imprecise blinds never become confirmed amounts', () => {
  for (const name of ['heroSeat', 'dealer', 'hero', 'pot', 'call', 'street', 'small', 'big', 'ante', 'status-0', 'stack-1', 'bet-3']) {
    assert.throws(() => correctedReading(preflop.table, { ...fields, [name]: '  ' }));
  }
  for (const small of ['0.1', '1e3', '-2', '9007199254740993']) {
    assert.throws(() => correctedReading(preflop.table, { ...fields, small }));
  }
  assert.throws(() => correctedReading(preflop.table, { ...fields, hero: 'Js' }));
});

test('fills a fresh draft from the validated snapshot with no names or double-counted bets', () => {
  const draft = reviewedDraft({
    version: 2, hero_seat: 3, button_seat: 2, hero_cards: ['10s', '9d'], board: ['Ah', '2c', '3d'],
    blinds: review.blinds, pot: 500,
    seats: review.statuses.map(status => ({ status, stack: 1000, committed_this_street: 25 })),
  });
  assert.equal(draft.pot, 500);
  assert.equal(draft.heroSeat, 3);
  assert.equal(draft.buttonSeat, 2);
  assert.deepEqual(draft.heroCards[0], { rank: 'T', suit: 's' });
  assert.deepEqual(draft.board[2], { rank: '3', suit: 'd' });
  assert.deepEqual(draft.seats[2], { name: '', status: 'folded', stack: 1000, committed: 25 });
});

test('allows empty seats without stack or bet text', () => {
  const table = {
    ...preflop.table,
    seats: preflop.table.seats.map((seat, index) =>
      index === 0 ? { stack: null, bet: null, evidence: 'empty' } : seat,
    ),
  };
  const withEmpty = { ...fields, 'status-0': 'empty', 'stack-0': '', 'bet-0': '' };
  const request = correctedReading(table, withEmpty);
  assert.equal(request.review.statuses[0], 'empty');
  assert.deepEqual(request.observation.table.seats[0], {
    evidence: 'empty',
    stack: null,
    bet: null,
  });
});

test('supports manual review when no table layout was detected', () => {
  const blank = emptyTableReading();
  assert.equal(blank.seats.length, 6);
  assert.equal(blank.hero_seat, null);
  assert.equal(blank.button_seat, null);

  const manual = {
    ...fields,
    'status-0': 'empty',
    'stack-0': '',
    'bet-0': '',
  };
  const request = correctedReading(null, manual);
  assert.equal(request.observation.table.collected_pot, null);
  assert.equal(request.observation.table.seats[0].evidence, 'unknown');
  assert.equal(request.observation.table.seats[0].stack, null);
  assert.equal(request.review.statuses[0], 'empty');
  assert.equal(request.observation.table.seats[3].stack, fields['stack-3']);
});

test('infers street from board count and seat status from vision evidence', () => {
  assert.equal(inferredStreet(null), 'Preflop');
  assert.equal(inferredStreet([]), 'Preflop');
  assert.equal(inferredStreet(['Ah', '7c', '2d']), 'Flop');
  assert.equal(inferredStreet(['Ah', '7c', '2d', 'Kd']), 'Turn');
  assert.equal(inferredStreet(['Ah', '7c', '2d', 'Kd', '9s']), 'River');
  assert.equal(inferredStreet(['Ah', '7c']), '');

  assert.equal(inferredSeatStatus('cards_visible', '10,000'), 'active');
  assert.equal(inferredSeatStatus('cards_visible', '$0.00'), 'all_in');
  assert.equal(inferredSeatStatus('dimmed', '8,000'), 'folded');
  assert.equal(inferredSeatStatus('empty', null), 'empty');
  assert.equal(inferredSeatStatus('occupied', '5,000'), '');
  assert.equal(inferredSeatStatus('unknown', null), '');
});
