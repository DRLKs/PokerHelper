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
| Open | 2.5 bb (small blind 3 bb), plus 1 bb per limper |
| 3-bet in position | 3 x the open |
| 3-bet out of position | 3.5 to 4 x the open |
| Squeeze | 3-bet size plus 1 open per caller |
| 4-bet | 2.2 to 2.5 x the 3-bet; all-in when that commits more than a third of the stack |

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

- Preflop charts cover 100 big blind play and stacks of 15 big blinds or less (push/fold). Stacks from 16 to 40 big blinds use the 100 big blind charts, and any raise that would commit more than a third of the stack becomes all-in. Dedicated 40 and 20 big blind charts are still to do.
- Calling a short-stack all-in is decided by equity against the pusher's estimated range, not by a chart.
- The precomputed 169 x 169 preflop equity table was not built: Monte Carlo against ranges takes under 1 ms preflop, well inside the budget.
- Straddles are not modelled.
- The tracker records only the last action of a player who acts twice between two frames, and records checks only when the street ends.

Phase 4 (module `postflop`) works as planned, with these choices and gaps:

- Opponent ranges start from the preflop chart that matches each player's last preflop action (opening, calling, 3-betting, limping and so on). After the flop, a call keeps the strongest 55% of the range by made hand, a bet 45% and a raise 25%, plus every combo with 8 or more outs. Checks do not narrow the range. These shares are starting values for phase 7.
- When the hero bets or raises, each opponent continues with `1 - r` of its range, where `r` is the equity it needs to call. That is always more than the minimum defence frequency, so pure bluffs never show a profit and only hands with equity or draws bet. This suits the loose players of home and play-money games; balanced bluffing waits for phase 7 tuning.
- In a multiway pot the hero's equity when called is measured against everyone who could continue, which makes betting less attractive with several players, as the plan intends.
- Equity realization is 1.0 on the river and when the hero acts last, and 0.85 out of position. The suited and offsuit distinction from section 4 is not applied after the flop.
- Bet sizes depend on the street and texture: 33%, 50% and 75% of the pot on a dry flop, 50% and 75% on a wet one, up to pot on the turn and 125% on the river. All-in is a candidate only when it is at most 1.5 times the pot (2 times on the river). Facing a bet, the only raise size besides all-in is 3 times the bet.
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

- `Advice` now carries `response_plan`, `ev_by_action` and `confidence`. The response plan exists after the flop when the hero checks with an opponent still to act (bets of 33%, 50%, 75% and 100% of the pot and all-in) or bets or raises with chips behind (raises to 2.5, 3 and 4 times and all-in). It gives `fold_above`, the largest bet or raise-to the hero can still call, and a one-line summary such as `Fold if they bet more than 40 (20.0 BB).` After a check, opponents who act later are assumed to bet with their betting range.
- `ev_by_action` lists fold, check or call and every bet or raise size the engine compared, best first, in chips. Preflop it is empty because the charts decide.
- `confidence` is high, medium or low. It drops to medium with three or more players in the pot, and to low when an opponent reached the flop with no recorded preflop action or when the chips on the table stopped adding up between two frames of the same hand.
- `session::AdvisorSession` holds the hand tracker, the opponent book and who sits in each seat. Each frame returns the advice, the history and each opponent's profile, and records the previous hand when a new one starts.
- The Tauri commands are `observe_table`, `opponent_population`, `set_opponent_population` and `reset_opponents`. The opponent stats are saved to `opponents.json` in the app data directory after each hand; a file that cannot be parsed is renamed to `opponents.json.unreadable`.

The second pull request, for the UI, is done:

- The app opens on an Advisor tab; the equity calculator is the second tab. Both stay mounted, so switching tabs keeps the table being entered.
- The manual table editor has six seats, each with a name, a status (playing, folded, all-in, sitting out, empty), a stack and the bet in front of the player, plus toggles for the dealer and the hero. Blinds, ante, the pot from earlier streets, the hero's cards and the board are entered above the seats.
- Each press of Get advice sends one frame to `observe_table`, so half-typed values never reach the hand tracker. When the table changes after a frame, the advice is marked as out of date.
- New hand clears the cards, bets and pot, moves the button to the next player, posts antes and blinds (the button posts the small blind heads-up) and sits out players with no chips. Next street moves the bets into the pot.
- The advice screen shows the instruction in a colour per action, the reason, a notice when confidence is medium or low with each issue in words, the response plan (or the answer to a raise preflop), a collapsible list of the EV of each compared action, and the actions recorded this hand.
- Each opponent seat shows the player type, hands seen, VPIP and PFR. A small panel picks the population for unknown players and resets the opponent stats after a confirmation.
- The replay of past hands is still to do.

Phase 7 (crate `poker_sim`) has the simulator and the bot pool. Tuning is left for later pull requests, each with numbers from before and after.

