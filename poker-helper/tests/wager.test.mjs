import assert from 'node:assert/strict';
import test from 'node:test';
import { matchesWager, parseWager } from '../src/domain/wager.ts';
import { describeWagerResponse, responsePlanGuidance } from '../src/presentation/format.ts';

const bounds = { min_to: 20, max_to: 195 };
const bet = { kind: 'bet_to', total: 10 };
const call = {
  after: bet,
  opponent_total: 31,
  response: 'call',
  recommendation: { kind: 'call', amount: 21 },
};

test('accepts both legal endpoints and unlisted totals', () => {
  assert.equal(parseWager('20', bounds), 20);
  assert.equal(parseWager(' 31 ', bounds), 31);
  assert.equal(parseWager('195', bounds), 195);
});

test('rejects invalid totals without rounding or clamping', () => {
  for (const input of ['', ' ', '19', '196', '-31', '31.5', '3e1', '31 chips']) {
    assert.equal(parseWager(input, bounds), null, input);
  }
});

test('a short all-in can be the only legal wager', () => {
  const short = { min_to: 1, max_to: 1 };
  assert.equal(parseWager('0', short), null);
  assert.equal(parseWager('1', short), 1);
  assert.equal(parseWager('2', short), null);
});

test('requires the requested opponent total and the same hero action and size', () => {
  assert(matchesWager(call, bet, 31));
  assert(!matchesWager(call, bet, 32));
  assert(!matchesWager(call, { kind: 'bet_to', total: 11 }, 31));
  assert(!matchesWager(call, { kind: 'raise_to', total: 10 }, 31));
  const check = { kind: 'check' };
  assert(!matchesWager(call, check, 31));
  assert(matchesWager({ ...call, after: check }, check, 31));
});

test('shows the extra chips for a call and the street total for a raise', () => {
  assert.equal(describeWagerResponse(call, 2), 'Call 21 (10.5 BB)');
  const raise = { ...call, response: 're_raise', recommendation: { kind: 'raise_to', total: 90 } };
  assert.equal(describeWagerResponse(raise, 2), 'Raise to 90 (45.0 BB)');
});

test('distinguishes all-in calls from all-in raises', () => {
  const allIn = { ...call, recommendation: { kind: 'all_in', total: 30 } };
  assert.equal(describeWagerResponse(allIn, 2), 'Call all-in for a total of 30 (15.0 BB)');
  const raise = { ...call, response: 're_raise', recommendation: { kind: 'all_in', total: 200 } };
  assert.equal(describeWagerResponse(raise, 2), 'Raise all-in to 200 (100.0 BB)');
});

test('an exact raise replaces the general call rule until the result clears', () => {
  const plan = {
    summary: 'Follow the listed responses. Call any other raise.',
    responses: [{ total: 195, response: 'call' }],
  };
  const reply = {
    after: bet,
    opponent_total: 194,
    response: 're_raise',
    recommendation: { kind: 'all_in', total: 195 },
  };
  const exact = responsePlanGuidance(plan, reply);
  assert.deepEqual(exact, { kind: 'exact', reply, responses: plan.responses });
  assert.deepEqual(responsePlanGuidance(plan), {
    kind: 'summary',
    text: 'Follow the listed responses. Call any other raise.',
    responses: [{ total: 195, response: 'call' }],
  });
});

test('the exact response replaces only the row for the requested total', () => {
  const plan = {
    summary: 'Call any bet.',
    responses: [{ total: 31, response: 'call' }, { total: 45, response: 'call' }],
  };
  const exact = responsePlanGuidance(plan, call);
  assert.deepEqual(exact.responses, [{ total: 45, response: 'call' }]);
  assert.equal(responsePlanGuidance(plan).responses.length, 2);
});
