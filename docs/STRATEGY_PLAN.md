# Strategy engine plan

This plan turns the poker agent from an equity calculator into an advisor that tells the user exactly what to do on every decision: fold, check, call, or bet/raise to a specific amount, plus how much an opponent has to bet before the user should give up the hand.

Scope agreed for this branch (`feature/strategy-engine`):

- Use: study, play-money tables, home games and games against bots. Real-money sites ban real-time assistance tools, so the plan adds nothing for hiding the app from them.
- Format: No-Limit Hold'em cash game, 6-max, 100 big blind stacks as the reference depth. Fewer players at the table (5, 4, 3, heads-up) must work from day one because players leave and sit out. Tournaments and 9-max come later (phase 8).
- Strategy: a game-theory baseline (GTO) that cannot be exploited, plus exploitative adjustments once the app has seen enough hands from an opponent.

## 1. What "always win" can mean

No strategy wins every hand or every session. The cards are random, and an 80% favourite still loses one time in five. What the engine can do is take the action with the highest expected value (EV) every time. A player who does that wins money over many hands against anyone who does not. The engine is measured in big blinds won per 100 hands (bb/100) over simulated millions of hands, never by single results (see phase 7).

The user also needs to understand variance so they do not stop following the advice after a bad run. The UI will show the EV of each decision, not just the result of the hand.

## 2. Where the code stands today

| Area | Current state | Problem |
|---|---|---|
| `evaluator/decision.rs` | `equity > 50%` returns `Bet(200.0)`, otherwise `Fold` | Never checks or calls, fixed bet size, ignores price, position and stacks |
| `probability::calculate_equity` | Exact or Monte Carlo equity against N random hands | Opponents who raised do not hold random hands, so equity is overestimated in every contested pot |
| `probability::calculate_pot_odds` | Returns `equity * (pot + call)` | Name does not match what it computes, and it is not compared with anything |
| `evaluator/game_state.rs` `CvState` | `status: String`, `f64` money, opponent has only `opponent_bet` | No seats, button, stacks, folded players, blinds per seat, street, or action history |
| `cv_sidecar.py` | `count_active_opponents` returns `1` | The brain never sees the real number of players |
| Frontend | Manual entry of cards, opponents, pot, call | No position, no stacks, no advice beyond call or fold |

The fast hand evaluator and the exact/Monte Carlo equity code are good foundations. They stay, and range equity builds on them.

## 3. Inputs and how much each one weighs

These are the facts the engine needs, ordered by how much they change the correct decision in 6-max cash games.

| Input | Weight | Why it matters |
|---|---|---|
| Hole cards and board | Highest | Base hand strength and draws |
| Opponent range (what they can hold given their actions) | Highest | Equity against a raise is far lower than against random cards. This is the biggest error in the current code |
| Price: pot size and amount to call | Very high | Decides whether a call is profitable: required equity = call / (pot after call) |
| Position (who acts last after the flop) | High | The player in position wins more of their equity. Opening ranges go from about 15% of hands in the first seat to about 45% on the button |
| Number of players still in the hand | High | Every extra opponent cuts equity, cuts bluff success, and calls for stronger hands |
| Effective stack in big blinds and stack-to-pot ratio (SPR) | High | Decides how big the bets can be, whether implied odds exist, and when to go all-in |
| Action history this hand (who raised, how many times, sizes) | High | Narrows ranges. A 3-bet range is about 3 times narrower than an opening range |
| Board texture (dry, wet, paired, monotone) | Medium | Sets bet size and how often to bet |
| Opponent tendencies (VPIP, PFR, aggression, fold to c-bet) | Medium, grows with sample size | Exploit adjustments. Worth little until about 100 hands per player |
| Blind and ante sizes | Medium | Everything is normalised to big blinds. Antes and straddles make the pot bigger and widen ranges |
| Players who folded or sit out | Medium | Changes positions (the table "shrinks") and the number of opponents |
| Rake | Low for this scope | Play money and home games have none. Kept as a setting at 0 |

Everything is converted to big blinds before any decision so that the same logic works at any stake.

## 4. Core formulas

All money is kept as integer chips in a `Chips(u64)` newtype and converted to `BigBlinds(f64)` only for display and for table lookups.

### Price of a call

```
required_equity = call / (pot_before_call + call)
```

`pot_before_call` includes the opponent's bet. Calling 50 into a pot of 150 needs 50 / 200 = 25%.

### Maximum bet the user can call (the "fold above X" number)

The user asked how much an opponent has to bet before the user should fold. For a pot `P` before the opponent bets and a hero equity `e` (already reduced by equity realization, below):

```
call is profitable while  B / (P + 2B) <= e
max_callable_bet = e * P / (1 - 2e)      for e < 0.5
any bet can be called                     for e >= 0.5
```

With 30% equity in a pot of 100, the user can call bets up to 0.3 * 100 / 0.4 = 75. The advice screen shows this number every time the user checks or bets, so the user already knows the answer when the opponent acts.

### Equity realization

A hand does not win its full equity because it often gets folded before showdown. Realized equity = equity x R, with R as the starting values below (published solver studies give similar figures; to be tuned in phase 7):

| Situation | R |
|---|---|
| In position, suited or connected hands | 1.00 to 1.10 |
| In position, offsuit hands | 0.90 |
| Out of position, suited or connected | 0.85 |
| Out of position, offsuit or weak pairs | 0.70 to 0.80 |
| All-in (no more decisions) | 1.00 |

### Implied odds

When a draw is too weak for the current price, extra money won later can still make the call correct:

```
extra_needed_later = call / e_hit - (pot_before_call + call)
```

The call is allowed only if `extra_needed_later` is at most a realistic share of the remaining effective stack (starting value: 25% of it, higher against loose players).

### Bluffing and defending

| Formula | Meaning |
|---|---|
| `bluff_breakeven = B / (P + B)` | How often a bluff of size B into pot P must make the opponent fold to break even |
| `minimum_defence_frequency = P / (P + B)` | How much of our range we must continue with so the opponent cannot bluff profitably with any two cards |
| `river_bluff_share = B / (P + 2B)` | Share of bluffs in a balanced river betting range: 25% for half pot, 33% for pot, 40% for twice pot |

### EV of a bet or raise

```
EV(bet) = fold_probability * P
        + (1 - fold_probability) * (realized_equity * (P + B + call) - B)
```

The engine computes the EV of fold (0), check or call, and two to four bet sizes, and picks the highest. This is how it chooses both the action and the amount.

## 5. Phases

Each phase ends with passing tests and the checks in AGENTS.md (fmt, clippy, tests, `pnpm build`). Each phase is one pull request.

### Phase 0: Table model and data contract

Goal: the brain knows the full table, not just two cards and an opponent count.

New types in `poker_agent` (names are proposals):

- `Chips(u64)`, `BigBlinds(f64)`
- `SeatIndex(u8)`, `Seat { stack, committed_this_street, status }`
- `SeatStatus { Empty, SittingOut, Active, Folded, AllIn }`
- `Position { UnderTheGun, Hijack, Cutoff, Button, SmallBlind, BigBlind }`, assigned from the button and the active seats. With fewer than 6 players, positions are removed from the front: 5 players have no UTG, 4 players start at the cutoff, heads-up is button/small blind against big blind.
- `Street { Preflop, Flop, Turn, River }`
- `Blinds { small, big, ante, straddle }`
- `PlayerAction { Fold, Check, Call(Chips), Bet(Chips), Raise { to: Chips }, AllIn(Chips) }`
- `HandHistory`: ordered actions per street, used to build ranges
- `TableState`: everything above plus hero seat, hole cards, board, pot, amount to call, minimum raise

`CvState` is replaced by a versioned JSON contract (`"version": 2`) that the sidecar must fill: button seat, hero seat, each seat's stack, bet and status, blinds, board, hero cards. A `HandTracker` in Rust compares consecutive frames to rebuild the action history (a stack that drops by X on seat 3 means seat 3 put in X). It starts a new hand when the hole cards or the button change.

Manual entry stays as a first-class input path, because CV will not read every table correctly. The frontend gets a "table" form: seats, button, stacks, who folded.

Tests: position assignment for 2 to 6 players, effective stack, action reconstruction from frame diffs, rejection of impossible states (two buttons, negative stacks).

### Phase 1: Pot mathematics

Goal: correct price logic, independent of ranges.

- `required_equity`, `max_callable_bet`, `minimum_defence_frequency`, `bluff_breakeven`, `stack_to_pot_ratio`, `effective_stack`, implied odds.
- Remove the misnamed `calculate_pot_odds`.
- Legal action generation: minimum raise is the previous raise size, all-in rules, short all-in that does not reopen betting.

Tests: worked examples from section 4 with exact numbers, and edge cases (call larger than stack becomes all-in for less).

### Phase 2: Ranges and range equity

Goal: equity against what the opponent can actually hold.

- `Range`: weights for the 1326 two-card combos (`[f32; 1326]`, no heap), built from the 169 hand classes (AA, AKs, AKo...). Card removal: combos that use known cards get weight 0.
- Parser for the usual notation (`22+, A2s+, KTs+, AJo+`) so charts are readable data files.
- `equity_vs_ranges(hero, board, &[Range])`: exact on the river and turn when cheap, weighted Monte Carlo otherwise. Reuses `fast_eval`.
- Precomputed 169 x 169 preflop equity table, generated once and embedded with `include_bytes!`.
- Performance budget: under 150 ms for one opponent on the flop, under 400 ms for three opponents. Measured with `examples/equity_bench.rs`.

Tests: AA against a random range matches the current function; known matchups (AKs against QQ about 46%); range equity is the weighted average of combo equities.

### Phase 3: Preflop engine

Goal: a correct action for every preflop spot. Preflop is where a beginner loses most money, and it is solvable with lookup tables.

Spots, each a chart keyed by position and stack depth (100 bb first, then 40 bb and 20 bb):

1. Raise first in (everyone folded to us)
2. Facing an open: fold, call, or 3-bet
3. Facing a 3-bet: fold, call, or 4-bet
4. Facing a 4-bet: fold or all-in
5. Squeeze (open plus callers before us)
6. Facing limpers (frequent in home and play-money games): raise or fold, rarely limp behind
7. Big blind defence, small blind strategy
8. Short stack (effective stack 15 bb or less): push or fold from Nash tables

Starting opening ranges for 6-max at 100 bb, to be replaced by solver output:

| Position | Share of hands | Range |
|---|---|---|
| UTG | about 16% | 22+, A2s+, KTs+, QTs+, JTs, T9s, 98s, AJo+, KQo |
| Hijack | about 19% | UTG plus K9s, Q9s, J9s, 87s, ATo, KJo |
| Cutoff | about 27% | 22+, A2s+, K6s+, Q8s+, J8s+, T8s+, 97s+, 86s+, 76s, 65s, 54s, A8o+, KTo+, QTo+, JTo |
| Button | about 45% | 22+, A2s+, K2s+, Q4s+, J6s+, T6s+, 96s+, 85s+, 74s+, 64s+, 53s+, 43s, A2o+, K8o+, Q9o+, J9o+, T8o+, 98o |
| Small blind | about 40% | raise or fold, close to the cutoff range plus suited kings and queens |

Sizing rules:

| Spot | Size |
|---|---|
| Open | 2.5 bb by default. The small blind opens to 3 bb outside heads-up play. With six players dealt in, UTG through the button open to 2 bb at 18 to 20 bb or 23 to 25 bb effective. |
| Raise over limpers | 3 bb plus 1 bb per limper and another 1 bb out of position |
| 3-bet in position | 3 times the open by default. With six players dealt in, no limpers and no callers, [use 2.5 times the open](#in-position-three-bets-from-21-to-29-big-blinds) against a 2.5 BB open at 25 to 40 BB effective or an open above 2.5 through 3 BB at 29 to 40 BB effective. [At 41 to 100 BB](#in-position-three-bets-at-41-to-100-big-blinds), the shorter opener can also qualify. |
| 3-bet out of position | 3.75 times the open by default. [Use 3 times the open](#out-of-position-three-bets-from-25-to-40-big-blinds) at selected six-max depths if the default would leave chips behind. |
| Squeeze | 3-bet size plus 1 open per caller |
| 4-bet | 2.3 times the 3-bet by default. After a 2.5 BB open, [use the legal minimum in selected six-max spots](#four-bets-from-16-to-40-big-blinds). Go all-in when the raise commits more than a third of the starting stack. |

Chart source: charts are data files (`data/preflop/*.ranges`) loaded at build time. The first version uses the hand-written starting ranges above. A later task generates them with an open-source solver run offline. Candidates are TexasSolver and the `postflop-solver` crate; both are AGPL licensed as far as I know, so they run as separate tools that produce data files and are never linked into the app. The license must be checked before use.

Tests: every hand in every position gets exactly one action; AA never folds preflop; 72o never opens from UTG; the advice matches the chart for a table of known spots.

### Phase 4: Postflop engine

Goal: for each flop, turn and river decision, pick the action and size with the highest EV against the opponent's range.

Steps for each decision:

1. Build each opponent's range: preflop range from phase 3 given their actions, then narrowed street by street (a player who calls a big turn bet keeps made hands and strong draws, and drops air).
2. Classify the board: high or low, dry or wet, paired, monotone, and who has the range advantage (more strong hands) and nut advantage (more of the very best hands).
3. Classify the hero hand against the board: nuts, strong value, medium showdown value, draw (with outs and whether they are clean), air.
4. Compute EV of each candidate action with section 4 formulas, using range equity, realization factor and the opponent's fold probability.
5. Choose the action. Tie-break toward the simpler line (check over a marginal bet) so the advice is easier to follow.

Starting heuristics that steer candidate sizes (EV still decides):

| Situation | Typical action |
|---|---|
| Preflop raiser, dry high board (A72 rainbow), heads-up | Small c-bet, 25 to 33% pot, with most of the range |
| Preflop raiser, wet middle board (987 two-tone) | Check more often; when betting, 66 to 75% pot |
| Multiway pot (3+ players) | Bet much less often, mostly strong hands and strong draws |
| Low SPR (under 3) with top pair or better | Plan to get all-in |
| River, polarised range | Large bets (75% pot to all-in); bluff share from section 4 |
| River, medium hand | Check, then call or fold against the `max_callable_bet` |

Facing a bet: compare realized equity with required equity, add implied odds for draws, and check the defence frequency so the hero does not over-fold. Raise when EV(raise) beats EV(call).

Tests: invariants (never fold when checking is free; never bet below the minimum; never call when all-in EV is clearly negative), plus a set of hand-picked spots with the expected answer.

### Phase 5: Opponent model and exploits

Goal: earn more than the GTO baseline against the weak players common in play-money and home games.

Statistics tracked per player name or seat:

| Stat | Meaning | Hands needed before trusting it |
|---|---|---|
| VPIP | Share of hands where the player puts money in voluntarily | about 50 to 100 |
| PFR | Share of hands raised preflop | about 50 to 100 |
| 3-bet % | Re-raise frequency preflop | about 300 |
| Aggression factor | (bets + raises) / calls | about 200 |
| Fold to c-bet | Folds when facing a continuation bet | about 50 occurrences |
| Went to showdown | Reaches showdown after seeing the flop | about 200 |

Small samples are handled with Bayesian shrinkage instead of hard cut-offs: each stat starts from a population prior worth about 30 hands and moves toward the observed value as hands come in. There are two population priors: "regular" and "play money / home game" (much looser and more passive: VPIP around 40%, fold to c-bet low).

Player types and starting thresholds:

| Type | VPIP | PFR | Main adjustment |
|---|---|---|---|
| Nit | under 16 | under 13 | Steal their blinds more; fold to their raises unless strong; bluff more |
| Regular (TAG) | 18 to 25 | 15 to 22 | Stay close to the baseline |
| Loose aggressive | 26 to 35 | 21 to 30 | 3-bet and call down a bit wider |
| Calling station | over 35 | under 15 | Never bluff; value bet thinner and bigger |
| Maniac | over 45 | over 35 | Let them bet; call down lighter; trap with strong hands |

The exploit layer changes two things only: the opponent ranges used in range equity, and the fold probability used in the EV formula. The decision logic stays the same, so exploits never bypass the math.

Tests: stats from a synthetic hand log; shrinkage converges to the observed rate; a calling station profile removes bluffs from the advice.

### Phase 6: Advice output and UI

Goal: a person with no poker knowledge can follow the instructions without thinking.

`Advice` returned by the brain:

- `action`: Fold, Check, Call, Bet or Raise, All-in
- `amount`: exact chips and big blinds ("Raise to 750 (7.5 BB)"), with raises always expressed as "raise to"
- `response_plan`: what to do after the opponent acts, prepared before they act. For each typical bet size (33%, 50%, 75%, pot, all-in): call, fold or raise. Includes the single "fold if they bet more than X" number.
- `reason`: one plain sentence ("You need 25% to call and have about 38%")
- `ev_by_action`: shown in a collapsible detail view for study
- `confidence`: low when the CV reading is uncertain or the opponent range is wide guesswork

UI changes: a large single instruction with a colour per action, the response plan under it, a warning banner when the table reading looks wrong, and a study view that replays the last hands with the EV of each choice. Text in the UI follows the Humanizer rules in AGENTS.md.

### Phase 7: Validation by simulation

Goal: prove the engine wins, with numbers.

- A small No-Limit Hold'em game engine in Rust (new crate `poker_sim`) that deals hands and enforces the rules from phase 1.
- Bot pool: random, calling station, nit, maniac, the old `make_decision`, and the new engine itself.
- Run millions of hands per matchup with fixed seeds and duplicate dealing (both sides play the same cards) to cut variance.
- Report bb/100 with a 95% confidence interval.

Acceptance targets: clearly positive against every exploitable bot, positive against the old engine, close to 0 against itself. Tuning of R, bet sizes and thresholds in phases 4 and 5 happens here, against these numbers.

### Phase 8: Later extensions

- Tournaments: blind levels, ICM (chip value is not linear near the money), push/fold charts by stack depth.
- 9-max: wider position set (UTG+1, UTG+2, lojack) and tighter early ranges.
- Hand history import (PokerStars and GGPoker text format) for study and to build opponent stats offline.

## 6. Proposed module layout

```
src-tauri/crates/poker_agent/src/
├── core/            existing cards, deck, hand
├── table/           Chips, Position, Seat, TableState, HandTracker      (phase 0)
├── math/            pot odds, MDF, SPR, implied odds, legal actions     (phase 1)
├── range/           Range, notation parser, range equity                (phase 2)
├── preflop/         chart loading and preflop decisions                 (phase 3)
├── postflop/        board texture, hand class, EV of actions            (phase 4)
├── opponent/        stats, priors, player types                         (phase 5)
├── advisor/         Advice, response plan, top-level decide()           (phase 6)
└── evaluator/       existing fast_eval; decision.rs replaced by advisor
data/preflop/        range files per position and spot
src-tauri/crates/poker_sim/                                              (phase 7)
```

## 7. Risks and open points

- CV accuracy limits everything. Wrong stacks or missed folds produce wrong ranges. Mitigation: the `confidence` field, a consistency check (chips must add up between frames), and manual correction in the UI.
- Reconstructing actions from screenshots misses fast actions between frames. The sidecar may need to read the action labels that poker clients show next to each seat.
- Starting ranges and realization factors are approximations. Phase 7 is where they get tuned; until then the advice is sound but not optimal.
- Range equity on the flop with several opponents is the most expensive computation. If it exceeds the time budget, fall back to precomputed equity buckets.
- Solver licenses (AGPL) must be checked before any solver output is committed.

## 8. Order of work

Phases 0, 1 and 2 come first and can be built and tested without any UI change. Phase 3 alone already fixes most beginner losses. Phase 7 can start in parallel with phase 4, since the simulator only needs phases 0 and 1.

## 9. Status

Phases 0 to 5 are implemented in the `poker_agent` crate. The entry point is `advisor::advise(&TableState)`, which returns a `Recommendation` with exact chip amounts, a one-line reason and, after a bet or raise, what to do if someone raises. `advisor::advise_with_reads(&TableState, &TableReads)` does the same with opponent reads from phase 5.

Differences from the plan in phases 0 to 3:

- Preflop charts cover 100 big blind play and stacks of 15 big blinds or less (push/fold). Stacks from 16 to 40 big blinds use the 100 big blind ranges, with [smaller six-handed opens at 18 to 20 and 23 to 25 big blinds](#checking-the-opening-size-at-17-and-21-through-25-big-blinds). Any raise that would commit more than a third of the stack becomes all-in. Dedicated 40 and 20 big blind charts are still to do.
- Calling a short-stack all-in is decided by equity against the pusher's estimated range, not by a chart.
- The precomputed 169 x 169 preflop equity table was not built: Monte Carlo against ranges takes under 1 ms preflop, well inside the budget.
- Straddles are not modelled.
- The tracker records only the last action of a player who acts twice between two frames, and records checks only when the street ends.

Phase 4 (module `postflop`) works as planned, with these choices and gaps:

- Opponent ranges start from the preflop chart that matches each player's last preflop action (opening, calling, 3-betting, limping and so on). After the flop, a call keeps the strongest 75% of the range by made hand, a bet 45% and a raise 25%, plus every combo with 8 or more outs. Checks do not narrow the range. The second tuning pass in phase 7 raised the call share from 55% to 75%.
- When the hero bets or raises, each opponent continues with `1 - r` of its range, where `r` is the equity it needs to call. That is always more than the minimum defence frequency, so pure bluffs never show a profit and only hands with equity or draws bet. This suits the loose players of home and play-money games; balanced bluffing waits for phase 7 tuning.
- In a multiway pot the hero's equity when called is measured against everyone who could continue, which makes betting less attractive with several players, as the plan intends.
- Equity realization is 1.0 on the river and when the hero acts last, and 0.85 out of position. The suited and offsuit distinction from section 4 is not applied after the flop.
- Bet sizes depend on the street and texture. The engine considers 33%, 50% and 75% of the pot on a dry flop, 50%, 75% and 100% on a wet one, 33%, 50%, 75% and 100% on the turn, and 50%, 75% and 125% on the river. The engine adds an explicit all-in candidate up to 1.5 times the pot (2 times on the river). A bet or raise that commits more than 40% of the stack at the start of the street also becomes an all-in. Facing a bet, the only raise size besides all-in is 3 times the bet.
- Range advantage and nut advantage are not computed: the hero's own range is not modelled, so board texture only selects bet sizes.
- The "fold if they bet more than X" number and the full response plan are left for phase 6. After a bet or raise, `if_reraised` says whether to fold, call or re-raise against a raise to 3 times the size.
- A postflop decision takes about 2 to 11 ms on a 12-thread desktop.
- Nothing is wired into the Tauri commands, the frontend or the vision sidecar yet. The sidecar still has to produce the version 2 snapshot described in `table::snapshot`.

Phase 5 (module `opponent`) works as planned, with these choices and gaps:

- Players are identified by the optional `name` of each seat in the snapshot, still version 2. Without a name the seat stands in for the player, and those stats are dropped when the seat is seen empty.
- `OpponentBook` keeps the stats in memory and serializes to JSON; saving it to disk is left for phase 6. `HandTracker::take_finished_hand` gives the last frame of each finished hand, which `OpponentBook::record_hand` takes together with the player of each seat.
- Each stat starts from the population rate with a weight of 30 chances. The default population is play money (VPIP 40%, PFR 12%, 3-bet 4%, postflop aggression 45%, fold to c-bet 30%, went to showdown 35%); the regular population (23%, 18%, 7%, 65%, 45%, 27%) can be chosen instead. Aggression is tracked as bets and raises over bets, raises and calls rather than the aggression factor.
- Went to showdown is inferred: a player still in the hand when the last frame shows the river counts as a showdown.
- Exploits are continuous, not per player type; the type is a label for the UI. Preflop ranges from the charts are resized by the player's PFR (first raises and shoves), 3-bet rate (re-raises) or VPIP (calls and limps) over the regular rate, between 0.5 and 3 times, adding or removing hands by their equity against a random hand. After the flop, the share of the range kept on a call and when the hero bets is scaled by the player's rate of not folding to a c-bet, and the share kept on a bet or raise by the player's aggression, both over the play-money rate and between 0.5 and 2 times. A player who matches the play-money population after the flop is played exactly as in phase 4.
- Preflop, reads change only the call of a short-stack all-in. The charts for opening, 3-betting and defending ignore reads.
- With reads, the engine bluffs players who fold often, which phase 4 never did, and value bets thinner and bigger against calling stations.
- Nothing is wired into the Tauri commands or the UI yet; phase 6 does that.

Phase 6 is split in two pull requests. The first, for the backend, is done:

- `Advice` now carries `response_plan`, `ev_by_action` and `confidence`. The response plan exists after the flop when the hero checks with an opponent still to act (bets of 33%, 50%, 75% and 100% of the pot and all-in) or bets or raises with chips behind (raises to 2.5, 3 and 4 times and all-in). It gives `fold_above`, the usual call limit in chips committed by the opponent this street, and a short summary. With one opponent left, [listed responses take priority](#tenth-pass-on-two-player-summaries). After a check, opponents who act later are assumed to bet with their betting range.
- `ev_by_action` lists fold, check or call and every bet or raise size the engine compared, best first, in chips. Preflop it is empty because the charts decide.
- `confidence` is high, medium or low. It drops to medium with three or more players in the pot, and to low when an opponent reached the flop with no recorded preflop action or when the chips on the table stopped adding up between two frames of the same hand.
- `session::AdvisorSession` holds the hand tracker, the opponent book and who sits in each seat. Each frame returns the advice, the history and each opponent's profile, and records the previous hand when a new one starts.
- The Tauri commands are `observe_table`, [`replay_history`](#saved-hand-replay), [`response_to_wager`](#exact-wager-query), `opponent_population`, `set_opponent_population` and `reset_opponents`. The app saves opponent stats to `opponents.json` in its data directory after each hand. It renames an unreadable file to `opponents.json.unreadable`.

The second pull request, for the UI, is done:

- The app opens on Advisor. Switching between Advisor, Equity calculator and Replay preserves the live table and calculator inputs.
- The manual table editor has six seats, each with a name, a status (playing, folded, all-in, sitting out, empty), a stack and the bet in front of the player, plus toggles for the dealer and the hero. Blinds, ante, the pot from earlier streets, the hero's cards and the board are entered above the seats.
- Each press of Get advice sends one frame to `observe_table`, so half-typed values never reach the hand tracker. When the table changes after a frame, the advice is marked as out of date.
- New hand clears the cards, bets and pot, moves the button to the next player, posts antes and blinds (the button posts the small blind heads-up) and sits out players with no chips. Next street moves the bets into the pot.
- The advice screen shows the instruction in a colour per action, the reason, a notice when confidence is medium or low with each issue in words, the response plan (or the answer to a raise preflop), a collapsible list of the EV of each compared action, and the actions recorded this hand.
- Each opponent seat shows the player type, hands seen, VPIP and PFR. A small panel picks the population for unknown players and resets the opponent stats after a confirmation.
- [Saved hand replay](#saved-hand-replay) keeps the last 20 hands across restarts, including the current hand.

Phase 7 (crate `poker_sim`) has the simulator and the bot pool. Tuning is left for later pull requests, each with numbers from before and after.

- `game::play_hand` plays one hand of No-Limit Hold'em: antes, blinds (the button posts the small blind heads-up), betting rounds checked against `math::legal_actions`, and showdown with side pots. The odd chips of a split go to the first winners clockwise from the button. A bot that picks an illegal action, or a payout that does not add up, ends the match with an error.
- Bots: `random`, `calling-station`, `nit` (about one hand in eight, bets only two pair or better), `maniac` (raises 70% of hands preflop, bets the pot 70% of the time after the flop), `old-engine` (`make_decision`: all-in above 50% equity against random hands, otherwise check or fold), `engine` (no reads), `engine-reads` (learns an `OpponentBook` during the match) and `regular` (uses the engine’s preflop charts and fixed postflop rules).
- A match puts the hero in one seat and copies of one bot in the others, at six-max or heads-up, with 100 big blind stacks reset every hand and no rake. Duplicate dealing plays every deck once per seat with the players rotated, so each player gets every seat's cards. The result is the hero's bb/100 with a 95% confidence interval, using each deck's total over the rotations as one sample.
- Decks are split into shards, each with its own bots, played in parallel. The same seed and shard count reproduce the deals and the random and maniac bots’ choices on any number of threads. The simulator seeds the Monte Carlo estimates for `engine` and `engine-reads` with a hash of the table. The legacy `old-engine` uses fresh randomness for its equity estimates. The app keeps a seed from the system.
- `cargo run --release -p poker_sim -- --bot all --deals 10000` runs the full pool with the current settings; `--help` lists the options. `--threads` defaults to half the CPU cores and also limits the engine's own simulations. `cargo test -p poker_sim` runs short seeded matches and checks the rules and chip conservation, and CI runs it.

The simulator found two bugs in `poker_agent`, both fixed in the same pull request:

- In multiway pots the estimated ranges can be impossible to deal together, for example two callers of a 3-bet that both hold only queens while the hero holds a queen. The advice then failed with "the opponent ranges cannot be dealt together". `range::equity_vs_ranges_or_wider` now retries with a weight of 0.001 on every combo, and the preflop and postflop engines use it.
- `preflop_strength_order` computed its ranking with rayon inside a `LazyLock`. When the first call came from outside the rayon pool while every worker waited for the ranking, the program deadlocked. The ranking is now computed on the calling thread, with the same seeds and result.

Baseline before the second tuning pass, engine as hero at six-max with seed 1 and 10,000 deals per bot (60,000 hands each):

| Opponent | Hands | bb/100 (95% CI) |
|---|---|---|
| random | 60,000 | +209.2 ± 23.5 |
| calling station | 60,000 | +1807.5 ± 69.5 |
| nit | 60,000 | +29.9 ± 5.6 |
| maniac | 60,000 | +237.6 ± 38.1 |
| regular | 60,000 | +27.7 ± 5.0 |
| old engine | 60,000 | +47.1 ± 20.2 |
| engine | 60,000 | 0.0 ± 0.0 |
| engine with reads | 60,000 | -13.5 ± 3.4 |

The engine beats every exploitable bot and the old engine, with intervals clear of zero, which meets the phase 7 targets. The mirror match is exactly even, as duplicate dealing should make it. The engine with reads beats the engine without them by 13.5 bb/100, so the opponent model from phase 5 earns its keep.

The first tuning pass swept the phase 4 starting values one at a time against the random bot, the nit, the maniac and the old engine, at 10,000 deals with seed 1. The goal was to keep every matchup clearly positive and then raise the average. The values tried:

| Value | First baseline | Tried |
|---|---|---|
| Share of the range kept on a call | 0.55 | 0.35, 0.45, 0.65, 0.75 |
| Share kept on a bet | 0.45 | 0.25, 0.35, 0.55, 0.65 |
| Share kept on a raise | 0.25 | 0.10, 0.18, 0.35, 0.45 |
| Realization out of position | 0.85 | 0.70, 0.78, 0.92, 1.00 |
| Blend from calling by price (1) to minimum defence frequency (0) when the hero bets | 1.0 | 0.0, 0.25, 0.5, 0.75 |

The first pass kept all five original settings.

- Against the nit every value landed between +26.7 and +32.0 bb/100, inside the ±5.6 interval of the baseline. Against the old engine all stayed between +46.5 and +53.2, and against the maniac between +236.2 and +239.3, because those hands are settled preflop or all-in where these values do not apply.
- Against the random bot results moved between +180 and +237 with no trend across the values of a knob, which is the noise of one changed decision changing every later hand.
- Moving away from calling by price towards minimum defence frequency only lowered results, down to +122.9 average at 0.0 against +131.7.
- Keeping 45% of the range on a raise instead of 25% gained about 20 bb/100 against the random bot on seed 1 and again on seed 2, and nothing elsewhere. The random bot raises with any hand, so this only rewards treating raises as weak, which is wrong against people.

The four opponents in the sweep either ignore the board or settle most hands preflop. The second pass used the regular to test these settings after the flop. The third pass tested flop and turn bet sizes.

### Regular opponent

The regular uses the same position charts and preflop decisions as the engine without reads. After the flop it compares its current hand with every possible opposing hand that uses only unseen cards. A win scores one point and a tie scores half. The average gives a percentile on the current board. With several opponents the bot raises that fraction to the number of opponents, an approximation that treats their hands as independent.

The bot uses these minimum scores for each action. They are hand-picked for the simulator.

| Street | Call a half-pot bet | Bet two thirds of the pot | Raise to three times the bet |
|---|---|---|---|
| Flop | 40% | 65% | 90% |
| Turn | 52% | 75% | 95% |
| River | 62% | 83% | 98% |

A half-pot bet costs 25% of the final pot to call. The call threshold moves by the difference between the actual price and 25%, up to the raise threshold. Facing a raise after committing chips, the bot starts from the bet column and can only call or fold. It always continues when no hand can beat it on the river.

With one opponent, the regular also bets a draw with at least eight outs to a straight or better. It can call with a draw if the chance of hitting on the next card covers the price. These rules ignore future bets and assume all completing cards are good.

Before the second tuning pass, the engine won **27.7 bb/100** against five regulars (95% confidence interval from 22.7 to 32.7 bb/100). This baseline covers 10,000 decks and six rotations per deck. The regular did not take part in the earlier sweep.

Run this matchup from the repository root. The command uses the current settings.

```bash
cd poker-helper/src-tauri
cargo run --release -p poker_sim -- --hero engine --bot regular --format six-max --deals 10000 --seed 1 --shards 12
```

### Second tuning pass against the regular

After an opponent calls postflop, the engine ranks the hands in that opponent’s range by current strength and keeps the top 75%, up from 55%. It still keeps strong draws and adjusts the range for opponent reads. This setting estimates what the caller holds. It does not set how often the engine calls.

The sweep varied one setting at a time against five regulars. Each run used seed 1, 12 shards and the same 10,000 decks (60,000 hands). The baseline was +27.70 ± 4.98 bb/100. For each deck we summed the hero’s winnings over all six rotations, then subtracted the baseline payout for that deck. The change column shows the mean of those differences in bb/100. Each margin is 1.96 times the standard error across decks.

The first three settings give the share of hands kept by current strength after an action. Out of position measures how much equity the hero expects to realize. For bets and raises, the last setting weights calling by price. The remaining weight goes to minimum defence frequency, calculated from the pot before the hero acts and the chips the hero adds.

| Setting | bb/100 | Change in bb/100 | Decks with different payouts |
|---|---:|---:|---:|
| After a call (0.35) | +21.84 ± 4.83 | -5.86 ± 2.09 | 214 |
| After a call (0.45) | +24.59 ± 4.95 | -3.11 ± 1.38 | 149 |
| After a call (0.65) | +29.03 ± 5.10 | +1.33 ± 1.45 | 142 |
| After a call (0.75) | +30.39 ± 5.10 | +2.69 ± 1.78 | 209 |
| After a bet (0.25) | +23.58 ± 4.80 | -4.12 ± 2.41 | 408 |
| After a bet (0.35) | +24.72 ± 4.84 | -2.98 ± 1.95 | 249 |
| After a bet (0.55) | +29.04 ± 5.03 | +1.34 ± 2.06 | 338 |
| After a bet (0.65) | +28.44 ± 5.03 | +0.74 ± 2.76 | 675 |
| After a raise (0.10) | +27.22 ± 4.92 | -0.48 ± 1.95 | 84 |
| After a raise (0.18) | +27.78 ± 4.97 | +0.08 ± 1.40 | 45 |
| After a raise (0.35) | +28.06 ± 4.94 | +0.36 ± 1.28 | 56 |
| After a raise (0.45) | +26.86 ± 4.98 | -0.84 ± 1.91 | 103 |
| Out of position (0.70) | +24.88 ± 4.95 | -2.82 ± 1.74 | 574 |
| Out of position (0.78) | +27.20 ± 4.96 | -0.50 ± 1.07 | 314 |
| Out of position (0.92) | +28.16 ± 4.96 | +0.47 ± 1.07 | 274 |
| Out of position (1.00) | +27.69 ± 4.93 | 0.00 ± 1.38 | 514 |
| Weight on calling by price (0.00) | +4.04 ± 6.05 | -23.66 ± 5.65 | 1,543 |
| Weight on calling by price (0.25) | +20.18 ± 5.33 | -7.52 ± 3.41 | 884 |
| Weight on calling by price (0.50) | +24.76 ± 5.00 | -2.94 ± 2.17 | 498 |
| Weight on calling by price (0.75) | +26.47 ± 4.92 | -1.23 ± 1.63 | 236 |

The 20 intervals above are individual comparisons. We used seed 1 to select the best result and two fresh seeds to estimate its gain. Each seed used 10,000 decks per setting.

| Seed | Original 55% | Selected 75% | Change in bb/100 |
|---|---:|---:|---:|
| 2 | +22.90 ± 4.57 | +26.50 ± 4.72 | +3.60 ± 1.74 |
| 3 | +26.80 ± 4.86 | +30.36 ± 5.01 | +3.55 ± 1.72 |
| Both | +24.85 ± 3.34 | +28.43 ± 3.44 | +3.58 ± 1.22 |

#### Regression checks

The comparison build changed only the hero’s call setting and recorded each deck’s net payout. All opponents kept their original settings, including the 55% share for both engine bots. A mirror match in the standard simulator uses the same setting on both sides. The standard simulator reproduced the selected result against the regular at +30.4 ± 5.1 bb/100.

The first check used seed 1 and 2,000 decks against each of the seven other bots. We extended five matchups to 10,000 decks. The table uses the longer runs where available. Each win rate is in bb/100.

| Opponent | Hands per setting | Original 55% | Selected 75% | Change (95% interval) |
|---|---:|---:|---:|---:|
| regular | 60,000 | +27.70 | +30.39 | +2.69 ± 1.78 |
| nit | 60,000 | +29.90 | +32.02 | +2.12 ± 1.64 |
| maniac | 60,000 | +237.57 | +237.49 | -0.08 ± 2.95 |
| random | 60,000 | +209.21 | +200.74 | -8.47 ± 26.12 |
| old-engine | 60,000 | +48.97 | +43.00 | -5.97 ± 6.30 |
| engine | 60,000 | +0.00 | -0.35 | -0.35 ± 0.75 |
| calling-station | 12,000 | +2010.84 | +2115.49 | +104.65 ± 47.05 |
| engine-reads | 12,000 | -1.37 | -2.54 | -1.18 ± 3.51 |

The random bot and maniac carry their random sequences across hands, and the engine with reads updates its profiles. For these three opponents the margins use the variation across the 12 independent shard means (Student’s t with 11 degrees of freedom). The other margins use per-deck differences.

Against the old engine, the difference reversed on seed 2 (+9.05 ± 5.75 bb/100 over another 60,000 hands per setting). Across both seeds it was +1.54 ± 4.27 bb/100. The legacy bot draws fresh Monte Carlo samples even when the decks match.

We kept the 75% call share because it improved both fresh runs against the regular and showed no consistent loss in the other matchups. The shorter runs against the calling station and the engine with reads cover only 2,000 decks each. These results describe the simulator’s bot pool. They do not establish an optimal setting against human players.

### Tuning decisions and next steps

The second pass changed one of the five settings. The third pass kept all five fixed.

| Setting | Decision | Evidence against the regular |
|---|---|---|
| Range kept after a call | Raise from 55% to 75% | The gain on seeds 2 and 3 was +3.58 ± 1.22 bb/100 across 120,000 hands per setting. We tested no value above 75%. |
| Range kept after a bet | Keep 45% | Tighter ranges lost ground. Both wider ranges had intervals that included zero change. |
| Range kept after a raise | Keep 25% | Every estimate moved by less than 1 bb/100, with margins larger than the changes. |
| Equity realized out of position | Keep 85% | Dropping to 70% cost 2.82 ± 1.74 bb/100. Neither higher value showed a clear gain. |
| Opponent defence | Keep calling by price | Every blend with minimum defence frequency lowered the estimate. Using minimum defence frequency alone cost 23.66 ± 5.65 bb/100. |

### Third tuning pass on flop and turn sizes

The baseline kept 75% of an opponent’s range after a postflop call. It offered 33%, 50% and 75% of the pot on dry flops, 50% and 75% on wet flops, and 50%, 75% and 100% on the turn. A flop counts as wet if two or more cards share a suit or all three ranks fit in one straight.

A temporary build varied only the hero’s opening bet sizes. Raises, all-in rules, river sizes and opponent settings stayed fixed. All 10,000 baseline deck payouts matched the second pass with the 75% call setting. The hero earned +30.39 ± 5.10 bb/100 against five regulars on seed 1.

Each row changes one set of sizes. We used the same six rotations per deck and 12 shards as in the second pass. Changes are in bb/100 with paired 95% margins computed across decks. The last column counts decks where the hero’s net payout over all six rotations changed.

| Board | Sizes (% of pot) | bb/100 | Change from baseline | Decks changed |
|---|---|---:|---:|---:|
| Dry flop | 25, 33, 50, 75 | +30.38 | -0.009 ± 0.088 | 92 |
| Dry flop | 33, 50, 75, 100 | +30.82 | +0.427 ± 0.599 | 225 |
| Dry flop | 33, 75 | +30.39 | -0.001 ± 0.070 | 35 |
| Dry flop | 25, 50, 100 | +30.87 | +0.482 ± 0.610 | 394 |
| Wet flop | 33, 50, 75 | +30.24 | -0.151 ± 0.518 | 189 |
| Wet flop | 50, 75, 100 | +32.72 | +2.333 ± 1.580 | 539 |
| Wet flop | 66 | +29.96 | -0.426 ± 1.306 | 846 |
| Wet flop | 33, 66, 100 | +32.59 | +2.199 ± 1.685 | 886 |
| Turn | 33, 50, 75, 100 | +30.45 | +0.057 ± 0.158 | 73 |
| Turn | 50, 75, 100, 125 | +29.57 | -0.819 ± 1.210 | 168 |
| Turn | 50, 100 | +30.39 | +0.004 ± 0.121 | 18 |
| Turn | 66, 100, 125 | +29.63 | -0.755 ± 1.248 | 249 |

#### Validation on fresh decks

We checked the best result for each board type and the second wet-flop set that gained more than its margin. Seeds 4 and 5 each used 10,000 decks per setting. The two seed columns show the change from the original sizing in bb/100. The pooled margin covers both validation seeds, excluding seed 1.

| Board | Sizes (% of pot) | Seed 4 | Seed 5 | Pooled change |
|---|---|---:|---:|---:|
| Dry flop | 25, 50, 100 | +0.669 | +0.251 | +0.460 ± 0.644 |
| Wet flop | 50, 75, 100 | +1.428 | +1.236 | +1.332 ± 0.888 |
| Wet flop | 33, 66, 100 | +1.822 | +1.679 | +1.751 ± 1.057 |
| Turn | 33, 50, 75, 100 | +0.183 | +0.144 | +0.164 ± 0.117 |

The dry-flop gain remained uncertain, so we kept the original sizes. Both wet-flop sets improved on the baseline. In a direct comparison, 33%, 66% and 100% gained 0.42 ± 0.58 bb/100 over 50%, 75% and 100%. With no clear advantage between them, we chose the seed 1 winner, which adds a pot-sized bet and keeps the existing smaller sizes.

#### Combined sizing and regression checks

The turn option changed only 149 of 20,000 validation deck payouts on its own. We tested it again with the pot-sized wet-flop option enabled. On those same validation decks, the turn option added +0.20 ± 0.13 bb/100 over the wet-flop change alone. The following comparisons use the same decks we used to validate the individual sizes.

| Seed | Original sizes | Both additions | Change in bb/100 |
|---|---:|---:|---:|
| 1 (selection) | +30.39 | +32.98 | +2.59 ± 1.55 |
| 4 | +30.24 | +31.90 | +1.65 ± 1.47 |
| 5 | +30.61 | +32.02 | +1.41 ± 1.02 |
| 4 and 5 pooled | +30.43 | +31.96 | +1.53 ± 0.90 |

The pool check used seed 1 and 2,000 decks (12,000 hands per setting) for each opponent. We tested the wet-flop change alone, then both additions. The table compares both additions with the original sizes. Opponents kept the original sizes. The engine mirror baseline is zero by duplicate dealing. For the calling station, we reused the previous pass’s payouts with the 75% call setting on these same decks. Margins use the same method as the [second pass](#regression-checks).

| Opponent | Original bb/100 | Both additions | Change in bb/100 | Decks changed |
|---|---:|---:|---:|---:|
| nit | +31.83 | +31.44 | -0.39 ± 3.04 | 59 |
| maniac | +295.24 | +295.24 | +0.00 ± 0.00 | 0 |
| random | +201.97 | +216.96 | +14.99 ± 52.99 | 972 |
| old-engine | +59.28 | +46.59 | -12.69 ± 13.53 | 145 |
| calling-station | +2115.49 | +2121.91 | +6.42 ± 16.81 | 162 |
| engine | +0.00 | +1.70 | +1.70 ± 2.29 | 44 |
| engine-reads | -2.88 | -2.15 | +0.73 ± 2.47 | 62 |

The old-engine result was the largest potential loss. On seed 4 with 10,000 decks per setting, the change was +0.45 ± 6.04 bb/100. That bot uses fresh randomness for equity estimates. No matchup showed a consistent loss, though the short pool runs leave substantial uncertainty, especially against the random bot.

#### Flop and turn decisions

Keep the pot-sized option on wet flops and the 33% option on turns. Together they gained **1.53 ± 0.90 bb/100** against five regulars on seeds 4 and 5 (120,000 hands per setting). These are additional sizes for the engine to compare when nobody has bet. The [postflop decision code](../poker-helper/src-tauri/crates/poker_agent/src/postflop/decision.rs) still uses the original dry-flop sizes, river sizes, raise multiplier and all-in thresholds.

### Simulator performance

The regular matchup took **7.6 seconds** after optimization, down from 33.0 seconds (4.3 times as fast). These are median wall times for three runs per version on a Ryzen 5 5500U. The original runs took 32.4 to 34.7 seconds and the optimized runs took 7.3 to 8.9 seconds. Each run used 10,000 decks, six rotations per deck and six threads. Both versions reported +33.0 ± 5.2 bb/100. These timings apply to the regular matchup only.

Run from `poker-helper/src-tauri`. Build once before timing the executable.

```bash
cargo build --release -p poker_sim
target/release/poker_sim --hero engine --bot regular --format six-max --deals 10000 --seed 1 --shards 12 --threads 6
```

In a single-thread profile of 600 decks, exact heads-up flop equity took 9.74 of the 10.77 seconds spent on postflop advice. The engine now evaluates the hero once per possible final board and computes the hero’s exact pot share against each opposing hand once per decision. Comparing different bets just changes the weights of those hands. The cache expires at the end of the decision. Multiway equity still uses the same Monte Carlo budget and seeds.

Both simulator engine bots use `recommend_with_seed` to skip postflop response plans and the display breakdown. The Advisor still builds those reports. To check for changes in play we compared traces from temporary builds before and after the optimization. Each trace included the cards, seat rotation, every action and the final chip changes for all seats. All 498,890 actions and all payouts matched over 65,200 hands.

| Hero | Opponent | Format | Hands |
|---|---|---|---:|
| engine | regular | Six-max | 60,000 |
| engine-reads | regular | Six-max | 2,400 |
| engine | engine-reads | Six-max | 1,200 |
| engine | random | Heads-up | 1,000 |
| engine | calling-station | Six-max | 600 |

For quick checks, `--deals 2000` plays 12,000 six-max hands. The optimized build took 8.1 seconds on one thread, 1.7 on six and 1.4 on twelve in single runs. Keep 10,000 decks for comparisons with the recorded baseline. Use fresh seeds for validation.

### Fourth tuning pass on river bet sizes

Keep **50%, 75% and 125% of the pot**. On seed 1, the best result came from 33%, 75% and 150%. It gained 0.378 bb/100 on those decks, then averaged −0.006 ± 0.236 bb/100 relative to the baseline on two fresh seeds. None of the six sets checked on fresh decks showed a clear improvement against regulars.

We changed only the hero’s available opening bets on the river in a temporary build of `c49beac`. Earlier streets, opponents, raises and all-in rules stayed fixed. Each setting played five regulars on the same 10,000 decks (six rotations each, 12 shards). The baseline on seed 1 was +32.98 ± 5.23 bb/100.

For each deck, we subtracted the baseline payout from the variant’s payout across all six rotations. The margins for changes against regulars are 1.96 times the standard error of those differences across decks. Each 95% interval covers one comparison. We used fresh seeds to check whether the gains held up.

| Sizes (% of pot) | bb/100 | Change in bb/100 | Decks with different payouts |
|---|---:|---:|---:|
| 25, 50, 75, 125 | +33.27 | +0.289 ± 0.273 | 43 |
| 33, 50, 75, 125 | +33.25 | +0.270 ± 0.260 | 37 |
| 50, 75, 100, 125 | +32.98 | +0.003 ± 0.008 | 3 |
| 50, 75, 125, 150 | +33.08 | +0.094 ± 0.214 | 15 |
| 50, 100 | +32.73 | -0.251 ± 0.298 | 24 |
| 75, 125 | +32.80 | -0.177 ± 0.315 | 27 |
| 33, 125 | +33.27 | +0.289 ± 0.307 | 61 |
| 50, 150 | +33.06 | +0.083 ± 0.217 | 19 |
| 50, 75, 100 | +32.75 | -0.230 ± 0.296 | 22 |
| 50, 75, 150 | +33.08 | +0.094 ± 0.214 | 15 |
| 33, 75, 125 | +33.27 | +0.284 ± 0.297 | 54 |
| 33, 75, 150 | +33.36 | +0.378 ± 0.366 | 67 |

No variant changed the hero’s net payout on more than 67 of 10,000 decks. Adding a pot-sized option changed just three. Adding 150% and replacing 125% with 150% produced identical payouts on every deck. Payout counts alone cannot tell us how often the hero chose a different action.

#### Validation on seeds 6 and 7

We retested the five largest gains and the effect of replacing 125% with 150% alone. Each seed used 10,000 new decks per setting. The pooled column covers 120,000 hands per setting and excludes seed 1.

| Sizes (% of pot) | Seed 6 change | Seed 7 change | Pooled change in bb/100 | Decks changed |
|---|---:|---:|---:|---:|
| 25, 50, 75, 125 | -0.042 | +0.108 | +0.033 ± 0.241 | 110 |
| 33, 50, 75, 125 | 0.000 | +0.116 | +0.058 ± 0.224 | 91 |
| 33, 125 | +0.018 | +0.072 | +0.045 ± 0.256 | 122 |
| 50, 75, 150 | +0.031 | -0.038 | -0.004 ± 0.041 | 36 |
| 33, 75, 125 | -0.041 | +0.037 | -0.002 ± 0.232 | 113 |
| 33, 75, 150 | -0.009 | -0.002 | -0.006 ± 0.236 | 148 |

#### Check against the other bots

We tested 33%, 75% and 150% against the other seven bots on seed 1, with 2,000 decks each (12,000 hands per setting). The margins for the random bot, maniac and engine with reads use the 12 shard means as in the [second pass](#regression-checks). The old engine uses fresh randomness for equity estimates, so its payouts can change even with identical decisions from the hero.

| Opponent | Original bb/100 | 33%, 75%, 150% | Change in bb/100 | Decks changed |
|---|---:|---:|---:|---:|
| nit | +31.44 | +32.29 | +0.84 ± 0.76 | 20 |
| maniac | +295.24 | +295.24 | +0.00 ± 0.00 | 0 |
| random | +216.96 | +216.75 | -0.21 ± 0.59 | 7 |
| old-engine | +41.42 | +45.93 | +4.51 ± 16.06 | 156 |
| engine | +0.00 | +0.02 | +0.02 ± 0.03 | 1 |
| engine-reads | -3.93 | -4.44 | -0.51 ± 0.86 | 5 |
| calling-station | +2121.91 | +2143.65 | +21.74 ± 15.40 | 211 |

Against the nit, a longer check on seeds 6 and 7 (10,000 decks each) reduced the estimated gain to +0.05 ± 0.36 bb/100.

Against the calling station, the gain held up at +24.37 bb/100 on seed 6 and +23.03 on seed 7. Across both seeds (2,000 decks each, 24,000 hands per setting), the change was **+23.70 ± 11.47 bb/100**. This bot checks or calls every time. The result supports testing these sizes against opponents who rarely fold. It does not justify changing the defaults for all opponents or tell us which of the two size changes helped.

### Fifth tuning pass on postflop all-ins

The [advisor](../poker-helper/src-tauri/crates/poker_agent/src/advisor/mod.rs) now converts a postflop bet or raise to an all-in above **40%** of the stack at the start of the street. Exactly 40% stays a normal bet or raise. Preflop still uses one third.

The baseline had two rules for going all-in after the flop.

1. The engine considers an all-in if the remaining stack is at most 1.5 times the pot on the flop or turn, or twice the pot on the river.
2. The engine converts a bet or raise into an all-in if the total committed on that street would exceed a third of the stack at the start of the street.

We tested four alternatives for each of the two pot limits and four for the stack rule. Each run changed one rule for the hero after the flop in a temporary build of `8de43dd`. Preflop play, opponents, bet sizes and raise multipliers stayed fixed. Turning off one rule leaves the others active. The hero can still go all-in when the legal bet exhausts the stack or when calling for the remaining chips.

Each setting played five [regulars](#regular-opponent) on 10,000 decks per seed, with six rotations and 12 shards. All 10,000 baseline payouts matched the river sweep on seed 1 (**+32.98 ± 5.23 bb/100**). We repeated all 12 comparisons on seeds 8 and 9, for 120,000 fresh hands per setting.

#### When the pot limits matter

On seed 1 with the original one-third rule, the hero could bet or raise 11,477 times on the flop and turn and 2,305 times on the river. The default pot limits offered an explicit all-in 243 and 453 times respectively. In all 696 cases, one of the ordinary bet or raise sizes already put the hero all-in. The engine evaluates each distinct chip total once.

For example, with 150 chips behind and 100 in the pot on a dry flop, the 75-chip bet exceeds a third of the stack. It becomes a 150-chip all-in even with the explicit option disabled. Raising the flop and turn limit to three times the pot added a distinct option in just three decisions on these decks.

#### Results against regulars

The table shows changes in bb/100 from the baseline on the same decks. We paired the net payouts across all six rotations of each deck. Margins are 1.96 times the standard error of those differences. “Same” means every deck returned the same net payout. The intervals cover individual comparisons. With just one changed deck, the margin is a poor estimate of uncertainty.

| Rule and limit | Seed 1 | Seed 8 | Seed 9 | Seeds 8 and 9 | Decks changed on 8 and 9 |
|---|---:|---:|---:|---:|---:|
| Flop and turn off | Same | Same | Same | Same | 0 |
| Flop and turn 1× pot | Same | Same | Same | Same | 0 |
| Flop and turn 2× pot | Same | Same | Same | Same | 0 |
| Flop and turn 3× pot | -0.050 ± 0.098 | Same | Same | Same | 0 |
| River off | Same | Same | Same | Same | 0 |
| River 1.5× pot | Same | Same | Same | Same | 0 |
| River 2.5× pot | Same | Same | Same | Same | 0 |
| River 3× pot | Same | Same | Same | Same | 0 |
| Stack 25% | -1.475 ± 1.350 | -1.162 | -1.470 | -1.316 ± 0.929 | 129 |
| Stack 40% | +0.517 ± 1.197 | +1.568 | +1.087 | +1.327 ± 0.998 | 98 |
| Stack 50% | -0.200 ± 1.592 | +1.459 | +1.560 | +1.509 ± 1.170 | 148 |
| Stack off | +2.091 ± 2.172 | +3.789 | +3.636 | +3.712 ± 1.569 | 267 |

#### Second check on stack commitment

Three alternatives gained on both seeds 8 and 9. We checked them on two more seeds, again using 10,000 decks each. The last column covers 240,000 hands per setting and excludes seed 1. The baseline on those four seeds was +32.72 ± 2.59 bb/100.

| Stack rule | Seed 10 | Seed 11 | Seeds 10 and 11 | Seeds 8 to 11 |
|---|---:|---:|---:|---:|
| Stack 40% | +0.05 | +0.53 | +0.29 ± 1.01 | +0.81 ± 0.71 |
| Stack 50% | -0.28 | +1.16 | +0.44 ± 1.12 | +0.97 ± 0.81 |
| Stack off | +2.17 | +2.63 | +2.40 ± 1.75 | +3.06 ± 1.18 |

#### Other opponents

Each matchup used seed 1 and 2,000 decks (12,000 hands per setting). The three right columns give changes from the baseline in bb/100. We used the [same margins as the second pass](#regression-checks), with 12 independent shard means for the random bot, maniac and engine with reads. We reused the river sweep’s baseline payouts except against the old engine, whose equity calculations draw fresh random samples. Both engine opponents kept the original rules.

| Opponent | Baseline bb/100 | 40% | 50% | Conversion off |
|---|---:|---:|---:|---:|
| nit | +31.44 | +1.90 ± 1.89 | +3.12 ± 2.37 | +4.21 ± 2.97 |
| maniac | +295.24 | Same | Same | Same |
| random | +216.96 | -3.21 ± 22.25 | -16.00 ± 37.37 | -51.77 ± 48.76 |
| old-engine | +49.98 | +15.04 ± 15.86 | +3.30 ± 14.84 | +4.16 ± 14.16 |
| engine | +0.00 | -0.10 ± 0.41 | -0.42 ± 0.75 | +1.45 ± 2.95 |
| engine-reads | -3.93 | -0.17 ± 0.38 | -0.14 ± 3.40 | +1.04 ± 4.55 |
| calling-station | +2121.91 | -16.78 ± 24.05 | -54.45 ± 39.10 | -158.08 ± 49.45 |

The loss against the random bot with conversion off did not repeat. A longer run on seed 16 (10,000 decks) gave +4.68 ± 29.57 bb/100. The interval still allows substantial gains or losses.

We repeated the calling station matchup on seed 6 with 2,000 more decks per setting. The combined column covers 24,000 hands per setting. All entries are changes in bb/100.

| Stack rule | Seed 6 | Seeds 1 and 6 |
|---|---:|---:|
| Stack 40% | +6.39 ± 21.19 | -5.20 ± 16.03 |
| Stack 50% | -23.23 ± 35.79 | -38.84 ± 26.50 |
| Stack off | -114.72 ± 45.40 | -136.40 ± 33.57 |

#### Decision and independent check

Keep the explicit pot limits. None of the eight alternatives changed a single payout on seeds 8 and 9. Lowering the stack threshold to 25% cost 1.32 ± 0.93 bb/100 against regulars. Both 50% and disabling conversion gained against regulars but lost against the calling station on both runs. The 40% threshold gained on all four fresh seeds against regulars and showed no clear loss against the other bots.

We selected 40% for a final check on seed 12, with 40,000 new decks (240,000 hands per setting). The baseline earned +31.82 ± 2.55 bb/100 and 40% earned +32.77 ± 2.56. The paired change was **+0.95 ± 0.64 bb/100**. The hero’s net payout changed on 169 decks. Across seeds 8 through 12 the gain was +0.88 ± 0.48 bb/100, including the decks used to select the threshold.

The updated engine reproduced all 50,000 individual deck payouts from the 40% experiment on seeds 1 and 12. For this check we added payout logging to the simulator and ran the updated engine with its normal settings.

### Sixth tuning pass on implied odds

Keep **four outs and 25% of the remaining effective stack**. The 33% and 50% limits led on seed 1. Their gains fell to +0.067 ± 0.285 and +0.166 ± 0.458 bb/100 on fresh decks. Neither result supports changing the default.

On the flop or turn, the engine can turn a fold into a call if a draw has at least four outs and the extra chips needed to break even are at most 25% of the effective stack left after calling. It uses the chance of hitting on the next card. This rule only applies when calling leaves chips behind and the engine would otherwise fold.

We tested 12 alternatives in a temporary build of `1609400`. Five changed only the minimum number of outs. Six changed only the share of the remaining stack the hero could expect to win. The last disabled the implied-odds rule, so calls justified by the current price still went through. Opponents kept the original rules. Bet sizes, preflop play and all-in thresholds stayed fixed.

#### Results against five regulars

We used the [regular matchup](#regular-opponent) with six seat rotations per deck and 12 shards. All 10,000 baseline deck payouts on seed 1 matched the previous pass (**+33.50 ± 5.30 bb/100**). We repeated every comparison on 10,000 new decks each for seeds 13 and 14, then 40,000 more on seed 15. The last three columns cover 360,000 hands per setting and exclude seed 1.

Each change in bb/100 compares net payouts on the same decks. Margins are 1.96 times the standard error of the paired differences across decks. These are individual 95% intervals. “Same” means the payouts matched on every deck. A changed hand counts one seat rotation in which the hero acted differently. A changed deck counts a difference in net chips across its six rotations.

| Setting | Seed 1 | Seeds 13 and 14 | Seed 15 | All fresh seeds | Hands changed | Deck payouts changed |
|---|---:|---:|---:|---:|---:|---:|
| 5 outs | Same | Same | Same | Same | 0 | 0 |
| 8 outs | -0.014 ± 0.082 | -0.012 ± 0.093 | -0.052 ± 0.099 | -0.038 ± 0.073 | 57 | 50 |
| 9 outs | -0.232 ± 0.814 | +0.017 ± 0.301 | -0.289 ± 0.288 | -0.187 ± 0.216 | 403 | 372 |
| 12 outs | -0.308 ± 1.030 | -0.195 ± 0.524 | -0.538 ± 0.411 | -0.424 ± 0.325 | 698 | 645 |
| 15 outs | -0.683 ± 1.266 | -0.356 ± 0.676 | -0.577 ± 0.494 | -0.503 ± 0.399 | 841 | 778 |
| 5% of stack | -0.640 ± 1.195 | -0.422 ± 0.669 | -0.569 ± 0.452 | -0.520 ± 0.375 | 737 | 684 |
| 10% of stack | -0.248 ± 1.049 | -0.269 ± 0.601 | -0.467 ± 0.423 | -0.401 ± 0.346 | 501 | 478 |
| 15% of stack | -0.032 ± 0.875 | -0.229 ± 0.533 | -0.326 ± 0.385 | -0.294 ± 0.312 | 374 | 358 |
| 20% of stack | -0.029 ± 0.784 | -0.019 ± 0.277 | -0.217 ± 0.285 | -0.151 ± 0.212 | 199 | 190 |
| 33% of stack | +0.763 ± 1.065 | +0.063 ± 0.462 | +0.069 ± 0.359 | +0.067 ± 0.285 | 899 | 877 |
| 50% of stack | +1.200 ± 1.391 | +0.215 ± 0.829 | +0.141 ± 0.547 | +0.166 ± 0.458 | 1828 | 1756 |
| Disabled | -0.642 ± 1.276 | -0.480 ± 0.727 | -0.453 ± 0.516 | -0.462 ± 0.421 | 887 | 819 |

Raising the minimum to five outs changed no decisions against regulars in these runs. A four-out draw can still qualify with deeper stacks, as the [gutshot tests](../poker-helper/src-tauri/crates/poker_agent/src/postflop/decision.rs) illustrate. Disabling implied-odds calls changed 887 hands on fresh decks and cost 0.462 ± 0.421 bb/100.

For opponents with deterministic decisions and no memory across hands, the temporary simulator replayed a seat rotation only when a setting changed the hero’s action. We checked the batch results against separate full runs on seed 1 for nine outs, the 50% limit and disabled implied odds. All 30,000 deck payouts matched.

#### Checks against the other bots

We tested both seed 1 leaders against the other seven bots on 2,000 decks each (12,000 hands per setting). The last two columns give changes from the baseline in bb/100. The random bot, maniac and engine with reads each played separate matches for every setting. Their margins use the [12 shard means](#regression-checks).

| Opponent | Baseline | 33% of stack | 50% of stack |
|---|---:|---:|---:|
| nit | +33.35 | -0.100 ± 0.196 | -1.435 ± 0.597 |
| maniac | +295.24 | Same | Same |
| random | +213.75 | +17.091 ± 43.936 | +0.268 ± 57.183 |
| old-engine | +41.48 | +20.262 ± 15.453 | +12.703 ± 15.388 |
| engine | +0.00 | +0.629 ± 1.785 | +1.427 ± 2.539 |
| engine-reads | -3.20 | -1.502 ± 3.524 | -0.512 ± 4.951 |
| calling-station | +2105.12 | Same | Same |

The 50% limit lost 1.435 ± 0.597 bb/100 against the nit on seed 1. On seeds 13 and 14 (10,000 decks each), the change was -0.485 ± 0.642 bb/100. The 33% limit returned -0.121 ± 0.263 bb/100 on those fresh decks.

The old engine estimates equity with fresh random samples on each run. Its only aggressive action is an all-in. With equal starting stacks the hero cannot call that bet and still have chips behind. In a separate 12,000-hand check, none of the 12 settings changed a hero decision against that bot. The differences in the table reflect the old engine’s randomness. The calling station never bets, so the hero never faces a call.

### Seventh tuning pass on planned re-raises

This pass set the [postflop advisor](../poker-helper/src-tauri/crates/poker_agent/src/postflop/decision.rs) to re-raise at **50% realized equity** when one opponent raised the hero’s flop or turn bet or raise and both players had chips left. The threshold stayed at 60% after a check, on the river and in multiway pots. If the only opponent raised all-in for less than the hero’s stack, the plan offered a call or fold. The [ninth pass](#ninth-pass-on-two-player-response-plans) replaced the thresholds for two-player decisions.

This changes the response plan and its three-times-raise summary. The engine still evaluates the current action independently. Bet sizes and all-in thresholds stay fixed. The [simulator’s engine bots](../poker-helper/src-tauri/crates/poker_sim/src/bots.rs) skip response plans, so a win-rate comparison cannot measure this change.

#### Replay method

A temporary build of `33ba933` ran the engine without reads against regular bots. Each match used 100 big blind starting stacks, blinds of 5 and 10 chips, 12 shards and one rotation per seat. We kept postflop decisions with two players left in the hand and a response plan. In six-max hands, the other four players had folded.

For each planned size, we copied the hand, applied the hero’s recommended action and checked the opponent’s legal bet or raise bounds. We applied the exact planned size, asked `recommend_with_seed` for the hero’s new action and checked its legality. The original hand continued unaffected. The replay used the simulator’s seed for each table view. We classified an all-in as a call if it only matched the opponent’s bet and as a raise if it increased the bet.

Agreement is the share of legal sizes for which the plan and the new decision both say fold, call or raise. Each size counts once even if the regular would rarely choose it. This measures consistency with the engine. It does not show whether the action is optimal or more profitable.

#### Nine thresholds

We first tested each threshold across all postflop plans, including responses to bets after checks. Seed 1 selected 50% on 11,666 legal replies. The heads-up runs used 4,000 decks per seed. Seeds 17 and 18 covered 23,757 replies. The six-max check used 10,000 decks on seed 19 and covered 30,398 replies. No proposed size fell outside the legal bounds in these equal-stack runs.

Changes are percentage points relative to 60% on the same replies. Each margin is 1.96 times the paired standard error, grouping all sizes, decisions and rotations from the same deck together.

| Threshold | Heads-up, seed 1 | Heads-up, seeds 17 and 18 | Change (points) | Six-max, seed 19 | Change (points) |
|---|---:|---:|---:|---:|---:|
| 40% | 90.93% | 90.66% | -1.30 ± 0.59 | 92.12% | +0.31 ± 0.53 |
| 45% | 92.12% | 92.28% | +0.31 ± 0.47 | 93.29% | +1.48 ± 0.43 |
| 50% | 92.72% | 93.40% | +1.43 ± 0.35 | 93.55% | +1.74 ± 0.34 |
| 55% | 92.26% | 92.80% | +0.83 ± 0.21 | 92.70% | +0.89 ± 0.22 |
| 60% | 91.39% | 91.96% | Baseline | 91.81% | Baseline |
| 65% | 90.38% | 91.14% | -0.83 ± 0.21 | 90.47% | -1.34 ± 0.25 |
| 70% | 89.35% | 90.17% | -1.79 ± 0.34 | 89.18% | -2.63 ± 0.35 |
| 75% | 88.14% | 88.98% | -2.98 ± 0.42 | 88.06% | -3.75 ± 0.42 |
| 80% | 87.36% | 88.08% | -3.89 ± 0.48 | 87.20% | -4.61 ± 0.46 |

On seeds 17 and 18, the 50% rule gained 1.89 points on the flop and 1.48 on the turn. On seed 19 it gained 2.12 and 2.06 points respectively. River agreement fell by 0.10 and 0.28 points, and no response after a check changed. We therefore limited the change to facing a raise on the flop or turn.

#### Final check on unused decks

We ran the updated advisor on two new seeds. Every planned response matched the rule selected above. The legal sizes and replayed actions matched the original engine in all 40,865 comparisons.

| Format | Seed | Decks | Plans | Legal replies | Original agreement | Updated agreement | Change in points |
|---|---:|---:|---:|---:|---:|---:|---:|
| Heads-up | 20 | 4,000 | 2,676 | 12,148 | 92.34% | 93.33% | +0.99 ± 0.46 |
| Six-max, two left | 21 | 10,000 | 6,417 | 28,717 | 92.09% | 93.84% | +1.76 ± 0.35 |
| Both | | 14,000 | 9,093 | 40,865 | 92.16% | 93.69% | +1.53 ± 0.28 |

Among the 11,216 flop and turn replies where the hero faced a raise and could legally raise again, agreement rose from 85.73% to 91.29%. The updated plan caught 912 raises it previously missed. It also suggested 288 more raises where the engine would call. Across the two final runs that left 624 fewer disagreements.

#### Why the advisor planned folds that the engine called

At `b3eef0c`, every one of the **1,563 planned folds followed by a call** came from implied odds. The planner compared realized equity with the immediate price. When the call would otherwise lose chips, the engine also checked whether a draw could earn enough on a later street.

We replayed seeds 20 and 21 and matched all 40,865 replies to the saved records. For each disagreement, the engine took the `ImpliedOddsCall` branch. The estimated opponent range, equity, realization factor and pot before the call all matched the plan. No disagreement in this group came from a changed range.

| Format | Flop after check | Turn after check | Flop after bet | Turn after bet | Total |
|---|---:|---:|---:|---:|---:|
| Heads-up, seed 20 | 152 | 373 | 8 | 3 | 536 |
| Six-max, two left, seed 21 | 269 | 732 | 18 | 8 | 1,027 |
| Both | 421 | 1,105 | 26 | 11 | 1,563 |

These replies came from 838 plans. Several sizes in the same plan could disagree. All calls left chips behind, had at least four outs and required at most 25% of the remaining effective stack in future winnings. There were no river cases.

### Eighth pass on implied odds in response plans

We kept the change to two-player response plans and fold limits. It corrected all 1,563 missed calls on seeds 20 and 21. On two fresh seeds it corrected another 1,518 without losing a single correct prediction. The engine made the same decisions throughout the fresh hands, so these results measure consistency with live play. They tell us nothing about a change in win rate.

With one opponent left on the flop or turn, the advisor now uses the engine’s [implied-odds rule](#sixth-tuning-pass-on-implied-odds) after a check, bet or raise. With at least four outs, it finds the largest whole-chip call that leaves chips behind and requires at most 25% of the remaining effective stack in future winnings. It extends the existing fold limit only when that call justifies a higher price. Planned raises stay intact.

For a raise, the advisor first counts the pot once both players have matched the hero’s wager. It credits chips already committed this street and uses the shorter starting stack. The limit shown to the player includes the hero’s wager. For example, after a bet of 3 chips, an affordable call of 12 means the opponent can raise to 15.

#### Replay on fresh decks

We repeated the previous replay against regulars with 100 big blind stacks, no reads, 12 shards and one rotation per seat. We compared each legal size with the same reply at `d7b1084`. The margins show 1.96 times the paired standard error, grouped by deck.

| Format | Seed | Decks | Legal replies | Before | After | Change in points | Corrected calls |
|---|---:|---:|---:|---:|---:|---:|---:|
| Heads-up | 22 | 4,000 | 11,511 | 93.32% | 97.71% | +4.39 ± 0.59 | 505 |
| Six-max, two left | 23 | 10,000 | 29,961 | 94.17% | 97.55% | +3.38 ± 0.31 | 1,013 |

Agreement rose from 38,955 of 41,472 replies (93.93%) to 40,473 (97.59%). Every changed prediction went from fold to call where the engine called. The legal sizes and replayed actions matched the baseline. Across 68,000 hands, all 476,393 actions and amounts in the original games matched as well.

All 999 remaining disagreements involved a raise. The advisor planned 673 calls and 10 folds where the engine raised, and 316 raises where it called.

Separately, 257 all-in calls exceeded the summary’s fold limit in both versions (84 heads-up and 173 six-max). The individual responses agreed with the engine in every case. An all-in realizes full equity, while the summary discounts equity out of position when chips remain. The implied-odds change left those cases untouched.

#### Why the plan and the engine disagreed on 999 raises

At `bc94e59`, the advisor used one equity threshold across all sizes that allowed a raise in the same plan. The engine compared the expected value of each candidate raise with the better of calling and folding. It raised only when the gain exceeded 1% of the pot.

We replayed seeds 22 and 23 with a temporary build that recorded both calculations. All 41,472 replies and 476,393 live actions matched the saved runs. In all 32,259 replies where raising was legal, the plan and the engine agreed on the opponent’s range, equity, realization factor before raising, pot and call amount. The 999 disagreements came from 458 plans.

| Reason for disagreement | Heads-up, seed 22 | Six-max, two left, seed 23 | Total |
|---|---:|---:|---:|
| Engine raised all-in and needed full equity realization to clear the margin | 148 | 446 | 594 |
| Engine raised all-in and cleared the margin even at the original realization factor | 15 | 54 | 69 |
| Engine raised with chips behind | 12 | 8 | 20 |
| Advisor planned a raise worth no more than a call | 71 | 157 | 228 |
| Advisor planned a raise whose gain was positive but at most 1% of the pot | 18 | 70 | 88 |
| Total | 264 | 735 | 999 |

Of the 683 raises the advisor missed, 663 were all-ins. In each of the 594 cases in the first row, the hero was out of position and the only raise the engine considered was all-in. We recalculated its value with 85% realization instead of 100%, holding the size, fold probability and equity when called fixed. None still cleared the margin. In the opposite direction, all 316 calls the advisor would have raised were profitable on price alone.

In 210 plans the engine raised against some sizes and declined to raise against others. Even choosing the better fixed answer separately for each plan would leave at least 217 wrong replies.

For example, on seed 22, deal index 235, seat 1 bet 50 on the flop. At 51.63% realized equity the plan would re-raise against 125, 150 and 200. Against 125 the engine raised to 375, worth 6.63 chips more than calling. Against 150 or 200 the threefold raise exceeded 40% of the 975-chip starting stack and became an all-in. Calling was worth 18.07 and 6.70 chips more, respectively.

The 257 all-in summary exceptions were separate. In those cases the opponent had already gone all-in and raising was unavailable.

### Ninth pass on two-player response plans

We kept the change. With one opponent left, the advisor now compares expected values for each legal bet or raise in the plan. It corrected all 999 disagreements on seeds 22 and 23 and every disagreement on two fresh seeds.

The advisor copies the table after the recommended action, checks the opponent’s legal limits and applies each planned size separately. It reuses the equity calculated for the opponent’s betting or raising range and the cached showdown results for individual hands. The same decision code used in live play then compares the available raises with calling or folding, including the 1% margin and implied odds. With multiple opponents the plan still requires 60% realized equity to re-raise.

#### Fresh replay against regulars

We compared the advisor with `db97bca` on new decks using the same blinds, 100 big blind starting stacks, seat rotations and 12 shards. For each legal size a temporary simulator build replayed the actions independently and called `recommend_with_seed` without reads. The margins show 1.96 times the paired standard error grouped by deck.

| Format | Seed | Decks | Legal replies | Before | After | Change in points | Corrected replies |
|---|---:|---:|---:|---:|---:|---:|---:|
| Heads-up | 24 | 4,000 | 12,087 | 97.64% | 100% | +2.36 ± 0.45 | 285 |
| Six-max, two left | 25 | 10,000 | 30,335 | 97.37% | 100% | +2.63 ± 0.31 | 797 |

Agreement rose from 41,340 of 42,422 replies (97.45%) to 42,422 of 42,422. In 482 plans the advisor corrected 752 calls and seven folds to raises, and 323 raises to calls. No correct reply changed. The legal sizes and replayed actions matched across versions. All 478,034 live actions and amounts in 68,000 hands matched as well. This measures agreement on the sampled decisions. It gives no evidence of a change in win rate.

All 9,436 fold limits and summary texts matched exactly. The summary describes the price of calling and can disagree with an individual response. On these fresh decks 247 all-in calls already exceeded the displayed limit. Seven corrected turn responses also recommend a raise above it. For those sizes the individual response matches the engine.

### Tenth pass on two-player summaries

With one opponent left, follow the listed response for an exact size. If any row contradicts the general rule, the Rust advisor now limits that rule to unlisted sizes. The numeric call limit, individual responses and UI stay the same. Multiway summaries keep their previous wording.

On seeds 24 and 25, 247 plans told the player to fold above a limit while listing a call or raise above it. Another 1,539 said to call any bet or raise while listing at least one raise. The updated summaries resolved all 1,786 conflicts on these seeds. We count each summary once, even when several rows contradict it.

We compared the new wording with `159a3b9` on fresh decks against regulars using the ninth pass replay settings. For each plan we checked the summary against every listed response. We also compared each legal size and action with an independent replay.

| Format | Seed | Decks | Plans | Conflicting “Fold” | Conflicting “Call any” | Conflicts after |
|---|---:|---:|---:|---:|---:|---:|
| Heads-up | 26 | 4,000 | 2,577 | 76 | 380 | 0 |
| Six-max, two left | 27 | 10,000 | 6,994 | 191 | 1,161 | 0 |

Only the 1,808 conflicting summaries changed. The other 7,763 kept their exact text. All 9,571 call limits, 43,113 individual replies and 479,669 live actions and amounts matched the baseline. This check covers the listed sizes. It does not establish which action the engine would choose at every unlisted size.

Two examples show why the exceptions matter.

- On seed 26, deal 12, seat 0 on the flop, the plan re-raises against 248, 297 and 396 but calls 975. The summary now reads “Follow the listed responses. Call any other raise.”
- On seed 27, deal 7,446, seat 1 on the turn, the plan raises against 297 and folds against 396 and 807. The summary now reads “For unlisted sizes, fold if they bet more than 286 (28.6 BB).”

### Eleventh pass on unlisted bets and raises

The summary predicted whether to fold in 99,234 of 100,573 sampled replies (98.67%). Its call instruction was much less reliable. When it said to call any unlisted bet or raise, the engine always continued but raised 15,514 times out of 19,547 (79.37%). We left play and advice unchanged.

#### Replay method

We used a temporary simulator build of `cba9c75` against regulars with no reads, blinds of 5 and 10 chips, 100 big blind stacks, 12 shards and one rotation per seat. Seed 28 covered 4,000 heads-up decks and seed 29 covered 10,000 six-max decks. We kept postflop plans with two players left. All 475,347 live actions and amounts across 68,000 hands and all 9,143 summaries matched a separate run that replayed the listed sizes.

After applying the hero’s recommendation, we sorted the opponent’s legal whole-chip totals and removed every listed size. We took the first and last remaining sizes and nine equally spaced positions between them, rounding halfway positions up. With 11 or fewer sizes we took them all. For each size we applied the wager to a separate copy of the hand, ran `recommend_with_seed` with the simulator’s seed for that view and checked the action’s legality. An all-in that only matched the wager counted as a call.

Each sampled size counts once. The sample gives large wagers more weight than they may receive in play. These figures measure consistency with the engine. We did not estimate how often the discrepancies arise in real games or what they cost.

#### Across the legal range

For the fold check, we counted a wager above a finite limit as a fold and everything else as a continuation. A finite limit does not specify whether to call or raise below it. We scored the explicit instruction to call any size separately. Margins are 1.96 times the standard error grouped by deck.

| Format | Plans | Sizes | Fold or continue agreement | Raises when told to call |
|---|---:|---:|---:|---:|
| Heads-up, seed 28 | 2,571 | 28,281 | 98.20% ± 0.38 | 3,685 of 4,884 (75.45% ± 3.43) |
| Six-max, two left, seed 29 | 6,572 | 72,292 | 98.85% ± 0.17 | 11,829 of 14,663 (80.67% ± 1.78) |

| Summary rule | Engine folded | Called | Raised | Total |
|---|---:|---:|---:|---:|
| Above a finite limit | 71,333 | 0 | 1,338 | 72,671 |
| At or below a finite limit | 1 | 7,557 | 797 | 8,355 |
| Call any unlisted size | 0 | 4,033 | 15,514 | 19,547 |

Every continuation above the limit was an all-in raise. The 1,338 raises came from 300 plans. A limit based on the price of calling cannot tell us when raising is worth more than folding.

Most missed raises occurred in hands where a listed response already made an exception to the general rule. In those plans the engine raised against 1,133 of 1,288 unlisted sizes above the limit (87.97%) and against 15,033 of 16,225 sizes covered by “Call any other” (92.65%). In plans without a listed exception, the corresponding rates were 205 of 71,383 (0.29%) and 481 of 3,322 (14.48%).

#### At the limit and one chip on either side

We checked each of the three totals independently for the 7,366 plans with finite limits. We skipped 7,377 totals outside the legal range and 551 already listed. That left 14,170 checks across 5,084 plans. The two samples overlap by 610 replies, which we replayed once and scored separately in each analysis.

| Opponent’s total | Engine folded | Called | Raised | Total |
|---|---:|---:|---:|---:|
| One chip below | 0 | 4,293 | 233 | 4,526 |
| At the limit | 5 | 4,491 | 233 | 4,729 |
| One chip above | 4,681 | 0 | 234 | 4,915 |

All five folds at the limit came on the river. Calling and folding were both worth zero chips, and the engine requires a positive gain to prefer a call. One chip above the limit, the engine raised all-in 234 times (4.76%). In 232 of the 4,173 plans with all three sizes available, it raised at all three.

On seed 29, deal 264, seat 1 checked the flop. The summary said to fold above 137 chips. The engine called 110, raised all-in to 970 against 136, 137 and 138, and folded against 587. On seed 28, deal 243, seat 0 faced a river raise. The summary said to call any raise. In separate replays, the engine called raises to 531 and 949 but went all-in to 950 against a raise to 601.

The next question is how to show when a raise can beat the usual call or fold. Moving the call limit alone would leave the call-versus-raise disagreements unresolved.

### Twelfth pass on evaluating an unlisted amount

When the opponent’s wager is known, evaluate that amount directly. On seeds 30 and 31, the planner’s exact calculation matched the engine on all 114,597 distinct unlisted wagers. Copying a nearby answer sometimes missed a raise even when the sizes differed by just one chip. This study changed neither advice nor live play.

#### Methods and controls

We repeated the [unlisted wager replay](#eleventh-pass-on-unlisted-bets-and-raises) in a temporary build of `e83ceee` against regulars. Seed 30 covered 4,000 heads-up decks and seed 31 covered 10,000 six-max decks with two players left in each sampled decision. A separate control run matched all 475,753 live actions and amounts, 9,160 summaries and every listed response.

Each method predicted fold, call or raise before the simulator applied the hypothetical wager to a copy of the hand. The reference was the action from `recommend_with_seed` on that new table. We scored the action category only. The planner and reference share the engine’s decision logic, so a match establishes consistency for that wager. It does not establish optimal play or a higher win rate.

- **Nearest** copies the response at the closest listed chip total. Ties go to the smaller total.
- **Nearest with limit** keeps a nearby raise. Otherwise it folds above the numeric limit and calls at other prices. We also tested this price rule alone, with no raises, as a comparison.
- **Extra sizes** divide the legal range into 4, 8 or 16 equal intervals. We rounded the midpoints to whole chips with ties up, skipped duplicates and used the planner to add the new responses to the lookup table.
- **Exact** uses the requested total in `heads_up_response` with the opponent’s narrowed range, equity and cached showdown results. It checks the hero’s legal options after that wager.

#### Agreement with the replay

The range sample includes 27,192 heads-up sizes and 73,568 six-max sizes. The boundary sample checks the finite limit and its one-chip neighbors wherever legal and unlisted. It shares 561 wagers with the range sample. Each size counts once per sample, regardless of how often an opponent would choose it.

| Method | Heads-up | Six-max | All 100,760 range samples | 14,398 boundary checks |
|---|---:|---:|---:|---:|
| Price alone | 83.65% | 81.45% | 82.05% | 94.68% |
| Nearest | 86.42% | 87.29% | 87.06% | 47.80% |
| Nearest with limit | 92.55% | 92.77% | 92.71% | 96.21% |
| Nearest, 4 extra | 96.58% | 95.99% | 96.15% | 50.25% |
| Nearest with limit, 4 extra | 98.66% | 98.42% | 98.49% | 99.19% |
| Nearest, 8 extra | 96.64% | 96.19% | 96.31% | 50.62% |
| Nearest with limit, 8 extra | 98.85% | 98.51% | 98.60% | 99.65% |
| Nearest, 16 extra | 97.32% | 96.93% | 97.03% | 50.86% |
| Nearest with limit, 16 extra | 98.98% | 98.65% | 98.74% | 99.71% |
| Exact | 100% | 100% | 100% | 100% |

With 16 extra sizes, keeping the call limit cut errors about whether to fold from 1,736 to 251 across the range and from 7,049 to 21 near the limit. Across all three actions, the 1,268 range errors consisted of 1,163 missed raises and 105 raises where the engine called or folded. Only 29 of the 100,760 requested totals coincided with an extra midpoint. Excluding them left agreement at 98.74%.

#### Runtime

We measured release builds on a Ryzen 5 5500U with six simulator threads and 12 shards. The following times assume the planner already has the table after the hero’s action and the range and equity calculations. Extra preparation includes evaluating and sorting the additional sizes once per plan. For lookups, we timed 64 passes over each plan’s queries and took the median per-query average across plans. We timed each exact evaluation individually. Timings exclude logging, UI and communication with Tauri.

| Method | Median extra preparation per plan | Median time per query |
|---|---:|---:|
| Nearest | None | 5.4 ns |
| Nearest with limit | None | 6.2 ns |
| Nearest with limit, 4 extra | 144 µs | 9.4 ns |
| Nearest with limit, 8 extra | 278 µs | 12.1 ns |
| Nearest with limit, 16 extra | 552 µs | 18.1 ns |
| Exact with cached calculations | None | 28.5 µs |

The 95th percentile for a cached exact evaluation was 134 µs. The combined time to rebuild the planning context and evaluate the first query was 1.49 ms at the median and 12.06 ms at the 95th percentile. The current advisor returns a plan without retaining this context for later queries. For a single known wager, the cached calculation cost less than preparing even four extra sizes. Repeated lookups after preparation were faster.

#### Fresh check one chip below all-in

In the first two runs, 1,068 of the 1,268 errors with 16 extra sizes and the call limit came exactly one chip below all-in. On seed 30, deal 16, seat 1 bet 38 on the flop. Facing a raise to 974, the engine raised to 975. Facing 975, it could only call or fold. The nearest size was 975, so the approximation copied the call.

We tested one additional size, the opponent’s maximum minus one chip, on new decks with the same settings. Seed 32 covered 4,000 heads-up decks and seed 33 covered 10,000 six-max decks. All approximations below kept the call limit. Every plan included the new size in its range sample, so we separated direct hits from changes at the other ten sizes.

| Extra midpoints | Errors before, out of 103,224 | Errors with the new size | Agreement with the new size | Other sizes corrected | Other sizes made worse |
|---|---:|---:|---:|---:|---:|
| 0 | 7,607 | 3,199 | 96.90% | 3,324 | 11 |
| 4 | 1,557 | 462 | 99.55% | 0 | 0 |
| 16 | 1,316 | 221 | 99.79% | 0 | 0 |

All three methods corrected the same 1,095 predictions at one chip below all-in. With four or 16 midpoints, every gain came from testing that amount directly. At the other 93,840 sizes, agreement with 16 midpoints stayed at 99.76%. The sample includes one near-all-in wager per plan, so its contribution to the overall rate depends on that sampling choice.

The 16 midpoints plus the near-all-in size took a median of 573 µs to prepare and 19 ns per lookup. This method missed 14 of 14,378 boundary checks. Exact evaluation matched all 117,008 distinct wagers on these two seeds, including the 594 that appeared in both samples. Its median was 29.3 µs with cached calculations and 1.85 ms including setup for the first query. All 477,344 live actions and 9,384 summaries matched the control run.

Across all four seeds the exact calculation matched the engine in all 231,605 replays. For a known wager, the next implementation to test is an exact query on demand. A saved response table makes sense when the same plan must answer many queries and occasional errors are acceptable.

### Exact wager query

`AdvisorSession::response_to_wager` uses the last table accepted by `observe` and the current opponent profiles. It rebuilds the hero’s recommendation, applies it to a copy of the table and evaluates the opponent’s exact wager with the same decision code as the listed responses. It leaves the hand history and opponent book intact.

After `observe_table`, invoke the Tauri command `response_to_wager` with `{"opponentTotal": 31}` to test an opponent’s total commitment of 31 chips on this street. The amount includes chips the opponent has already put in. For example, after a bet of 10 and a raise to 31, a call costs 21 more chips.

```json
{
  "after": { "kind": "bet_to", "total": 10 },
  "opponent_total": 31,
  "response": "call",
  "recommendation": { "kind": "call", "amount": 21 }
}
```

`after` identifies the assumed hero action. A call reports the extra chips in `amount`. A raise or all-in reports the hero’s street `total`. Use `response` to distinguish an all-in call (`call`) from an all-in raise (`re_raise`). A fold has no chip amount.

The query requires a postflop decision with exactly one opponent left who can bet after a check or raise after a wager. It rejects totals outside the opponent’s legal bounds and reports those bounds. A check that ends the street, a call, a fold or a hero all-in leaves no wager to evaluate. An unsuccessful observation leaves the last accepted table in place.

#### Checking a size in the advisor

Under **If they act**, enter the opponent’s street total in whole chips and click **Get response** or press Enter. The form accepts listed and unlisted sizes. Typing alone makes no request. Once the query succeeds, the opponent’s total and the exact response replace the general summary. The list shows only other sizes. Editing the amount restores the summary and the full list.

Rust supplies the inclusive `response_plan.wager_bounds` from the same legal actions it uses to validate the query. A minimum raise of 20 can be legal even if the first listed raise is 25. When `min_to` equals `max_to`, the opponent has just one legal size. The form stays hidden when the plan or bounds are absent, including multiway pots.

A table edit, a change to opponent settings or a reset of opponent stats requires fresh advice. Refreshing advice clears the form even if the table is unchanged. The UI ignores late replies and checks the requested total and the assumed hero action before showing the answer.

Rust tests cover legal bounds and Tauri serialization. From `poker-helper`, run `node --test tests/wager.test.mjs` with Node.js (tested on 26.15) to check input validation, reply matching and amount labels. A separate jsdom run with mocked Tauri replies exercised both submission methods, delayed results and errors, table edits, advice refreshes and opponent settings. The change leaves live decisions and engine settings unchanged.

#### Native desktop check

On 2026-12-14 we ran `3f61d17` on Linux with the built frontend embedded in the Tauri debug binary. We used an isolated display and a fresh opponent book. WebKitGTK needed temporary copies of libwoff2dec 1.0.2 and libjxl 0.11. The vision sidecar lacked NumPy, so we entered the table manually.

With 7c 7s on 7h 7d 2s 9c, blinds of 1 and 2, a pot of 10 and 195 chips behind each player, the advisor recommended betting 10. The form showed 20 to 195. Clicking **Get response** for 194 returned a raise all-in to 195. Pressing Enter for 195 returned a call all-in for 195 total. Entering 20 returned a raise to 60. The form rejected 196 and cleared the answer on edits. Changing the pot hid the form and marked the advice as stale. A separate flop check rejected 19 against the same minimum of 20.

The summary still said “Call any other raise” beside the exact raise for 194. The exact result agreed with the Rust command test. We changed how the advisor displays the reply and left the Rust decisions unchanged.

We replayed the same hand in the native app after the fix. For 194 the exact raise replaced the call rule, and the 195 row stayed visible. For 195 the app showed the all-in call once and kept the rows for 25, 30 and 40. Editing the amount restored the original plan. Changing the pot removed the custom result and marked the advice as stale.

#### Validation on fresh decks

A temporary simulator build tested `advisor::response_to_wager` against regulars without reads, using the [previous sampling method](#eleventh-pass-on-unlisted-bets-and-raises) plus every listed total. For each query, we checked the assumed hero action and opponent total, applied both actions to a separate hand and compared the result with `recommend_with_seed`. We checked the action category and the exact chip amount, including whether an all-in called or raised.

| Format | Seed | Decks | Plans | Listed | Unlisted | Mismatches |
|---|---:|---:|---:|---:|---:|---:|
| Heads-up | 34 | 4,000 | 2,544 | 11,533 | 31,724 | 0 |
| Six-max, two left | 35 | 10,000 | 6,899 | 30,952 | 86,284 | 0 |

All 160,493 queries matched. The 118,008 unlisted wagers included 103,873 samples across the legal range and 14,742 checks around the fold limit, with 607 overlaps counted once. The query distinguished 2,165 all-in calls from 23,181 all-in raises. Across 68,000 hands, all 478,704 live actions and amounts, 9,443 summaries and 42,485 listed responses matched the control runs from before the change.

On a Ryzen 5 5500U with six simulator threads, the release build took a median of 2.39 ms per query and 13.41 ms at the 95th percentile. These timings include rebuilding the current recommendation and evaluating the requested wager. They exclude session locking, profile lookup and Tauri communication. Some tests ran concurrently, so timings are approximate.

Separate tests checked opponent profiles, short all-ins, invalid totals and unchanged session state. A Tauri mock test invoked both commands and checked the serialized result.

### Saved hand replay

Open **Replay** to review the last 20 hands, newest first. The view starts at the latest step. Selecting another hand opens its first step. **Previous** and **Next** move within that hand. A selection stays in place across tab switches. If the selected hand drops out of the last 20, Replay returns to the newest step.

Each successful `observe_table` response adds a step with the submitted table and Rust’s original action history, recommendation, reason, confidence warnings, response plan and available expected values in chips. Preflop charts supply no EVs. A step can also record that there was no decision or that the advisor reported an error. Rejected requests, edits made after submission and hypothetical wager queries do not enter that step.

The first accepted observation after launching the app starts a new hand, even if the dealer and hole cards match the last saved hand. After that, `recorded_a_finished_hand` marks the start of each new hand. **New hand** alone changes the draft. Multiple observations on one street remain separate steps. When hand 21 arrives, the whole oldest hand drops out.

The Tauri host loads the archive into a replay store separate from the live session and opponent book. The read-only `replay_history` command returns that store. The UI fetches it when Replay first opens and refreshes it after a successful observation. Stepping through hands does not call the engine, restore the live table or change opponent stats.

#### Storage and recovery

The app writes a versioned, plain-text `replay.json` next to `opponents.json` in Tauri’s app data directory. On Linux the default is `~/.local/share/com.pokerhelper.dev/replay.json` unless `XDG_DATA_HOME` overrides the base directory. The file includes player names, cards, stacks and bets. To erase saved hands, close the app and delete `replay.json`. Resetting opponent stats leaves this file alone.

The host writes a temporary file before replacing the archive. If a write fails, Replay shows a warning and the next observation retries with all retained steps. If the file cannot be read or its format is unsupported, the host leaves it untouched and keeps new steps in memory for that session. To start a new archive, close the app, move the unreadable file elsewhere and reopen the app. Live advice remains available during replay storage errors.

#### Verification

Run `cargo test -p poker-helper -p poker_agent` from `poker-helper/src-tauri` and `node --test tests/*.test.mjs` from `poker-helper`. Tests cover hand boundaries, eviction, invalid files, failed writes, selection and exact restoration of the recorded advice. The host enables `serde_json`’s `float_roundtrip` feature because the default parser changed one EV in the last decimal place during a restart test.

In the native Linux app, we recorded preflop and turn steps, restarted and reviewed both steps with all five turn EVs. Navigation left the file unchanged. Repeating the same initial deal created hand 2 and preserved both steps of hand 1.

### Equal-strength hands at the postflop cutoff

The [range filter](../poker-helper/src-tauri/crates/poker_agent/src/postflop/narrowing.rs) used to stop partway through a group of equally strong hands. On a Kc 8d 2s flop, keeping half of AA, QQ and JJ meant keeping all six pairs of aces and whichever three pairs of queens came first after sorting. The choice of suits could change which flushes the opponent could make later.

The filter now gives each pair of queens half its original weight. When the remaining target falls between whole combinations, the filter divides the target by the mean weight of the tied group and rounds the count up. All hands in the group keep the same fraction of their original weight. A strong draw also keeps its usual share of the remainder. For example, a hand that keeps 25% as a made hand and half the rest as a draw retains 62.5% in total.

#### Simulation against five regulars

We compared each version with commit `8271234` on the same decks at 100 big blinds. Each deck was played in all six seat rotations with 12 shards and six threads. A temporary simulator example recorded the hero's combined payout per deck. The intervals below use the mean paired difference in bb/100 plus or minus 1.96 standard errors across decks.

| Version | Seeds | Hands per version | Original | Revised | Paired change (95% interval) | Decks with different payouts |
|---|---|---:|---:|---:|---:|---:|
| Split tied weight without rounding | 1, 41, 42 | 180,000 | +31.47 | +30.75 | -0.728 ± 0.567 | 218 of 30,000 |
| Round up and split | 1, 41, 42 | 180,000 | +31.47 | +31.05 | -0.422 ± 0.407 | 98 of 30,000 |
| Round up and split, independent check | 43 | 180,000 | +30.81 | +30.73 | -0.079 ± 0.250 | 81 of 30,000 |

We kept rounding to preserve the previous combination count for equal input weights. The first three seeds informed that choice. On seed 43 the interval includes both a small loss and a small gain. The change removes the dependence on suit order at the cutoff. These runs do not establish an increase in win rate.

To repeat the independent matchup on either revision, run `cargo run --release -p poker_sim -- --bot regular --deals 30000 --seed 43 --shards 12 --threads 6` from `poker-helper/src-tauri`. The standard command reports each version's win rate and interval. Computing the paired interval requires the individual deck payouts.

### Opening sizes at 20 and 40 big blinds

The simulator accepts `--stack-bb N` for six-max and heads-up games. All seats start each hand with the same positive whole number of big blinds. Omitting the option keeps the 100 BB default. The seed and deal index determine the cards, and the button moves one seat per deal.

The `opening_sizes` example compares six-handed games against five regulars or five tight opponents (`nit`). It uses the postflop cutoff fix in every run. The reference strategy opens to 2.5 BB from under the gun through the button and 3 BB from the small blind. We tested 2, 2.2 and 3 BB from the first four positions as a group, then 2, 2.5 and 3.5 BB from the small blind separately. The opening ranges stay fixed. Regulars share the advisor's preflop code, so the example keeps their reference opening sizes in every run. Tight opponents use their own strategy.

Each deck gives the hero one turn in each seat. The example replays a hand only when the hero opened from a position under test. Other hands contribute zero to the difference. We sum the six payout differences per deck and report the change in big blinds per 100 hands across all positions. Each ± value is 1.96 standard errors across decks. These 95% intervals apply to individual comparisons, without correction for testing multiple sizes. Runs with the same seed share cards across depths.

Run from `poker-helper/src-tauri`. Arguments are stack in BB, seed, number of decks and opponent.

```bash
for depth in 18 19 20 40; do
  RAYON_NUM_THREADS=6 cargo run --release -p poker_sim --example opening_sizes -- "$depth" 50 20000 regular
done
RAYON_NUM_THREADS=6 cargo run --release -p poker_sim --example opening_sizes -- 20 47 10000 nit
```

#### Choosing a size

At 20 BB, the first 5,000 decks against regulars (seed 44) gave an inconclusive result for the 2 BB open. Three fresh runs favored it. A 2.2 BB open also improved on 2.5 BB. The experiment did not establish which smaller size was better. We chose 2 BB because the gain repeated and the minimum raise works in whole chips at any blind level.

| Stack | Opponents | Seed | Hands | 2 BB vs 2.5 BB | 2.2 BB vs 2.5 BB |
|---:|---|---:|---:|---:|---:|
| 20 BB | regular | 44 | 30,000 | -0.466 ± 0.921 | -0.218 ± 0.808 |
| 20 BB | regular | 45 | 90,000 | +0.774 ± 0.514 | +0.787 ± 0.443 |
| 20 BB | regular | 46 | 120,000 | +0.565 ± 0.438 | +0.497 ± 0.400 |
| 20 BB | regular | 47 | 120,000 | +0.694 ± 0.402 | +0.574 ± 0.371 |
| 20 BB | nit | 45 | 30,000 | +0.437 ± 0.861 | +0.468 ± 0.574 |
| 20 BB | nit | 47 | 60,000 | +0.606 ± 0.521 | +0.306 ± 0.290 |
| 40 BB | regular | 44 | 30,000 | -0.118 ± 1.150 | -0.205 ± 0.815 |
| 40 BB | regular | 45 | 90,000 | +0.472 ± 0.598 | +0.189 ± 0.451 |
| 40 BB | regular | 46 | 120,000 | -0.354 ± 0.553 | -0.013 ± 0.440 |
| 40 BB | nit | 45 | 30,000 | +1.009 ± 1.212 | +0.755 ± 0.780 |

At 40 BB, opening to 2.5 BB from the small blind gained 0.536 ± 0.375 bb/100 against regulars on seed 44. The two follow-ups measured -0.087 ± 0.237 and -0.135 ± 0.177. We kept the 3 BB small blind open.

We also checked the 2 BB open against regulars below 20 BB. Over 24,000 hands per depth on seed 48, the changes at 16, 18 and 19 BB were -0.092 ± 0.810, -0.401 ± 0.876 and +0.361 ± 0.787 bb/100. On 72,000 fresh hands per depth (seed 49), the changes were +0.898 ± 0.580 at 18 BB and +0.792 ± 0.563 at 19 BB.

#### Final check against regulars

Seed 50 used the same 20,000 fresh decks at all four depths. The table compares a 2 BB open with 2.5 BB from under the gun through the button. The last column pools all regular runs at each depth, including the initial tests. We reconstructed the pooled mean and variance from the deck counts and rounded results above, so the combined intervals are approximate.

| Stack | Seed 50 change in bb/100 | All seeds | Total hands | Combined change in bb/100 |
|---:|---:|---|---:|---:|
| 18 BB | +0.398 ± 0.437 | 48, 49, 50 | 216,000 | +0.48 ± 0.33 |
| 19 BB | +0.475 ± 0.415 | 48, 49, 50 | 216,000 | +0.57 ± 0.31 |
| 20 BB | +0.481 ± 0.440 | 44, 45, 46, 47, 50 | 480,000 | +0.55 ± 0.22 |
| 40 BB | +0.430 ± 0.568 | 44, 45, 46, 50 | 360,000 | +0.13 ± 0.32 |

At 18 BB, the final interval includes zero, although the combined result favors the smaller open. At 40 BB, neither the final run nor the combined result establishes a gain. A 3.5 BB small blind open gained 0.169 ± 0.131 bb/100 at 40 BB on seed 50, but the earlier runs did not confirm that result.

This first test led us to use a 2 BB open from under the gun through the button with six players dealt in and an effective stack of 18 to 20 BB inclusive. Effective stack is the smaller of the hero's stack and the largest remaining opponent's stack at the start of the street. The simulations used equal stacks and bots. They do not measure results against people or with uneven stacks. The small blind, raises over limpers and opening ranges stay unchanged.

### Checking the opening size at 17 and 21 through 25 big blinds

We compared a 2 BB open with 2.5 BB at each whole depth just outside the original 18 to 20 BB rule. We used the [same six-handed replay](#opening-sizes-at-20-and-40-big-blinds) with equal stacks. Only the hero's first raise in an unopened pot from under the gun through the button varied. The other sizes printed by the example played no part in this decision.

Each depth used 60,000 hands against regulars on seed 51, another 120,000 on seed 52 and 60,000 against tight opponents on seed 53. Each deck counts as one observation across its six seat rotations. We used the same decks at every depth within a seed, so results at different depths can move together.

Run from `poker-helper/src-tauri`.

```bash
cargo build --release -p poker_sim --example opening_sizes
for depth in 17 21 22 23 24 25; do
  target/release/examples/opening_sizes "$depth" 51 10000 regular
  target/release/examples/opening_sizes "$depth" 52 20000 regular
  target/release/examples/opening_sizes "$depth" 53 10000 nit
done
```

The table gives the change in bb/100 across all hands. Positive values favor the 2 BB open. Each single run shows its 95% margin. The combined column pools the regulars' deck counts, means and variances from the rounded simulator output. Its margin uses 2.64 standard errors to allow for six comparisons (Bonferroni correction at 5%). The tight opponents provide a separate check.

| Stack | Regulars, seed 51 | Regulars, seed 52 | Regulars combined, adjusted | Tight opponents, seed 53 |
|---:|---:|---:|---:|---:|
| 17 BB | +0.502 ± 0.413 | +0.166 ± 0.336 | +0.278 ± 0.354 | +1.738 ± 0.517 |
| 21 BB | +0.372 ± 0.686 | -0.100 ± 0.511 | +0.057 ± 0.552 | -0.108 ± 0.547 |
| 22 BB | +0.313 ± 0.726 | -0.108 ± 0.521 | +0.032 ± 0.570 | -0.179 ± 0.570 |
| 23 BB | +0.743 ± 1.018 | +1.241 ± 0.726 | +1.075 ± 0.796 | -0.368 ± 0.618 |
| 24 BB | +0.848 ± 1.048 | +1.567 ± 0.759 | +1.327 ± 0.828 | -0.273 ± 0.504 |
| 25 BB | +1.711 ± 1.162 | +2.442 ± 0.853 | +2.198 ± 0.926 | -0.092 ± 0.526 |

At 17 BB, the regulars' adjusted interval included zero. We checked that depth separately on 300,000 fresh hands against regulars (seed 54). The change was +0.036 ± 0.212 bb/100. The gain against tight opponents alone did not justify changing the default.

At 21 and 22 BB the two regular runs disagreed on the sign of the change. At 23, 24 and 25 BB both runs favored 2 BB, and the combined intervals excluded zero. The first run against tight opponents leaned the other way, so we played 120,000 more hands per depth against tight opponents (seed 55). The changes were +0.445 ± 0.471, +0.364 ± 0.427 and +0.202 ± 0.422 bb/100 respectively. Across both runs against tight opponents, the changes were +0.17 ± 0.38, +0.15 ± 0.33 and +0.10 ± 0.33 bb/100. All three 95% intervals include zero.

```bash
target/release/examples/opening_sizes 17 54 50000 regular
for depth in 23 24 25; do
  target/release/examples/opening_sizes "$depth" 55 20000 nit
done
```

We kept the 18 to 20 BB rule and added a separate 23 to 25 BB range. The advisor uses 2 BB inside either range, including fractional depths between the tested endpoints. It keeps 2.5 BB at 17 BB, between 20 and 23 BB, and above 25 BB. The change applies only when six players were dealt in and the hero opens from under the gun through the button. It leaves the small blind, raises over limpers and hand selection unchanged.

The gain at 23 to 25 BB depends on the opponent model. Regulars use the advisor's preflop re-raise rules. For example, with no callers, an in-position 3-bet against 2.5 BB targets 7.5 BB. That exceeds one third of a 22 BB stack, so the regular goes all-in. At 23 BB the regular can raise to 7.5 BB and keep chips behind. The comparison measures the result of playing against these rules. It does not isolate the effect of this threshold or establish a gain against human opponents.

### Three-bets and all-ins at 20 and 40 big blinds

This first test led us to 3-bet in position to 2.5 times an opening raise of 2.5 to 3 BB at 40 BB effective. The [follow-up](#in-position-three-bets-from-30-to-40-big-blinds) covers the lower boundary. Six players must have been dealt in, and nobody may have limped or called. With a 10-chip big blind and a 25-chip open, that gives a raise to 63 chips after rounding. We kept the 20 BB strategy, out-of-position sizes, squeezes and the one-third all-in threshold.

#### What the replay changes

The reference strategy targets three times the open in position and 3.75 times out of position. A target above one third of the starting stack becomes an all-in. At 20 BB facing a 2 BB open, the in-position target is 6 BB. The out-of-position target of 7.5 BB becomes a shove.

The `three_bet_sizes` example keeps the hero's hand selection and compares three fixed multiples and an immediate shove separately in each position. The fixed multiples bypass the automatic shove for that decision. The replay skips unchanged decisions and excludes squeezes, calls and later re-raises. Both sizing examples keep the reference 3-bet policy for the baseline and for regular opponents, who normally share the advisor's preflop logic. Tight opponents use their own rules.

Each deck rotates the hero through all six seats. We sum the payout differences across those rotations before calculating the mean and 95% margin across decks. Results are in bb/100 across all hands, including hands where nothing changed. Each interval describes a single comparison. We used fresh decks to check the choices that looked promising in the initial runs.

#### Results against five regulars

The first 30,000 hands at each depth (seed 56) suggested keeping the 3x raise in position at 20 BB even when the advisor would shove. The gain of +0.257 ± 0.190 did not repeat on seeds 57 and 58 (-0.106 ± 0.159 and -0.042 ± 0.171). At 40 BB, the smaller in-position raise gained +0.068 ± 0.118 and +0.064 ± 0.074 on those two seeds. We checked both depths again on 300,000 fresh hands each (seed 60).

| Position | Candidate | 20 BB change | 40 BB change |
|---|---|---:|---:|
| In position | 2.5x | -0.070 ± 0.110 | +0.118 ± 0.072 |
| In position | 3x | -0.161 ± 0.106 | Same action |
| In position | 3.5x | -0.232 ± 0.110 | +0.018 ± 0.108 |
| In position | All-in | +0.004 ± 0.187 | +0.051 ± 0.458 |
| Out of position | 3x | -0.113 ± 0.301 | -0.005 ± 0.209 |
| Out of position | 3.75x | -0.119 ± 0.283 | Same action |
| Out of position | 4.5x | -0.238 ± 0.262 | -0.213 ± 0.123 |
| Out of position | All-in | Same action | -0.059 ± 0.624 |

At 20 BB the reference strategy shoved on 484 of 2,345 in-position 3-bets and all 3,776 out-of-position 3-bets. At 40 BB it shoved on none of them. The 2.5x in-position raise at 40 BB also gained +0.215 ± 0.202 against tight opponents over 120,000 hands (seed 59).

#### Independent check at 40 BB

On seed 61, the 2.5x in-position raise gained +0.068 ± 0.067 against regulars and +0.165 ± 0.130 against tight opponents, with 300,000 hands per matchup. The margin against regulars comes close to zero. A direct run of the updated advisor against the tight bots returned +16.9 bb/100, consistent with the replay's baseline of +16.703 plus the change of +0.165.

These games used equal starting stacks. Regulars opened to 2.5 BB or 3 BB and tight opponents opened to 3 BB. The advisor interpolates between those opening sizes and uses effective stack for uneven stacks. The experiment did not test nearby stack depths, uneven stacks or human opponents.

#### Reproduce the comparison

Run from `poker-helper/src-tauri`. Arguments are stack in BB, seed, deck count and opponent. Each group reports its number of 3-bets, how many were all-in under the reference policy and each candidate's change from that policy.

```bash
cargo build --release -p poker_sim --bins --examples
for depth in 20 40; do
  for bot in regular nit; do
    target/release/examples/three_bet_sizes "$depth" 56 5000 "$bot"
  done
  for seed in 57 58; do
    target/release/examples/three_bet_sizes "$depth" "$seed" 20000 regular
  done
  target/release/examples/three_bet_sizes "$depth" 59 20000 nit
  target/release/examples/three_bet_sizes "$depth" 60 50000 regular
done
for bot in regular nit; do
  target/release/examples/three_bet_sizes 40 61 50000 "$bot"
done
target/release/poker_sim --bot nit --stack-bb 40 --seed 61 --deals 50000
```

### In-position three-bets from 30 to 40 big blinds

This test supported a 3-bet to 2.5 times the open at 30 through 40 BB effective with six players dealt in. The hero must be in position facing a 2.5 to 3 BB open with no limpers or callers. For example, with 35 BB effective and a 10-chip big blind, a 25-chip open gives a raise to 63 chips. The [next test](#in-position-three-bets-from-21-to-29-big-blinds) checked shorter stacks. The out-of-position size, hand selection and preflop all-in threshold stay unchanged.

We first compared 2.5 times the open with 3 times at 30, 35, 38 and 39 BB. The full replay used 20,000 and 50,000 decks against regulars (seeds 62 and 63) and 30,000 against tight opponents (seed 64). The first run alone was inconclusive at all four depths. A larger run on fresh decks (seeds 65 and 66) still left the effect against regulars unclear at 38 and 39 BB.

#### Final comparison on fresh decks

At each depth, regulars played one million decks on seed 67 and tight opponents played 500,000 on seed 68. We also checked 40 BB and every whole depth between the initial test points before extending the rule. All seats had equal starting stacks. Each deck gives the hero all six positions. The same seed reuses the deals across depths, so results at different depths are correlated.

The table reports the paired change in bb/100 across all hands, including unchanged hands, with a 95% margin per comparison. Positive values favor 2.5 times the open. Each deck contributes one observation, the combined change in the six payouts.

| Effective stack | Five regulars | Five tight opponents |
|---:|---:|---:|
| 30 BB | +0.102 ± 0.016 | -0.015 ± 0.030 |
| 31 BB | +0.088 ± 0.014 | -0.024 ± 0.030 |
| 32 BB | +0.086 ± 0.014 | -0.011 ± 0.030 |
| 33 BB | +0.070 ± 0.018 | -0.011 ± 0.031 |
| 34 BB | +0.067 ± 0.019 | +0.007 ± 0.030 |
| 35 BB | +0.063 ± 0.018 | +0.007 ± 0.030 |
| 36 BB | +0.063 ± 0.019 | +0.051 ± 0.034 |
| 37 BB | +0.049 ± 0.020 | +0.069 ± 0.032 |
| 38 BB | +0.042 ± 0.021 | +0.087 ± 0.027 |
| 39 BB | +0.054 ± 0.017 | +0.197 ± 0.039 |
| 40 BB | +0.048 ± 0.018 | +0.207 ± 0.039 |

Against regulars, all eleven gains remain positive after a Bonferroni correction for eleven depths at 5% (2.84 standard errors per comparison). Against tight opponents the individual intervals include zero from 30 through 35 BB. We used the regulars as the primary comparison. The rule interpolates between the tested whole depths and uses effective stack at uneven tables. These results do not establish a gain against people or with uneven stacks.

#### How to repeat the run

The `--in-position-2.5x` option compares just the smaller in-position raise. A first pass uses the opponents' preflop actions and checks which seats would 3-bet in position as the hero. An eligible hero has yet to act, so all earlier actions belong to opponents. The simulator replays only those seat rotations with both sizes and records zero change for the rest. The first pass contributes no payout.

At every depth the comparison included 46,415 eligible rotations against regulars and 12,662 against tight opponents. The focused run matched the full replay's eligible counts and reported differences on all twelve initial combinations of depth, seed and opponent. Tests also compare each selected deck's payout change with the full replay.

Run from `poker-helper/src-tauri`. Omit the last flag for the full comparison of all sizes.

```bash
cargo build --release -p poker_sim --example three_bet_sizes
for depth in 30 31 32 33 34 35 36 37 38 39 40; do
  target/release/examples/three_bet_sizes "$depth" 67 1000000 regular --in-position-2.5x
  target/release/examples/three_bet_sizes "$depth" 68 500000 nit --in-position-2.5x
done
```

### In-position three-bets from 21 to 29 big blinds

The advisor uses the following totals when six players were dealt in, the hero has position on the opener and nobody limped or called. It still rounds to whole chips and goes all-in if the raise commits more than a third of the starting stack.

| Effective stack | Open that qualifies for a 2.5x 3-bet | Other opens |
|---|---|---|
| 21 BB to below 25 BB | None | 3x |
| 25 BB to below 29 BB | Exactly 2.5 BB | 3x |
| 29 through 40 BB | 2.5 to 3 BB inclusive | 3x |

With blinds of 5 and 10 and a stack of 270 chips, a 25-chip open now gets a raise to 63 chips. A 30-chip open still gets a raise to 90 chips. At 260 chips, that same 90-chip target would commit more than a third of the stack, so the advisor shoves. The tests left hand selection, out-of-position raises and squeezes unchanged.

#### Separating the opening size from the opponent

The original replay forced a 2.5x raise even over a 2 BB open and even if the automatic all-in rule would apply. At 23 to 25 BB the regular bots often opened to 2 BB, while tight bots opened to 3 BB. We added separate results for 2.5 BB and 3 BB opens and kept the one-third threshold in both. At 21 and 22 BB both multipliers shove over a 3 BB open, so the change there is zero.

We first checked 50,000 decks per depth and opponent on seed 69. The original unconditional results matched the earlier simulator at all nine depths. With each bot's usual opens, the larger runs used one million decks against regulars (seed 70) and 500,000 against tight opponents (seed 71). We checked 26 through 29 BB again on one million fresh decks per opponent (seeds 72 and 73). At 27 and 28 BB, changing the response to a 3 BB open cost 0.145 ± 0.039 and 0.132 ± 0.036 bb/100 against tight bots on seed 73.

We then held the opponents' opening amount fixed in both versions, keeping their hand selection and later decisions under the same policy. We screened 500,000 decks per matchup on seed 74 and checked the results on fresh decks. The final runs used one million decks per depth and opponent for each opening size, with six seat rotations per deck. We reused a seed across depths, so the results across rows are correlated.

#### Results with fixed opening amounts

Each cell gives the paired change in bb/100 across all hands with an individual 95% margin. Positive values favor the 2.5x 3-bet. Seed 75 used a 2.5 BB open and seed 76 used a 3 BB open. The same seed gives the same cards across stack depths. These are separate comparisons, not independent samples to pool across rows.

| Stack | 2.5 BB open, regulars | 2.5 BB open, tight | 3 BB open, regulars | 3 BB open, tight |
|---:|---:|---:|---:|---:|
| 23 BB | +0.079 ± 0.010 | -0.104 ± 0.029 | -0.048 ± 0.056 | +0.141 ± 0.061 |
| 24 BB | +0.087 ± 0.009 | -0.116 ± 0.031 | -0.025 ± 0.059 | +0.167 ± 0.063 |
| 25 BB | +0.100 ± 0.011 | -0.010 ± 0.017 | -0.003 ± 0.062 | +0.050 ± 0.072 |
| 26 BB | +0.117 ± 0.014 | -0.009 ± 0.018 | +0.019 ± 0.064 | +0.057 ± 0.075 |
| 27 BB | +0.114 ± 0.014 | 0.000 ± 0.018 | +0.110 ± 0.011 | -0.155 ± 0.038 |
| 28 BB | +0.110 ± 0.016 | +0.001 ± 0.018 | +0.103 ± 0.012 | -0.125 ± 0.035 |
| 29 BB | +0.102 ± 0.015 | +0.012 ± 0.018 | +0.110 ± 0.013 | +0.013 ± 0.020 |

We used regulars as the primary comparison and checked for repeated losses against tight opponents. Facing 2.5 BB at 23 and 24 BB, the smaller raise gained against regulars but lost against tight bots on both seeds 74 and 75. At 25 through 29 BB, the gains against regulars repeated and the tight-bot intervals included zero.

Facing 3 BB, the gain against regulars was uncertain through 26 BB. The losses against tight bots at 27 and 28 BB repeated on fresh deals. At 29 BB the smaller raise gained against regulars without a clear loss against tight bots. We extended the [existing 30 to 40 BB rule](#in-position-three-bets-from-30-to-40-big-blinds) down to 29 BB and limited the shorter-stack adjustment to an exact 2.5 BB open.

The advisor applies these cutoffs to fractional effective stacks. The simulator used whole depths, equal stacks and bots. The tests do not establish the effect against human opponents or uneven stacks.

#### Reproduce the fixed-size checks

Run from `poker-helper/src-tauri`. The last flag fixes opponents' opening amount without changing which hands they open. Omit it for their usual openings. The `2.5x` line reports the unconditional experiment. The `Facing` lines and `Both open sizes` keep the one-third all-in rule and exclude 2 BB opens. The count of changes distinguishes an unchanged action from a change that happens to give the same payout.

```bash
cargo build --release -p poker_sim --example three_bet_sizes
for depth in 23 24 25 26 27 28 29; do
  for bot in regular nit; do
    target/release/examples/three_bet_sizes "$depth" 75 1000000 "$bot" --in-position-2.5x --open-bb=2.5
    target/release/examples/three_bet_sizes "$depth" 76 1000000 "$bot" --in-position-2.5x --open-bb=3
  done
done
```

### Out-of-position three-bets from 25 to 40 big blinds

With six players dealt in, no limpers and no callers, the advisor can now 3-bet to three times the open out of position. The open must match an amount in the table exactly. Both ends of each effective stack range are inclusive.

| Open | Effective stack | Raise to |
|---|---|---|
| 2 BB | 25 to 32 BB | 6 BB |
| 2.5 BB | 29 to 38 BB | 7.5 BB |
| 3 BB | 34 to 40 BB | 9 BB |

The default is still 3.75 times the open, plus one open per caller. If the rounded default would commit more than one third of the hero's starting stack, the advisor keeps the shove. For example, with blinds of 1 and 2, a 6-chip open at 34 BB gives a default of 22.5 chips. Rounding to 23 puts the raise above one third of 68, so the hero still shoves. With blinds of 5 and 10 the corresponding default of 113 chips fits within one third of 340 and the advisor raises to 90.

#### How we chose the sizes

We compared 3x, 3.5x, 4x and 4.5x with the 3.75x reference at each whole depth from 25 through 40 BB. Each candidate kept the one-third all-in rule. The first run used the bots' normal opens, seed 77 and 100,000 decks per opponent and depth. Against regulars at 32 BB, the changes in bb/100 were +0.231 ± 0.081, +0.064 ± 0.049, -0.069 ± 0.037 and +0.049 ± 0.358 respectively. We took 3x forward because it also led at most other depths against regulars.

Regulars usually open to 2 BB at 25 BB and 2.5 BB at the deeper stacks. Tight bots open to 3 BB. We replayed each opening amount against both bots without changing which hands they open. Each cell below gives the change in bb/100 for 3x versus the reference, with an individual 95% confidence interval. The replay sums paired payout differences across all six hero seats per deck. Seats where the decision stays the same contribute zero. A 3 BB open at 25 and 26 BB leaves both strategies shoving.

| Stack | 2 BB regular | 2 BB tight | 2.5 BB regular | 2.5 BB tight | 3 BB regular | 3 BB tight |
|---|---:|---:|---:|---:|---:|---:|
| 25 BB | +0.121 ± 0.039 | +0.002 ± 0.030 | -0.315 ± 0.177 | +0.274 ± 0.170 | Same shove | Same shove |
| 26 BB | +0.145 ± 0.049 | +0.012 ± 0.039 | -0.289 ± 0.185 | +0.289 ± 0.178 | Same shove | Same shove |
| 27 BB | +0.147 ± 0.050 | +0.039 ± 0.036 | -0.273 ± 0.193 | +0.293 ± 0.185 | -0.573 ± 0.212 | +0.242 ± 0.170 |
| 28 BB | +0.152 ± 0.052 | +0.043 ± 0.038 | -0.246 ± 0.201 | +0.299 ± 0.192 | -0.556 ± 0.221 | +0.196 ± 0.191 |
| 29 BB | +0.140 ± 0.053 | +0.056 ± 0.032 | +0.186 ± 0.047 | -0.046 ± 0.085 | -0.557 ± 0.230 | +0.165 ± 0.216 |
| 30 BB | +0.139 ± 0.065 | +0.102 ± 0.054 | +0.178 ± 0.048 | -0.022 ± 0.041 | -0.547 ± 0.239 | +0.155 ± 0.225 |
| 31 BB | +0.132 ± 0.074 | +0.185 ± 0.074 | +0.184 ± 0.048 | -0.018 ± 0.041 | -0.571 ± 0.248 | +0.172 ± 0.233 |
| 32 BB | +0.145 ± 0.079 | +0.210 ± 0.074 | +0.186 ± 0.048 | -0.005 ± 0.043 | -0.558 ± 0.257 | +0.183 ± 0.241 |
| 33 BB | +0.134 ± 0.084 | +0.201 ± 0.079 | +0.187 ± 0.051 | -0.001 ± 0.044 | -0.543 ± 0.267 | +0.193 ± 0.249 |
| 34 BB | +0.105 ± 0.088 | +0.183 ± 0.085 | +0.182 ± 0.052 | -0.003 ± 0.046 | +0.207 ± 0.065 | -0.086 ± 0.137 |
| 35 BB | +0.082 ± 0.094 | +0.192 ± 0.087 | +0.175 ± 0.056 | +0.002 ± 0.044 | +0.205 ± 0.068 | +0.029 ± 0.042 |
| 36 BB | +0.080 ± 0.099 | +0.203 ± 0.089 | +0.183 ± 0.057 | +0.009 ± 0.044 | +0.217 ± 0.067 | +0.015 ± 0.048 |
| 37 BB | +0.082 ± 0.090 | +0.151 ± 0.075 | +0.152 ± 0.067 | +0.038 ± 0.064 | +0.222 ± 0.069 | +0.020 ± 0.049 |
| 38 BB | +0.080 ± 0.096 | +0.250 ± 0.098 | +0.111 ± 0.078 | +0.133 ± 0.075 | +0.238 ± 0.072 | +0.035 ± 0.050 |
| 39 BB | +0.027 ± 0.117 | +0.482 ± 0.136 | +0.084 ± 0.080 | +0.138 ± 0.077 | +0.252 ± 0.069 | +0.023 ± 0.050 |
| 40 BB | +0.005 ± 0.119 | +0.523 ± 0.137 | +0.031 ± 0.084 | +0.158 ± 0.077 | +0.220 ± 0.070 | +0.027 ± 0.050 |

Replacing a shove with 3x lost against regulars at 25 through 28 BB facing 2.5 BB and at 27 through 33 BB facing 3 BB. We kept those shoves even where tight bots favored the smaller raise.

#### Checks on fresh deals

We looked for a gain against regulars that held up on fresh deals and no clear loss against tight bots. The table shows selected checks near the cutoffs. The 2 BB and 2.5 BB upper limits are conservative choices. At some deeper stacks the smaller raise gained against tight bots, but the regular results were inconclusive.

| Open | Stack | Seed | Regular, bb/100 | Tight, bb/100 |
|---|---|---|---:|---:|
| 2 BB | 30 BB | 81 | +0.077 ± 0.048 | +0.084 ± 0.045 |
| 2 BB | 32 BB | 83 | +0.072 ± 0.059 | Not rerun |
| 2 BB | 33 BB | 83 | +0.035 ± 0.062 | Not rerun |
| 2 BB | 34 BB | 82 | +0.000 ± 0.051 | Not rerun |
| 2.5 BB | 29 BB | 81 | +0.145 ± 0.048 | -0.009 ± 0.086 |
| 2.5 BB | 38 BB | 83 | +0.081 ± 0.070 | Not rerun |
| 2.5 BB | 39 BB | 83 | +0.069 ± 0.072 | Not rerun |
| 2.5 BB | 40 BB | 82 | +0.027 ± 0.059 | Not rerun |
| 3 BB | 34 BB | 81 | +0.192 ± 0.057 | -0.052 ± 0.127 |
| 3 BB | 37 BB | 81 | +0.226 ± 0.054 | -0.019 ± 0.042 |
| 3 BB | 40 BB | 81 | +0.212 ± 0.058 | +0.008 ± 0.044 |

These intervals do not account for testing several sizes and depths. Runs with the same seed reuse the deals across depths. The tests used equal stacks and bots. They do not measure results against people or with uneven stacks. The advisor applies the ranges to fractional effective stacks as well.

#### Reproduce the out-of-position checks

Run these commands in Bash from `poker-helper/src-tauri`. The focused modes keep the reference 3-bet sizes for the baseline and for regular opponents. They count changed actions even if both hands pay the same amount.

```bash
cargo build --release -p poker_sim --example three_bet_sizes
sim=target/release/examples/three_bet_sizes
for bot in regular nit; do
  for depth in {25..40}; do
    "$sim" "$depth" 77 100000 "$bot" --out-of-position
    "$sim" "$depth" 78 250000 "$bot" --out-of-position-3x --open-bb=2.5
    deals=150000
    if (( depth == 25 )); then deals=250000; fi
    "$sim" "$depth" 79 "$deals" "$bot" --out-of-position-3x --open-bb=2
    if (( depth >= 27 )); then
      "$sim" "$depth" 80 200000 "$bot" --out-of-position-3x --open-bb=3
    fi
  done
  for pair in 2:30 2:35 2:40 2.5:29 2.5:40 3:34 3:37 3:40; do
    "$sim" "${pair#*:}" 81 250000 "$bot" --out-of-position-3x --open-bb="${pair%:*}"
  done
done
for pair in 2:34 2:35 2.5:40; do
  "$sim" "${pair#*:}" 82 500000 regular --out-of-position-3x --open-bb="${pair%:*}"
done
for pair in 2:{28..33} 2.5:{37..39}; do
  "$sim" "${pair#*:}" 83 300000 regular --out-of-position-3x --open-bb="${pair%:*}"
done
```

### Three-bets with uneven stacks

We kept the [in-position](#in-position-three-bets-from-21-to-29-big-blinds) and [out-of-position](#out-of-position-three-bets-from-25-to-40-big-blinds) sizing rules. The combined gain against regular bots held up on fresh deals in five six-max layouts. Against tight bots the combined gain cleared zero in three layouts. The other two intervals included zero.

The simulator accepts one depth for the table or a comma-separated list of whole big blinds in seat order. Each hand resets the stacks. On a given deck the cards, button and stack at each seat stay fixed through all six rotations. Each player gets each stack once. The button advances on the next deck. This measures the hero across the table, not a single hero stack held constant against five opponents.

The `three_bet_sizes` example with `--table-depth` reproduces this experiment using the table's effective stack. Use `--current` to include the later adjustments [in position](#in-position-three-bets-at-41-to-100-big-blinds) and [in the small blind](#out-of-position-three-bets-at-41-to-100-big-blinds). Both modes compare against the reference sizes of 3 times the open in position and 3.75 times out of position. Both strategies use the same opening decisions, hand selection and one-third all-in rule. Regular opponents keep the reference 3-bet sizes in both runs. Tight bots use their own strategy.

The replay finds the seats where the hero would choose a different action, then plays both versions from the start for those seats. Other seats contribute zero to the difference. It sums the chip differences across rotations before computing the mean and 95% margin per deck. The position and opener-stack breakdowns each account for the same total. A covering opener started with at least as many chips as the hero. The advisor measures effective stack against the largest remaining opponent, who can be someone other than the opener.

#### Results with uneven stacks

We used 200,000 decks per layout and bot on seed 85, then one million fresh decks on seed 86. The table gives the seed 86 change in bb/100 across all hands with individual 95% margins. Positive values favor the current rules. The first two layouts use the same stacks in different seat orders. Layouts share deals within a seed, so their results are correlated.

| Starting BB in seat order | Regular, in position | Regular, out of position | Regular, combined | Tight, combined |
|---|---:|---:|---:|---:|
| 20,40,25,38,29,34 | +0.034 ± 0.011 | +0.089 ± 0.023 | +0.123 ± 0.026 | +0.010 ± 0.028 |
| 40,29,20,34,25,38 | +0.038 ± 0.011 | +0.070 ± 0.022 | +0.108 ± 0.025 | +0.015 ± 0.029 |
| 16,20,25,29,34,40 | +0.028 ± 0.008 | +0.054 ± 0.017 | +0.082 ± 0.019 | +0.037 ± 0.018 |
| 25,32,28,33,38,39 | +0.062 ± 0.013 | +0.066 ± 0.024 | +0.127 ± 0.027 | +0.028 ± 0.022 |
| 20,100,25,60,29,40 | +0.034 ± 0.010 | +0.058 ± 0.016 | +0.092 ± 0.019 | +0.039 ± 0.014 |

One subgroup warrants another look. With stacks of 16,20,25,29,34,40 BB, a tight opener covered the hero in only 340 changed decisions on seed 86. Those decisions contributed -0.008 ± 0.006 bb/100 across all hands. Two further runs of one million decks each gave -0.006 ± 0.005 on seed 87 and 0.000 ± 0.007 on seed 88. The combined change stayed positive on both seeds. These exploratory comparisons do not establish which individual hands should change or how the strategy performs against people.

#### Reproduce the uneven-stack runs

Run in Bash from `poker-helper/src-tauri`. The current-strategy replay requires at least 16 BB in every seat. The fixed-size experiments accept 16 to 40 BB per seat. The main simulator also supports heads-up games and stacks down to 1 BB.

```bash
cargo build --release -p poker_sim --example three_bet_sizes
sim=target/release/examples/three_bet_sizes
for stacks in 20,40,25,38,29,34 40,29,20,34,25,38 16,20,25,29,34,40 25,32,28,33,38,39 20,100,25,60,29,40; do
  for bot in regular nit; do
    "$sim" "$stacks" 85 200000 "$bot" --table-depth
    "$sim" "$stacks" 86 1000000 "$bot" --table-depth
  done
done
for seed in 87 88; do
  "$sim" 16,20,25,29,34,40 "$seed" 1000000 nit --table-depth
done
```

### Should the opener's stack determine the three-bet?

We kept the table's effective stack as the general rule. A [follow-up](#in-position-three-bets-at-41-to-100-big-blinds) tested a narrower exception. The advisor measures effective stack as the smaller of the hero's stack and the largest stack among opponents still in the hand. The `three_bet_sizes` example accepts `--opener-stack` to test two changes separately against the original table-depth rule.

- When the opener starts shorter than the hero, use the opener's stack to select the raise size. This can only change a decision if another live opponent has more chips than the opener.
- When the opener starts deeper than the hero, both depth calculations give the hero's stack. We tested restoring the default 3x raise in position and 3.75x raise out of position in those hands. Equal stacks enter neither experiment.

Both comparisons keep the hero's hand selection and one-third all-in rule. As in the [uneven-stack replay](#three-bets-with-uneven-stacks), regular opponents use the reference sizes and tight bots keep their usual strategy. Each estimate reports the paired change in bb/100 across all hands with an individual 95% margin. Positive values favor the proposed change. The simulator groups all six rotations by deck. It counts a changed decision even when the payout stays the same.

#### Fresh deals at the original five tables

We first replayed seed 86. For all ten combinations of layout and bot, restoring the defaults when covered reproduced the change count and reversed the payout difference from the earlier covering-opener comparison. The table uses fresh deals from seed 89, one million decks per layout and bot.

| Starting BB in seat order | Shorter opener, regular | Shorter opener, tight | Restore defaults, regular | Restore defaults, tight |
|---|---:|---:|---:|---:|
| 20,40,25,38,29,34 | -0.004 ± 0.008 | -0.010 ± 0.006 | -0.061 ± 0.016 | +0.024 ± 0.020 |
| 40,29,20,34,25,38 | -0.004 ± 0.008 | -0.027 ± 0.008 | -0.049 ± 0.013 | +0.007 ± 0.019 |
| 16,20,25,29,34,40 | -0.014 ± 0.009 | -0.022 ± 0.010 | -0.001 ± 0.006 | +0.001 ± 0.006 |
| 25,32,28,33,38,39 | -0.005 ± 0.010 | -0.019 ± 0.010 | -0.034 ± 0.012 | +0.001 ± 0.005 |
| 20,100,25,60,29,40 | -0.010 ± 0.007 | +0.001 ± 0.006 | -0.038 ± 0.012 | -0.001 ± 0.011 |

Using a shorter opener's stack showed no clear gain in any of these layouts. Restoring defaults when covered lost against regular bots in four layouts. It gained against tight bots in the first layout on seed 89, but the earlier estimate of +0.006 ± 0.020 on seed 86 included zero.

At 16,20,25,29,34,40 BB, all 340 changes against covering tight openers on seed 86 came out of position. Restoring the default gained +0.008 ± 0.006. On seed 89, 315 changes gave +0.001 ± 0.006. We also alternated 60 BB stacks with 34, 35, 38 or 40 BB and fixed the opening size at 3 BB. At 34 BB this gave 4,239 out-of-position changes against covering tight openers on 500,000 decks. The difference was +0.003 ± 0.045. None of the four depths showed a clear gain against covering tight openers out of position.

#### Deeper stacks behind a shorter opener

In position, the opener's stack sometimes favored a smaller 3-bet when the hero and another live player both had more than 40 BB. With 29,60,34,60,38,60 BB, a fixed 3 BB open and seed 91, the in-position gain was +0.040 ± 0.017 against regular bots and +0.026 ± 0.016 against tight bots. Out of position the same change cost 0.024 ± 0.010 against tight bots.

We checked the in-position result with the regular bots' usual opens and different seat orders. Each cell compares the shorter opener's stack with the original table-depth rule. The last two layouts gave weaker evidence than the fixed-size run.

| Starting BB in seat order | Seed 92, 500,000 decks | Seed 93, one million decks |
|---|---:|---:|
| 34,38,29,60,60,60 | +0.017 ± 0.010 | +0.009 ± 0.006 |
| 29,42,38,41,34,43 | +0.020 ± 0.012 | +0.020 ± 0.008 |
| 40,50,45,34,29,90 | +0.008 ± 0.017 | +0.011 ± 0.011 |
| 100,40,39,100,100,32 | 0.000 ± 0.012 | +0.006 ± 0.007 |

These exploratory comparisons reuse deals within each seed. The intervals do not account for testing multiple layouts. We have no evidence here about human opponents.

#### Reproduce the opener comparisons

Run in Bash from `poker-helper/src-tauri`. Each command reports both changes separately. The optional opening amount fixes the bots' opening size while preserving their hand selection.

```bash
cargo build --release -p poker_sim --example three_bet_sizes
sim=target/release/examples/three_bet_sizes
for bot in regular nit; do
  for stacks in 20,40,25,38,29,34 40,29,20,34,25,38 16,20,25,29,34,40 25,32,28,33,38,39 20,100,25,60,29,40; do
    for seed in 86 89; do
      "$sim" "$stacks" "$seed" 1000000 "$bot" --opener-stack
    done
  done
  for depth in 34 35 38 40; do
    "$sim" "$depth,60,$depth,60,$depth,60" 90 500000 "$bot" --opener-stack --open-bb=3
  done
  for depth in 60 100; do
    for open in 2.5 3; do
      "$sim" "29,$depth,34,$depth,38,$depth" 91 500000 "$bot" --opener-stack --open-bb="$open"
    done
  done
  for stacks in 34,38,29,60,60,60 40,50,45,34,29,90 100,40,39,100,100,32 29,42,38,41,34,43 25,60,27,60,28,60; do
    "$sim" "$stacks" 92 500000 "$bot" --opener-stack
  done
done
for stacks in 34,38,29,60,60,60 40,50,45,34,29,90 100,40,39,100,100,32 29,42,38,41,34,43; do
  "$sim" "$stacks" 93 1000000 regular --opener-stack
done
```

### In-position three-bets at 41 to 100 big blinds

The advisor uses a 2.5x in-position 3-bet when the hero starts with 41 to 100 BB, another opponent still in the hand has at least 41 BB, and the opener meets the conditions below. Six players must have been dealt in, with no limpers or callers. Stacks include chips already committed preflop.

| Exact open | Opener's starting stack | Raise to before rounding |
|---|---|---|
| 2.5 BB | 25 to 40 BB | 6.25 BB |
| 3 BB | 29 to 40 BB | 7.5 BB |

For example, the button has 60 BB, a blind has 80 BB and a player with 34 BB opens to 3 BB. The old rule used the 60 BB effective stack and raised to 9 BB. The advisor now uses the opener's 34 BB and raises to 7.5 BB. The [existing sizing rules](#in-position-three-bets-from-21-to-29-big-blinds) still apply when the table's effective stack is 40 BB or less. The change leaves out-of-position raises, squeezes, hand selection and all-in thresholds intact.

#### Shuffled stacks

The [earlier tests](#should-the-openers-stack-determine-the-three-bet) suggested a gain at some seat orders. We drew three independent whole depths from each of two inclusive ranges, then shuffled the six stacks for each deck. All six rotations kept the same cards, seat stacks and button. Changing the stack ranges preserves the cards and button for a given seed and deck index.

The `--deep-in-position` replay compares using the opener's depth with using the table's effective depth. It replays only decisions where the sizes differ. Each deck contributes the sum of the payout changes across the six rotations, including zeros for unchanged hands. Positive values favor the smaller raise. Results are in big blinds per 100 hands with individual 95% margins.

We screened each setting on 300,000 decks with seed 94. The table shows one million fresh decks per setting and bot on seed 95. The deep range applies to all three deep players. The short range includes the opener. Fixing the opening amount preserves each bot's hand selection.

| Short stacks | Open | Deep stacks | Regular | Tight |
|---|---:|---|---:|---:|
| 25 to 28 BB | 2.5 BB | 41 to 60 BB | +0.009 ± 0.007 | +0.010 ± 0.007 |
| 25 to 28 BB | 2.5 BB | 61 to 80 BB | +0.012 ± 0.006 | +0.005 ± 0.007 |
| 25 to 28 BB | 2.5 BB | 81 to 100 BB | +0.020 ± 0.007 | +0.004 ± 0.006 |
| 29 to 40 BB | 2.5 BB | 41 to 60 BB | +0.011 ± 0.010 | +0.025 ± 0.011 |
| 29 to 40 BB | 2.5 BB | 61 to 80 BB | +0.013 ± 0.008 | +0.009 ± 0.007 |
| 29 to 40 BB | 2.5 BB | 81 to 100 BB | +0.018 ± 0.010 | +0.011 ± 0.007 |
| 29 to 40 BB | 3 BB | 41 to 60 BB | +0.017 ± 0.009 | +0.011 ± 0.010 |
| 29 to 40 BB | 3 BB | 61 to 80 BB | +0.015 ± 0.009 | +0.013 ± 0.007 |
| 29 to 40 BB | 3 BB | 81 to 100 BB | +0.010 ± 0.010 | +0.015 ± 0.010 |

#### Checks on fresh deals

We also let each bot choose its usual opening size on seed 96. Each run used one million decks with deep stacks from 41 to 100 BB. Against regular bots, the change gained +0.014 ± 0.006 at 25 to 28 BB, +0.015 ± 0.010 at 29 to 34 BB and +0.027 ± 0.008 at 35 to 40 BB. Tight bots open to 3 BB, so the first group had no changed decisions against them. The other two groups gained +0.013 ± 0.008 and +0.016 ± 0.010 respectively.

The final check drew across the full eligible ranges on seed 97. Each cell used two million decks. For example, 19,520 decisions changed against regulars facing a 2.5 BB open across 12 million hands.

| Open | Short stacks | Deep stacks | Regular | Tight |
|---|---|---|---:|---:|
| 2.5 BB | 25 to 40 BB | 41 to 100 BB | +0.012 ± 0.006 | +0.012 ± 0.006 |
| 3 BB | 29 to 40 BB | 41 to 100 BB | +0.016 ± 0.006 | +0.011 ± 0.007 |

The gains are small. Some individual intervals in the first table include zero. Runs with the same seed share cards and the intervals do not account for testing multiple settings. These estimates apply to the simulated bots and stack distribution. We did not test human opponents or every individual depth separately. The advisor applies the inclusive limits to fractional stacks as well.

#### Reproduce the deep-stack runs

Run in Bash from `poker-helper/src-tauri`. The first range gives the deeper stacks and the second gives the shorter stacks. Omit the opening flag to keep the bots' usual sizes.

```bash
cargo build --release -p poker_sim --example three_bet_sizes
sim=target/release/examples/three_bet_sizes
for bot in regular nit; do
  for seed in 94 95; do
    decks=1000000
    if (( seed == 94 )); then decks=300000; fi
    for deep in 41-60 61-80 81-100; do
      "$sim" "$deep,25-28" "$seed" "$decks" "$bot" --deep-in-position --open-bb=2.5
      for open in 2.5 3; do
        "$sim" "$deep,29-40" "$seed" "$decks" "$bot" --deep-in-position --open-bb="$open"
      done
    done
  done
  for short in 25-28 29-34 35-40; do
    "$sim" "41-100,$short" 96 1000000 "$bot" --deep-in-position
  done
  "$sim" 41-100,25-40 97 2000000 "$bot" --deep-in-position --open-bb=2.5
  "$sim" 41-100,29-40 97 2000000 "$bot" --deep-in-position --open-bb=3
done
```

### Out-of-position three-bets at 41 to 100 big blinds

The small blind now raises to 3 times the open in the spots below. The small blind must start with 41 to 100 BB and the big blind with at least 41 BB. Six players must have been dealt in, with no limpers or callers. Starting stacks include posted blinds and the opening raise.

| Exact open | Opener's starting stack | Small blind raises to |
|---|---|---|
| 2 BB | 25 to 32 BB | 6 BB |
| 2.5 BB | 29 to 38 BB | 7.5 BB |
| 3 BB | 34 to 40 BB | 9 BB |

The big blind still has a decision when the small blind acts. With 60 BB in both blinds and a 34 BB opener, the table gives the small blind an effective stack of 60 BB. Using the opener's 34 BB instead brings the 2.5 BB and 3 BB opens into the [existing 3x ranges](#out-of-position-three-bets-from-25-to-40-big-blinds). Outside the new conditions the advisor keeps the previous sizing rules, including the one-third all-in threshold.

When the action reaches the big blind against a lone shorter opener, the effective stack already equals the opener's stack. The big blind acts in position against a small-blind open, so this comparison excludes those hands.

#### Paired results by blind

The `--deep-out-of-position` replay uses the [same shuffled stacks](#shuffled-stacks) as the in-position comparison. It counts out-of-position 3-bets by deep players against short openers separately for each blind. It tests the opener's stack only when the table's effective stack reaches 41 BB. This preserves existing raises at lower effective stacks, which the [earlier experiment](#should-the-openers-stack-determine-the-three-bet) could reverse.

We first screened three deep ranges on 300,000 decks each with seed 98. Seed 99 used two million fresh decks per opening size and bot across the full deep range. Seed 100 repeated the three ranges on one million fresh decks per setting. The figures give the small blind's contribution to the change in BB per 100 hands across all six rotations. Each deck contributes one paired difference, including zero for unchanged hands.

| Open | Short stacks | Deep stacks | Regular | Tight |
|---|---|---|---:|---:|
| 2 BB | 25 to 32 BB | 41 to 100 BB | +0.015 ± 0.005 | +0.014 ± 0.004 |
| 2.5 BB | 29 to 38 BB | 41 to 100 BB | +0.017 ± 0.007 | +0.013 ± 0.005 |
| 3 BB | 34 to 40 BB | 41 to 100 BB | +0.022 ± 0.008 | +0.013 ± 0.007 |
| 2 BB | 25 to 32 BB | 41 to 60 BB | +0.023 ± 0.009 | +0.013 ± 0.007 |
| 2.5 BB | 29 to 38 BB | 41 to 60 BB | +0.021 ± 0.011 | +0.018 ± 0.009 |
| 3 BB | 34 to 40 BB | 41 to 60 BB | +0.015 ± 0.011 | +0.007 ± 0.010 |
| 2 BB | 25 to 32 BB | 61 to 80 BB | +0.023 ± 0.006 | +0.016 ± 0.006 |
| 2.5 BB | 29 to 38 BB | 61 to 80 BB | +0.030 ± 0.006 | +0.014 ± 0.006 |
| 3 BB | 34 to 40 BB | 61 to 80 BB | +0.014 ± 0.013 | +0.014 ± 0.008 |
| 2 BB | 25 to 32 BB | 81 to 100 BB | +0.017 ± 0.007 | +0.012 ± 0.007 |
| 2.5 BB | 29 to 38 BB | 81 to 100 BB | +0.030 ± 0.007 | +0.018 ± 0.006 |
| 3 BB | 34 to 40 BB | 81 to 100 BB | +0.029 ± 0.007 | +0.015 ± 0.006 |

For the last check, each bot chose its usual opens on two million decks with seed 101. We drew short stacks from 25 to 40 BB and deep stacks from 41 to 100 BB. Counts include size changes that left the payout unchanged.

| Opponent | Small blind changes | Big blind changes | BB per 100 hands |
|---|---:|---:|---:|
| Regular | 9,270 of 27,446 | 0 of 18,162 | +0.016 ± 0.005 |
| Tight | 2,508 of 11,368 | 0 of 7,985 | +0.012 ± 0.004 |

Margins are individual 95% estimates. Settings with the same seed share cards. The interval for tight bots opening to 3 BB at the lowest deep range includes zero. The gains apply to these bots and stack distributions. We sampled whole blinds and apply the same inclusive limits to fractional stacks.

#### Reproduce the blind comparison

Run in Bash from `poker-helper/src-tauri`.

```bash
cargo build --release -p poker_sim --example three_bet_sizes
sim=target/release/examples/three_bet_sizes
for bot in regular nit; do
  for seed in 98 99 100; do
    ranges="41-60 61-80 81-100"
    case "$seed" in
      98) decks=300000 ;;
      99) decks=2000000; ranges=41-100 ;;
      100) decks=1000000 ;;
    esac
    for deep in $ranges; do
      "$sim" "$deep,25-32" "$seed" "$decks" "$bot" --deep-out-of-position --open-bb=2
      "$sim" "$deep,29-38" "$seed" "$decks" "$bot" --deep-out-of-position --open-bb=2.5
      "$sim" "$deep,34-40" "$seed" "$decks" "$bot" --deep-out-of-position --open-bb=3
    done
  done
  "$sim" 41-100,25-40 101 2000000 "$bot" --deep-out-of-position
done
```

### Four-bets from 16 to 40 big blinds

When the preflop chart calls for a 4-bet, the opener uses the minimum legal raise in the two spots below. Six players must have been dealt in. The opener raised to exactly 2.5 BB, nobody called at any point, and only the opener and the 3-bettor remain. Both starting stacks, including chips already committed, must fall within the same row.

| 3-bet to | Both starting stacks | Minimum 4-bet at 5/10 blinds |
|---|---|---|
| 6.25 BB rounded to whole chips | 31 to 40 BB | 63 chips become 101 chips |
| 7.5 BB | 38 to 40 BB | 75 chips become 125 chips |

The legal minimum adds the last full raise increment to the current bet. At 5/10 blinds, raising from 25 to 63 adds 38 chips, so the opener can raise to 101. If the legal minimum would commit more than one third of the opener's stack, the advisor still shoves. For example, at 1/2 blinds an open to 5 and a 3-bet to 13 give a minimum of 21. A 62-chip opener shoves and a 63-chip opener raises to 21.

All other 4-bets keep the 2.3x target and the same all-in cutoff. This includes cold 4-bets, where someone other than the opener raises over the 3-bet. Hand selection and the response to a 5-bet stay the same.

#### Comparing smaller raises with a shove

The `four_bet_sizes` example replays hands where the 2.3x rule would shove and a raise is legal. It keeps both bots' usual hand selection and follows each hand through payout. Only the hero's 4-bet changes. Each deck contributes one paired difference across six hero seats, with zero for unchanged hands. All results below are in BB per 100 hands across all seats. Positive values favor the smaller raise. Margins are individual 95% confidence estimates.

We screened each whole depth from 16 through 40 BB on 100,000 decks per bot with seed 102. The alternatives were the legal minimum and 2x, 2.2x or 2.3x the 3-bet. The capped results keep the one-third rule. Uncapped results allow a larger commitment if the player still has chips behind. All-in calls never count as raises.

On one million fresh decks per setting with seed 103, an opener using the uncapped minimum at 20 BB lost 0.030 ± 0.015 against regular bots and 0.137 ± 0.030 against tight bots. At 25 BB the changes were -0.003 ± 0.031 and -0.078 ± 0.037. At 38 BB the capped minimum gained +0.086 ± 0.050 against regulars and +0.026 ± 0.052 against tight bots. The capped 2x raise gained +0.008 ± 0.030 against regulars. Cold 4-bets at the capped minimum gained +0.009 ± 0.011 against regulars at 38 BB. We kept the original cold 4-bet size.

#### Isolating the 3-bet size

The `--minimum` comparison separates the opening and 3-bet amounts and excludes calls before the 4-bet. The bots choose different sizes, so we also fixed their non-all-in 3-bets over an uncalled 2.5 BB open. The table shows three million decks per setting with seed 107.

| Stacks | 3-bet | Regular | Tight |
|---|---|---:|---:|
| 31 BB | 6.3 BB | +0.061 ± 0.023 | +0.022 ± 0.023 |
| 32 BB | 6.3 BB | +0.072 ± 0.024 | +0.033 ± 0.024 |
| 33 BB | 6.3 BB | +0.084 ± 0.025 | +0.044 ± 0.025 |
| 40 BB | 6.3 BB | +0.166 ± 0.030 | +0.118 ± 0.030 |
| 38 BB | 7.5 BB | +0.073 ± 0.028 | +0.026 ± 0.029 |
| 40 BB | 7.5 BB | +0.096 ± 0.030 | +0.047 ± 0.030 |

At 5/10 blinds, 31 and 38 BB are the first whole depths where the corresponding legal minimum fits within one third of the stack. The controlled runs supported using those cutoffs. The tests sampled whole depths and the advisor also accepts fractional stacks within the inclusive limits.

#### Checking the advisor on fresh deals

With each bot choosing its own sizes, `--current` compares the advisor with the original 2.3x shove rule. On seed 109, two million decks with stacks of 31, 33, 35, 37, 39 and 40 BB in seat order gave +0.021 ± 0.019 against regulars and +0.002 ± 0.009 against tight bots. With stacks of 38, 39, 40, 38, 39 and 40 BB the differences were +0.073 ± 0.028 and +0.007 ± 0.035.

The final check used four million decks per setting with seed 110. At 38 BB the advisor changed 49,376 decisions against regular bots across 24 million hands. Regular bots typically 3-bet to 7.5 BB from the blinds at 38 BB and revert to 9.4 BB at 39 BB. That leaves fewer qualifying hands at 39 BB. Tight bots normally 3-bet a 2.5 BB open to 7.5 BB, so the new rule changes no hands against them below 38 BB.

| Stacks | Regular | Tight |
|---|---:|---:|
| 31 BB | -0.001 ± 0.012 | No changes |
| 32 BB | +0.002 ± 0.013 | No changes |
| 33 BB | +0.005 ± 0.013 | No changes |
| 35 BB | +0.012 ± 0.014 | No changes |
| 37 BB | +0.019 ± 0.015 | No changes |
| 38 BB | +0.064 ± 0.025 | +0.000 ± 0.025 |
| 39 BB | +0.027 ± 0.015 | +0.010 ± 0.025 |
| 40 BB | +0.029 ± 0.016 | +0.020 ± 0.026 |

The clearest gains came against regular bots at the higher depths. The lower depths and tight-bot results are less certain with natural sizing. Runs with the same seed share cards. The intervals do not account for testing multiple settings. These estimates apply to the simulated bots and stakes.

#### Reproduce the 4-bet checks

Run in Bash from `poker-helper/src-tauri`. The opening and 3-bet examples retain the older 2.3x 4-bet for their reference hands.

```bash
cargo build --release -p poker_sim --example four_bet_sizes
sim=target/release/examples/four_bet_sizes
for bot in regular nit; do
  for depth in {16..40}; do "$sim" "$depth" 102 100000 "$bot"; done
  for depth in 20 25 38; do "$sim" "$depth" 103 1000000 "$bot"; done
  for depth in 31 33 35 38 40; do "$sim" "$depth" 105 3000000 "$bot" --minimum; done
  for depth in 31 32 33 40; do "$sim" "$depth" 107 3000000 "$bot" --minimum-vs-2.5x; done
  for depth in 38 40; do "$sim" "$depth" 107 3000000 "$bot" --minimum-vs-3x; done
  for stacks in 31,33,35,37,39,40 38,39,40,38,39,40; do
    "$sim" "$stacks" 109 2000000 "$bot" --current
  done
  for depth in 31 32 33 35 37 38 39 40; do "$sim" "$depth" 110 4000000 "$bot" --current; done
done
```

### Four-bet bluffs from 16 to 40 big blinds

After opening from under the gun or the hijack at a six-handed table, the advisor now folds suited-ace 4-bet bluffs (`A4s` and `A5s`) against a standard 3-bet when both players started the hand with 16 to 40 BB. Nobody may have called before the 4-bet, only the opener and the 3-bettor may remain, and a 4-bet must still be legal. The opener's raise must be 2 BB or 2.5 BB, and the 3-bet must be a standard multiple of that open (3x or 3.75x over 2 BB; 2.5x, 3x or 3.75x over 2.5 BB, rounded to whole chips).

When opening `A4s` or `A5s` from early position at 16 to 40 BB, the opening plan sets `if_reraised` to fold if every remaining active opponent is also within 16 to 40 BB. If active opponents span both sides of the stack range, the plan leaves `if_reraised` unset until the 3-bettor is known.

Late-position openers (cutoff, button and small blind) keep the chart's 4-bet bluffs (`A5s`, `A4s` and `A3s`). Hands facing an all-in 3-bet, hands with callers, shorter tables and value 4-bets stay unchanged.

#### Comparing folds and calls with chart 4-bet bluffs

The `four_bet_bluffs` example replays six-max hands where the opener holds `A5s`, `A4s` or `A3s`, no player called preflop, a 4-bet is legal, and the preflop chart calls for a 4-bet. The baseline uses the chart 4-bet (including the minimum 4-bet rule above). Each qualifying hand is replayed with a fold and with a call, keeping both bots' usual decisions elsewhere. All values below are in BB per 100 hands across all six seats on two million decks per setting with seed 115. Positive values favor folding over 4-betting. Margins are individual 95% confidence estimates.

| Stacks | Early fold (Regular) | Early call vs fold (Regular) | Late fold (Regular) | Early fold (Tight) |
|---|---:|---:|---:|---:|
| 16 BB | No bluffs | No bluffs | No bluffs | +0.043 ± 0.010 |
| 18 BB | +0.015 ± 0.007 | -0.002 ± 0.004 | -0.007 ± 0.005 | +0.060 ± 0.012 |
| 20 BB | +0.019 ± 0.008 | -0.003 ± 0.004 | -0.005 ± 0.006 | +0.070 ± 0.013 |
| 23 BB | +0.066 ± 0.014 | -0.026 ± 0.008 | -0.079 ± 0.015 | +0.085 ± 0.015 |
| 25 BB | +0.079 ± 0.016 | -0.017 ± 0.008 | -0.049 ± 0.016 | +0.095 ± 0.016 |
| 29 BB | +0.090 ± 0.018 | -0.020 ± 0.009 | -0.082 ± 0.019 | +0.109 ± 0.019 |
| 31 BB | +0.086 ± 0.015 | -0.019 ± 0.009 | -0.079 ± 0.019 | +0.119 ± 0.020 |
| 35 BB | +0.099 ± 0.017 | -0.019 ± 0.010 | -0.064 ± 0.021 | +0.139 ± 0.023 |
| 38 BB | +0.075 ± 0.008 | -0.018 ± 0.010 | -0.099 ± 0.014 | +0.134 ± 0.007 |
| 40 BB | +0.112 ± 0.020 | -0.028 ± 0.011 | -0.070 ± 0.024 | +0.134 ± 0.007 |
| 16,20,25,29,34,40 BB | +0.037 ± 0.011 | -0.008 ± 0.006 | -0.051 ± 0.013 | +0.073 ± 0.014 |
| 38,39,40,38,39,40 BB | +0.091 ± 0.015 | -0.022 ± 0.011 | -0.091 ± 0.019 | +0.134 ± 0.007 |

At 16 BB, regular bots shove their 3-bets over an open, leaving no legal 4-bet. Against tight bots, early folds gained at every depth from 16 to 40 BB, while calling and folding stayed within margin of each other (-0.004 to +0.005 BB per 100 hands). Against regular bots, early folds beat both 4-betting and calling across 23 to 40 BB, and held on both uneven-stack layouts. Late-position folds lost against regular bots at every depth where bluffs occurred, so late-position 4-bet bluffs remain unchanged. Runs with the same seed share cards, and the margins do not adjust for testing multiple settings.

#### Reproduce the 4-bet bluff checks

Run in Bash from `poker-helper/src-tauri`. The opening, 3-bet and 4-bet sizing examples keep the preflop chart's 4-bet bluffs in their reference hands so their earlier baselines remain reproducible.

```bash
cargo build --release -p poker_sim --example four_bet_bluffs
sim=target/release/examples/four_bet_bluffs
for bot in regular nit; do
  for depth in 16 18 20 23 25 29 31 35 38 40 16,20,25,29,34,40 38,39,40,38,39,40; do
    "$sim" "$depth" 115 2000000 "$bot"
  done
done
```

### Facing 3-bets with calling hands from 16 to 40 big blinds

After opening from under the gun or the hijack at a six-handed table, the advisor now folds `KJs`, `QJs`, `JTs` and `T9s` against a standard out-of-position 3-bet from the small blind or big blind when both players started the hand with 16 to 40 BB. Nobody may have called preflop, only the opener and the 3-bettor may remain, and a 4-bet must still be legal. The opener's raise must be 2 BB or 2.5 BB, and the 3-bet must be a standard multiple of that open (3x or 3.75x over 2 BB; 2.5x, 3x or 3.75x over 2.5 BB, rounded to whole chips).

All other calling hands stay unchanged, including pocket pairs (`JJ` through `55`), `KQs`, `AQs`, `AJs`, `ATs`, `AQo`, and every late-position call.

#### Screening calling hands against folds and 4-bets

The `vs_three_bet_calls` example replays six-max hands where the preflop chart calls a 3-bet with no prior callers and a legal 4-bet remaining. Each qualifying hand is compared against folding and against 4-betting.

On one million decks per setting with seed 120 at 25, 29 and 38 BB:
- Turning calling hands into 4-bets lost heavily against tight bots (-2.000 to -2.785 BB per 100 hands overall; every hand group lost).
- Folding pocket pairs (`JJ` through `55`) gained against tight bots but lost against regular bots (-0.105 to -0.176 for `99-77` and -0.043 to -0.056 for `66-55` against regulars).
- Folding late-position calls lost against regular bots (-0.281 to -0.368 in position and -0.045 to -0.152 out of position).
- Only early-position openers facing an out-of-position 3-bet (`Early IP`) showed cross-opponent fold gains, concentrated in suited non-ace broadways and `T9s`.

#### Checking early-position suited folds on fresh deals

Using `--early-ip` on four million fresh decks per setting with seed 122, folding `KJs`, `QJs`, `JTs` and `T9s` from under the gun or the hijack against an out-of-position 3-bet gained against regular bots at every tested depth and stayed non-negative against tight bots. Adding `AJs`, `ATs`, `KQs` or `AQo` slightly hurt against tight bots at 35 and 40 BB (-0.003 to -0.004), so those hands remain calls. All values below are in BB per 100 hands across all six seats, with individual 95% confidence margins.

| Stacks | Regular (Fold vs call) | Tight (Fold vs call) |
|---|---:|---:|
| 16 BB | No legal 4-bet | +0.009 ± 0.006 |
| 20 BB | No legal 4-bet | +0.006 ± 0.004 |
| 23 BB | +0.031 ± 0.007 | +0.004 ± 0.005 |
| 25 BB | +0.014 ± 0.007 | +0.003 ± 0.005 |
| 29 BB | +0.021 ± 0.008 | +0.006 ± 0.007 |
| 35 BB | +0.015 ± 0.009 | +0.001 ± 0.007 |
| 40 BB | +0.036 ± 0.011 | -0.000 ± 0.008 |
| 16,20,25,29,34,40 BB | +0.015 ± 0.005 | +0.004 ± 0.006 |

At 16 and 20 BB, regular bots shove their out-of-position 3-bets over early opens, leaving no legal 4-bet. Gains against regular bots are largest at 23 and 40 BB, where regular bots use a 3.75x out-of-position 3-bet. Runs with the same seed share cards, and the margins do not adjust for testing multiple settings.

#### Reproduce the 3-bet call checks

Run in Bash from `poker-helper/src-tauri`.

```bash
cargo build --release -p poker_sim --example vs_three_bet_calls
sim=target/release/examples/vs_three_bet_calls
for bot in regular nit; do
  for depth in 25 29 38; do "$sim" "$depth" 120 1000000 "$bot"; done
  for depth in 16 20 23 25 29 35 40 16,20,25,29,34,40; do
    "$sim" "$depth" 122 4000000 "$bot" --early-ip
  done
done
```

### Three-bet bluffs from the blinds against early opens

At a six-handed table with 16 to 40 BB effective stacks, when the small blind or big blind faces an uncalled 2 to 3 BB open from under the gun or the hijack with `A5s` or `A4s`, the advisor now calls instead of shoving if the planned 3-bet would commit the stack (more than one third of the hero's starting stack, or all-in after clamping).

Non-all-in 3-bets, value hands, 3-bets against late-position opens (`CO`, `BTN`, `SB`), squeezes, and shorter tables stay unchanged.

#### Comparing calls and folds with 3-bet bluff shoves

The `vs_open_bluffs` example replays six-max hands where the preflop chart 3-bets a suited wheel ace (`A5s-A2s`) against an uncalled open, comparing the 3-bet baseline against folding and against calling.

On 500,000 decks per setting with seed 130 at 16, 20, 25, 29 and 38 BB, 3-betting suited wheel aces in position and against late-position opens still beat both calling and folding against regular bots. Only out-of-position blind 3-bets against early-position opens (`UTG` and `HJ`) lost when the 3-bet committed the stack and became a shove.

Using `--early-blinds` on two million fresh decks per setting with seed 131, calling instead of shoving from the blinds against an early-position open beat shoving at every depth where shoves occurred against both bots, and beat folding at every tested depth. Non-all-in 3-bets from the big blind showed no consistent gain against regular bots (-0.003 to +0.009) and remain 3-bets. All values below are in BB per 100 hands across all six seats, with individual 95% confidence margins.

| Stacks | Regular (Call vs shove) | Regular (Call vs fold) | Tight (Call vs shove) | Tight (Call vs fold) |
|---|---:|---:|---:|---:|
| 16 BB | +0.015 ± 0.012 | +0.029 ± 0.009 | +0.046 ± 0.010 | +0.007 ± 0.005 |
| 18 BB | +0.036 ± 0.013 | +0.030 ± 0.008 | +0.059 ± 0.012 | +0.008 ± 0.006 |
| 20 BB | +0.047 ± 0.015 | +0.031 ± 0.008 | +0.075 ± 0.013 | +0.012 ± 0.007 |
| 22 BB | +0.044 ± 0.016 | +0.027 ± 0.009 | +0.089 ± 0.014 | +0.014 ± 0.008 |
| 24 BB | No shoves | No shoves | +0.102 ± 0.015 | +0.015 ± 0.008 |
| 25 BB | No shoves | No shoves | +0.108 ± 0.016 | +0.015 ± 0.008 |
| 28 BB | +0.078 ± 0.021 | +0.030 ± 0.011 | +0.129 ± 0.018 | +0.018 ± 0.009 |
| 29 BB | No shoves | No shoves | +0.136 ± 0.018 | +0.019 ± 0.009 |
| 33 BB | No shoves | No shoves | +0.152 ± 0.021 | +0.011 ± 0.008 |
| 16,20,25,29,34,40 BB | +0.024 ± 0.011 | +0.015 ± 0.006 | +0.057 ± 0.011 | +0.010 ± 0.006 |

At 24, 25, 29 and 33 BB, regular bots either open to 2 BB or face a 3x out-of-position 3-bet that fits under one third of the stack, so no blind shove occurs. At 28 BB, regular bots open to 2.5 BB and the 3.75x out-of-position 3-bet commits more than one third of the stack. Tight bots open to 3 BB, so blind 3-bets shove through 33 BB. Runs with the same seed share cards, and the margins do not adjust for testing multiple settings.

#### Reproduce the 3-bet bluff checks

Run in Bash from `poker-helper/src-tauri`.

```bash
cargo build --release -p poker_sim --example vs_open_bluffs
sim=target/release/examples/vs_open_bluffs
for bot in regular nit; do
  for depth in 16 20 25 29 38; do "$sim" "$depth" 130 500000 "$bot"; done
  for depth in 16 18 20 22 24 25 28 29 33 34 38 40 16,20,25,29,34,40; do
    "$sim" "$depth" 131 2000000 "$bot" --early-blinds
  done
done
```

### Speculative flat-calls facing an open from 16 to 40 big blinds

We kept the advisor's flat-calling ranges unchanged for small pairs (`22-66`), suited connectors (`T9s-54s`) and suited gappers (`J9s-43s`) at 16 to 40 BB.

The `vs_open_calls` example replays six-max hands where the preflop chart calls an uncalled open with one of those speculative hands, comparing the call baseline against folding and against 3-betting.

On 300,000 decks per setting with seed 140 at 16, 20, 25, 29 and 38 BB:
- Folding in the big blind lost heavily against both bots (-0.510 to -0.880 BB per 100 hands against regular bots, -0.208 to -0.512 against tight bots) across every hand bucket.
- Folding in the small blind lost against both bots (-0.072 to -0.129 against regulars, -0.018 to -0.031 against tight bots).
- Folding in-position small pairs (`22-66`) and suited gappers lost against both bots (-0.046 to -0.203 for pairs against regulars).
- Turning speculative calls into 3-bets lost heavily against tight bots at every depth (-0.245 to -1.747 BB per 100 hands).

Only in-position `T9s-98s` showed positive point estimates for folding on seed 140 (all within noise). Checking `--ip-connectors` on one million fresh decks per setting with seed 141 reversed that estimate: folding in-position `T9s-98s` lost at every tested depth against both bots (-0.029 to -0.079 against regulars and -0.017 to -0.054 against tight bots), and 3-betting lost -0.052 to -0.176 against tight bots.

#### Reproduce the speculative flat-call checks

Run in Bash from `poker-helper/src-tauri`.

```bash
cargo build --release -p poker_sim --example vs_open_calls
sim=target/release/examples/vs_open_calls
for bot in regular nit; do
  for depth in 16 20 25 29 38; do "$sim" "$depth" 140 300000 "$bot"; done
  for depth in 16 20 25 29 38; do "$sim" "$depth" 141 1000000 "$bot" --ip-connectors; done
done
```

### Postflop stack-commitment threshold

Previously, any postflop bet or raise above 40% of the hero's remaining stack at the start of the street (`total * 5 > stack * 2`) was converted into an all-in shove in `advisor::commits_the_stack`. At 16 to 40 BB, that forced many flop raises and turn bets into all-in shoves before the EV evaluator could compare them with smaller non-all-in sizes.

We raised the postflop commitment threshold from 40% to 75% (`total * 4 > stack * 3`). Preflop remains unchanged at one third of the stack (`total * 3 > stack`), and the postflop EV evaluator still includes all-in as an explicit candidate whenever the remaining stack is within 1.5x pot on the flop/turn or 2.0x pot on the river.

#### Screening forced postflop shoves

The `postflop_shoves` example replays six-max hands where the advisor shoves postflop when a smaller legal bet (50% pot) or raise (3x) would leave chips behind. On 50,000 decks per setting with seed 151 against the previous 40% threshold, replacing forced shoves with smaller sizes gained:
- Against regular bots: +1.220 ± 0.293 BB per 100 hands at 20 BB (+0.873 ± 0.219 on flop raises, +0.343 ± 0.174 on turn bets) and +1.746 ± 0.502 at 29 BB (+1.471 ± 0.336 on flop raises, +0.491 ± 0.283 on turn bets).
- Against tight bots: +0.454 ± 0.364 at 20 BB, +1.502 ± 0.542 at 29 BB (+1.338 ± 0.449 on turn bets), and +4.397 ± 0.781 at 38 BB (+3.168 ± 0.639 on turn bets, +1.082 ± 0.415 on flop bets).

#### Full six-max benchmark comparison

Comparing the 40% and 75% postflop thresholds on the same 20,000 six-max deals (120,000 hands per setting, seed 150) improved winrate across every tested depth and both opponent types:

| Stacks | Bot | 40% threshold | 75% threshold | Change |
|---|---|---:|---:|---:|
| 20 BB | Regular | +7.1 ± 1.0 | +8.2 ± 1.0 | +1.1 |
| 29 BB | Regular | +10.9 ± 1.4 | +12.7 ± 1.5 | +1.8 |
| 38 BB | Regular | +15.7 ± 1.9 | +16.6 ± 1.9 | +0.9 |
| 100 BB | Regular | +30.9 ± 3.5 | +31.4 ± 3.6 | +0.5 |
| 20 BB | Tight | +16.8 ± 1.3 | +17.2 ± 1.3 | +0.4 |
| 29 BB | Tight | +17.3 ± 1.6 | +17.6 ± 1.6 | +0.3 |
| 38 BB | Tight | +17.7 ± 1.7 | +20.2 ± 2.0 | +2.5 |
| 100 BB | Tight | +30.2 ± 4.3 | +30.4 ± 4.3 | +0.2 |

#### Reproduce the postflop commitment checks

Run in Bash from `poker-helper/src-tauri`.

```bash
cargo build --release -p poker_sim --example postflop_shoves
for bot in regular nit; do
  for depth in 20 29 38; do
    target/release/examples/postflop_shoves "$depth" 151 50000 "$bot"
  done
  for depth in 20 29 38 100; do
    cargo run --release -p poker_sim -- --stack-bb "$depth" --bot "$bot" --deals 20000 --seed 150
  done
done
```

### Postflop bet-size candidates and flop/turn all-in cap

In `postflop/decision.rs`, we added one smaller bet candidate to each street that lacked one and lowered the explicit flop/turn all-in pot multiple from 1.5x pot to 1.0x pot (keeping 2.0x pot on the river):

- Dry flop bet sizes: `[0.25, 0.33, 0.5, 0.75]` (added 0.25x pot).
- Wet flop bet sizes: `[0.33, 0.5, 0.75, 1.0]` (added 0.33x pot).
- Turn bet sizes: `[0.33, 0.5, 0.75, 1.0]` (unchanged).
- River bet sizes: `[0.33, 0.5, 0.75, 1.25]` (added 0.33x pot).
- Flop and turn explicit all-in candidate cap: `ALL_IN_MAX_POT_MULTIPLE = 1.0` (down from `1.5`).

On the same 20,000 six-max deals (120,000 hands per setting, seed 150), adding the smaller bet sizes improved all eight configurations over the 75% commitment baseline (+0.2 to +0.6 BB per 100 hands against regular bots, +0.1 to +0.3 against tight bots). Lowering `ALL_IN_MAX_POT_MULTIPLE` from 1.5 to 1.0 added further gains at 20 to 38 BB (+0.1 to +0.3 against regulars, +0.4 at 29 BB and +0.8 at 38 BB against tight bots).

| Stacks | Bot | 75% baseline (seed 150) | +Smaller sizes (seed 150) | +1.0x all-in cap (seed 150) | Fresh check (seed 160) |
|---|---|---:|---:|---:|---:|
| 20 BB | Regular | +8.2 ± 1.0 | +8.4 ± 1.0 | +8.5 ± 1.0 | +8.7 ± 1.1 |
| 29 BB | Regular | +12.7 ± 1.5 | +13.1 ± 1.5 | +13.4 ± 1.5 | +13.3 ± 1.5 |
| 38 BB | Regular | +16.6 ± 1.9 | +16.9 ± 1.9 | +17.1 ± 1.9 | +17.6 ± 1.9 |
| 100 BB | Regular | +31.4 ± 3.6 | +32.0 ± 3.6 | +31.9 ± 3.6 | +34.0 ± 3.8 |
| 16,20,25,29,34,40 BB | Regular | | | | +10.0 ± 1.2 |
| 20 BB | Tight | +17.2 ± 1.3 | +17.3 ± 1.3 | +17.2 ± 1.3 | +17.6 ± 1.3 |
| 29 BB | Tight | +17.6 ± 1.6 | +17.8 ± 1.6 | +18.2 ± 1.7 | +18.2 ± 1.7 |
| 38 BB | Tight | +20.2 ± 2.0 | +20.5 ± 2.0 | +21.3 ± 2.0 | +21.6 ± 2.1 |
| 100 BB | Tight | +30.4 ± 4.3 | +30.7 ± 4.3 | +30.7 ± 4.3 | +30.9 ± 4.5 |
| 16,20,25,29,34,40 BB | Tight | | | | +17.7 ± 1.4 |

#### Reproduce the postflop sizing checks

Run in Bash from `poker-helper/src-tauri`.

```bash
for bot in regular nit; do
  for depth in 20 29 38 100 16,20,25,29,34,40; do
    cargo run --release -p poker_sim -- --stack-bb "$depth" --bot "$bot" --deals 20000 --seed 160
  done
done
```

#### Postflop checks kept unchanged

On the same 20,000 six-max deals (seed 160 across 20, 29, 38, 100 and `16,20,25,29,34,40` BB against both bots), we also tested two further postflop changes and kept both unchanged:

- **Multiple raise sizes (`[2.0x, 2.5x, 3.0x]` instead of `3.0x`):** No consistent gain (+0.1 to -0.1 against regulars, -0.1 to -0.6 against tight bots).
- **Higher out-of-position realization (`0.92` instead of `0.85`):** Lost against tight bots at every depth (-0.1 to -0.3) and split against regulars (-0.2 to +0.8).

### Heads-up opening and 3-bet sizing from 16 to 40 big blinds

In heads-up play (`dealt_in == 2`), the advisor now applies two stack-depth sizing rules:
- **Button open:** Open to 2.0 BB instead of 2.5 BB when the effective stack is 16 to 34 BB inclusive. Above 34 BB (including 100 BB), keep 2.5 BB.
- **Big blind 3-bet:** Reuse the out-of-position 3.0x multiplier (25 to 32 BB over 2 BB, 29 to 38 BB over 2.5 BB, 34 to 40 BB over 3 BB), preserving any all-in shove that the default 3.75x size would trigger.

#### Screening and fresh-seed verification

The `heads_up_sizes` example compares alternative button opens and big blind 3-bet multipliers on paired heads-up deals.

On 20,000 deals per setting (40,000 hands, seed 171):
- Opening to 2.0 BB gained +1.240 ± 0.656 (20 BB), +1.157 ± 0.955 (29 BB) and +0.957 ± 1.134 (38 BB) against regular bots, and +0.687 to +0.740 against tight bots, while losing at 100 BB (-0.641 against regulars, -0.190 against tight bots). Opening to 3.0 BB lost at 20 to 38 BB against both bots.
- 3-betting to 3.0x gained +0.353 ± 0.409 (29 BB) and +0.640 ± 0.663 (38 BB) against regulars, and +1.131 ± 1.017 (29 BB) and +0.493 ± 0.444 (38 BB) against tight bots.

Using `--verify` on 30,000 fresh deals per setting (60,000 hands, seed 172, preserving existing shoves):

| Stacks | Regular (2.0 BB open) | Tight (2.0 BB open) | Regular (3.0x 3-bet) | Tight (3.0x 3-bet) |
|---|---:|---:|---:|---:|
| 16 BB | +1.112 ± 0.388 | +0.429 ± 0.238 | Shoves | Shoves |
| 20 BB | +1.250 ± 0.521 | +0.762 ± 0.481 | Shoves | Shoves |
| 25 BB | +0.892 ± 1.295 | +0.435 ± 0.481 | Shoves | Shoves |
| 29 BB | +0.807 ± 0.697 | +0.568 ± 0.257 | +0.236 ± 0.364 | Shoves |
| 34 BB | +0.782 ± 0.774 | +0.551 ± 0.250 | +0.204 ± 0.396 | +0.355 ± 0.313 |
| 38 BB | -0.006 ± 0.731 | +0.553 ± 0.264 | +0.184 ± 0.359 | +0.471 ± 0.344 |
| 40 BB | -0.089 ± 0.840 | +0.505 ± 0.283 | +0.100 ± 0.391 | +0.473 ± 0.365 |

Against regular bots, the 2.0 BB open gain held through 34 BB and flattened at 38 and 40 BB, so the heads-up minimum open stops at 34 BB.

#### Reproduce the heads-up sizing checks

Run in Bash from `poker-helper/src-tauri`.

```bash
cargo build --release -p poker_sim --example heads_up_sizes
sim=target/release/examples/heads_up_sizes
for bot in regular nit; do
  for depth in 20 29 38 100; do "$sim" "$depth" 171 20000 "$bot"; done
  for depth in 16 20 25 29 34 38 40; do "$sim" "$depth" 172 30000 "$bot" --verify; done
done
```