- `game::play_hand` plays one hand of No-Limit Hold'em: antes, blinds (the button posts the small blind heads-up), betting rounds checked against `math::legal_actions`, and showdown with side pots. The odd chips of a split go to the first winners clockwise from the button. A bot that picks an illegal action, or a payout that does not add up, ends the match with an error.
- Bots: `random`, `calling-station`, `nit` (about one hand in eight, bets only two pair or better), `maniac` (raises 70% of hands preflop, bets the pot 70% of the time after the flop), `old-engine` (`make_decision`: all-in above 50% equity against random hands, otherwise check or fold), `engine` (`advise` without reads) and `engine-reads` (learns an `OpponentBook` during the match and calls `advise_with_reads`).
- A match puts the hero in one seat and copies of one bot in the others, at six-max or heads-up, with 100 big blind stacks reset every hand and no rake. Duplicate dealing plays every deck once per seat with the players rotated, so each player gets every seat's cards. The result is the hero's bb/100 with a 95% confidence interval, using each deck's total over the rotations as one sample.
- Decks are split into shards, each with its own bots, played in parallel. The same seed and shard count deal the same cards and give the bots the same random choices on any number of threads. The simulator seeds each engine bot's Monte Carlo with a hash of the table it sees, so a match gives the same result on every run and with any number of threads. The app keeps a seed from the system.
- `cargo run --release -p poker_sim -- --bot all --deals 10000` runs the baseline below in about 10 minutes on a 12-thread desktop; `--help` lists the options. `--threads` defaults to half the CPU cores and also limits the engine's own simulations. `cargo test -p poker_sim` runs short seeded matches and checks the rules and chip conservation, and CI runs it.

The simulator found two bugs in `poker_agent`, both fixed in the same pull request:

- In multiway pots the estimated ranges can be impossible to deal together, for example two callers of a 3-bet that both hold only queens while the hero holds a queen. The advice then failed with "the opponent ranges cannot be dealt together". `range::equity_vs_ranges_or_wider` now retries with a weight of 0.001 on every combo, and the preflop and postflop engines use it.
- `preflop_strength_order` computed its ranking with rayon inside a `LazyLock`. When the first call came from outside the rayon pool while every worker waited for the ranking, the program deadlocked. The ranking is now computed on the calling thread, with the same seeds and result.

Baseline, engine as hero at six-max with seed 1 and 10,000 deals per bot (60,000 hands each):

| Opponent | Hands | bb/100 (95% CI) |
|---|---|---|
| random | 60,000 | +209.2 ± 23.5 |
| calling station | 60,000 | +1807.5 ± 69.5 |
| nit | 60,000 | +29.9 ± 5.6 |
| maniac | 60,000 | +237.6 ± 38.1 |
| old engine | 60,000 | +47.1 ± 20.2 |
| engine | 60,000 | 0.0 ± 0.0 |
| engine with reads | 60,000 | -13.5 ± 3.4 |

The engine beats every exploitable bot and the old engine, with intervals clear of zero, which meets the phase 7 targets. The mirror match is exactly even, as duplicate dealing should make it. The engine with reads beats the engine without them by 13.5 bb/100, so the opponent model from phase 5 earns its keep.

The first tuning pass swept the phase 4 starting values one at a time against the random bot, the nit, the maniac and the old engine, at 10,000 deals with seed 1. The goal was to keep every matchup clearly positive and then raise the average. The values tried:

| Value | Current | Tried |
|---|---|---|
| Share of the range kept on a call | 0.55 | 0.35, 0.45, 0.65, 0.75 |
| Share kept on a bet | 0.45 | 0.25, 0.35, 0.55, 0.65 |
| Share kept on a raise | 0.25 | 0.10, 0.18, 0.35, 0.45 |
| Realization out of position | 0.85 | 0.70, 0.78, 0.92, 1.00 |
| Blend from calling by price (1) to minimum defence frequency (0) when the hero bets | 1.0 | 0.0, 0.25, 0.5, 0.75 |

No value beat the current one, so all of them stay:

- Against the nit every value landed between +26.7 and +32.0 bb/100, inside the ±5.6 interval of the baseline. Against the old engine all stayed between +46.5 and +53.2, and against the maniac between +236.2 and +239.3, because those hands are settled preflop or all-in where these values do not apply.
- Against the random bot results moved between +180 and +237 with no trend across the values of a knob, which is the noise of one changed decision changing every later hand.
- Moving away from calling by price towards minimum defence frequency only lowered results, down to +122.9 average at 0.0 against +131.7.
- Keeping 45% of the range on a raise instead of 25% gained about 20 bb/100 against the random bot on seed 1 and again on seed 2, and nothing elsewhere. The random bot raises with any hand, so this only rewards treating raises as weak, which is wrong against people.

These values only matter against opponents who play sensible postflop ranges, and the bot pool has none: its bots either ignore the board or decide preflop. Tuning them needs a bot that plays like a regular, with ranges that narrow on each street, before another sweep is worth running. Bet sizes, all-in thresholds, the implied odds share and the re-raise threshold were not swept.
