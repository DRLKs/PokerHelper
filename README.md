# PokerHelper

PokerHelper is an in-development Texas Hold'em decision-support desktop application. It estimates hand equity from the current table state and compares that equity with the price of a call.

> Development status: the project is not ready for production use and no installer is currently provided.

## Current capabilities

The user can enter:

- Two hole cards.
- Up to five community cards.
- The number of opponents remaining in the hand.
- The current pot size.
- The amount required to call.

The application calculates estimated equity and, when betting information is available, presents the required equity and a simple call-or-fold indication.

Enter a hand manually or [review a saved PokerStars screenshot](poker-helper/computer_vision/README.md#import-a-screenshot-in-the-desktop-app) in a desktop development build. Screenshot review supports four six-seat examples and requires a local Python environment.

## Replay a hand

Press **Get advice** in the Advisor tab to record a step. Open **Replay**, choose a hand and use **Previous** and **Next** to review the table, actions and advice at each step. After the flop, the panel shows the expected value of each action the advisor compared. Preflop advice comes from charts.

Replay saves the last 20 hands, including the current hand, in `replay.json` in the app’s local data directory. Reopen the app and select **Replay** to review them. The first new observation starts a separate hand. Reviewing saved hands leaves the live table and opponent stats untouched.

The file contains cards and any player names you entered in plain text. To clear saved hands, close the app and remove `replay.json`. See [saved hand replay](./docs/STRATEGY_PLAN.md#saved-hand-replay) for file locations and recovery.

## How well the engine plays

The `poker_sim` crate measures the decision engine by playing it against bots for tens of thousands of hands. Every deck is dealt once per seat with the players rotated, so each player gets every seat's cards and luck largely cancels out. Results are big blinds won per 100 hands (bb/100) with a 95% confidence interval, at six-max with 100 big blind stacks and no rake.

The second tuning pass raised the share of hands the engine keeps in an opponent's range after a postflop call from 55% to 75%. Against five regulars, the change gained **3.58 ± 1.22 bb/100** across two fresh seeds (120,000 hands per setting). The [strategy plan](./docs/STRATEGY_PLAN.md#second-tuning-pass-against-the-regular) lists all 20 variants and the regression checks.

The [third tuning pass](./docs/STRATEGY_PLAN.md#third-tuning-pass-on-flop-and-turn-sizes) added a pot-sized bet on wet flops and a 33% bet on turns. Together they gained **1.53 ± 0.90 bb/100** against five regulars on seeds 4 and 5.

The [river sizing sweep](./docs/STRATEGY_PLAN.md#fourth-tuning-pass-on-river-bet-sizes) tested 12 alternatives. None of the six checked on fresh seeds showed a clear gain against regulars, so the engine keeps 50%, 75% and 125% of the pot. Against the calling station, 33%, 75% and 150% gained **23.70 ± 11.47 bb/100** on fresh seeds.

The [postflop all-in sweep](./docs/STRATEGY_PLAN.md#fifth-tuning-pass-on-postflop-all-ins) raised the threshold for automatically going all-in from one third to 40% of the stack at the start of the street. Preflop stays at one third. The change gained **0.95 ± 0.64 bb/100** against regulars on an independent 240,000-hand run. That version earned **+33.50 ± 5.30 bb/100** over 60,000 hands on seed 1.

The [implied-odds sweep](./docs/STRATEGY_PLAN.md#sixth-tuning-pass-on-implied-odds) tested 12 alternatives on 360,000 fresh hands each against regulars. None showed a clear gain. The engine still requires at least four outs and limits the extra chips it needs to win later to 25% of the remaining effective stack.

The [re-raise study](./docs/STRATEGY_PLAN.md#seventh-tuning-pass-on-planned-re-raises) tested a 50% realized equity threshold against one opponent’s raises on the flop and turn. Agreement with the engine rose from **92.16% to 93.69%** over 40,865 replies on fresh decks.

With one opponent left, [response plans and fold limits](./docs/STRATEGY_PLAN.md#eighth-pass-on-implied-odds-in-response-plans) now account for implied odds on the flop and turn. Agreement with the engine rose from **93.93% to 97.59%** across 41,472 fresh replies. All 476,393 actions in the original hands stayed the same.

The advisor [compares expected values for each legal size](./docs/STRATEGY_PLAN.md#ninth-pass-on-two-player-response-plans) with one opponent left. It matched the engine on all **42,422 fresh replies**. Follow the listed response for an exact size. When the general rule has exceptions, the [summary](./docs/STRATEGY_PLAN.md#tenth-pass-on-two-player-summaries) now applies it only to unlisted sizes.

For [unlisted sizes](./docs/STRATEGY_PLAN.md#eleventh-pass-on-unlisted-bets-and-raises), the summary matched the engine on whether to fold in **98.67%** of 100,573 samples. The distinction between calling and raising was less reliable. Where the summary said to call any unlisted size, the engine raised in **79.37%** of samples. These rates give each sampled size equal weight.

In a [follow-up experiment](./docs/STRATEGY_PLAN.md#twelfth-pass-on-evaluating-an-unlisted-amount), evaluating the requested amount matched the engine on all **231,605** distinct wagers across four fresh seeds.

With one opponent left after the flop is dealt, you can [check an exact bet or raise](./docs/STRATEGY_PLAN.md#exact-wager-query) under **If they act**. Enter the opponent’s total chips for this street within the range shown. Click **Get response** or press Enter. For example, if you bet 10 and they raise to 31, enter 31. A call costs 21 more chips. Checking a size leaves the hand and opponent stats unchanged.

The [postflop range filter](./docs/STRATEGY_PLAN.md#equal-strength-hands-at-the-postflop-cutoff) now shares weight across equally strong hands at the cutoff. The independent check against five regulars measured a change of **-0.08 ± 0.25 bb/100** over 180,000 hands. The effect on win rate remains uncertain.

The original baseline used seed 1 and 60,000 hands per matchup. These results predate the change to 75%.

| Opponent | How the bot plays | bb/100 (95% CI) |
|---|---|---|
| random | picks any legal action | +209.2 ± 23.5 |
| calling station | calls everything | +1807.5 ± 69.5 |
| nit | plays one hand in eight, bets only two pair or better | +29.9 ± 5.6 |
| maniac | raises 70% of hands preflop, bets the pot 70% of the time after | +237.6 ± 38.1 |
| regular | uses the engine’s preflop charts and requires stronger hands on later streets | +27.7 ± 5.0 |
| old engine | the app's first decision rule: all-in above 50% equity, otherwise check or fold | +47.1 ± 20.2 |
| engine | a copy of itself | 0.0 ± 0.0 |
| engine with reads | a copy that learns opponent statistics during the match | -13.5 ± 3.4 |

What these numbers show:

- The engine won against the regular and the nit. Their confidence intervals overlap, so this run gives little reason to rank one as tougher.
- The mirror match comes out exactly even, which confirms that duplicate dealing removes the luck of the cards.
- Reading opponents is worth 13.5 bb/100: the version that tracks how each player plays beats the version that does not.

The first tuning pass changed five of the engine's starting values one at a time, four values each: how much of an opponent's range it assumes is left after a call, a bet or a raise, how much equity it expects to realize out of position, and how often it assumes opponents defend against its bets. That first pass found no consistent improvement.

- Against the nit, the maniac and the old engine the results barely moved. Those hands are mostly decided preflop or all-in, where these values do not apply.
- Against the random bot the results moved by up to 25 bb/100 in either direction with no trend. One changed decision changes every hand after it, so this is noise.
- Assuming opponents defend at minimum defence frequency, instead of calling whenever the price is right, only lowered the results.
- Assuming a raise keeps 45% of the range instead of 25% won about 20 bb/100 more against the random bot on two seeds, and nothing against the others. The random bot raises with any hand, so this rewards treating raises as weak, which would cost money against people.

The regular joined the pool after the first tuning pass. It shares the engine’s preflop decisions, so the matchup tests how the two strategies play after the flop.

The [simulator benchmark](./docs/STRATEGY_PLAN.md#simulator-performance) took 7.6 seconds for 60,000 hands against five regulars on six threads. Other opponents take different amounts of time.

Run the full pool with the current settings.

```bash
cd poker-helper/src-tauri
cargo run --release -p poker_sim -- --bot all --deals 10000
```

Pass one positive whole number to `--stack-bb` for equal stacks, or a comma-separated list in seat order for [uneven stacks](./docs/STRATEGY_PLAN.md#three-bets-with-uneven-stacks). Use six values for six-max or two for heads-up. The default is 100 BB per seat.

Each hand starts with the specified stacks. A stack stays with its seat and cards while the hero rotates through every seat on the same deck. Keeping the seed and format fixed preserves the cards and button when you change the stacks.

```bash
cargo run --release -p poker_sim -- --bot regular --stack-bb 20 --deals 5000 --seed 44
cargo run --release -p poker_sim -- --bot regular --stack-bb 20,40,25,38,29,34 --deals 1500 --seed 85
cargo run --release -p poker_sim -- --format heads-up --bot regular --stack-bb 20,100 --deals 100 --seed 85
```

When six players are dealt in and the effective stack is 18 to 20 BB or 23 to 25 BB, the advisor opens to 2 BB from under the gun through the button. The small blind still opens to 3 BB. See the [opening size comparison](./docs/STRATEGY_PLAN.md#opening-sizes-at-20-and-40-big-blinds) and [follow-up tests](./docs/STRATEGY_PLAN.md#checking-the-opening-size-at-17-and-21-through-25-big-blinds) for results and reproduction commands.

With six players dealt in and no limpers or callers, the advisor uses a [smaller in-position 3-bet](./docs/STRATEGY_PLAN.md#in-position-three-bets-from-21-to-29-big-blinds) of 2.5 times the open in these situations.

- From 25 BB effective up to but excluding 29 BB, the open must be exactly 2.5 BB.
- From 29 through 40 BB effective, the open can be 2.5 to 3 BB inclusive.
- With [41 to 100 BB](./docs/STRATEGY_PLAN.md#in-position-three-bets-at-41-to-100-big-blinds) and another live opponent holding at least 41 BB, the advisor uses the shorter opener's stack. An exact 2.5 BB open qualifies at 25 to 40 BB, and an exact 3 BB open qualifies at 29 to 40 BB.

With the same six-player and no-call conditions, the advisor [3-bets out of position](./docs/STRATEGY_PLAN.md#out-of-position-three-bets-from-25-to-40-big-blinds) to 3 times the open in these spots.

| Exact open | Effective stack |
|---|---|
| 2 BB | 25 to 32 BB |
| 2.5 BB | 29 to 38 BB |
| 3 BB | 34 to 40 BB |

In the [small blind at 41 to 100 BB](./docs/STRATEGY_PLAN.md#out-of-position-three-bets-at-41-to-100-big-blinds), use the opener's starting stack for the table above when the big blind starts with at least 41 BB. For example, with 60 BB in each blind, a 2.5 BB open from a 34 BB stack gets a 7.5 BB 3-bet. In the big blind facing a lone shorter opener, the effective stack already equals the opener's stack.

The smaller out-of-position size preserves any shove that the usual 3.75 times the open would trigger after rounding. The advisor goes all-in when a preflop raise would commit more than one third of the starting stack.

See the [opener stack comparison](./docs/STRATEGY_PLAN.md#should-the-openers-stack-determine-the-three-bet) for tests of the 3-bet rules when the opener and hero have different stacks.

After a 2.5 BB open, the opener can [4-bet to the legal minimum](./docs/STRATEGY_PLAN.md#four-bets-from-16-to-40-big-blinds) when six players were dealt in, nobody called and only the opener and 3-bettor remain. Against a 6.25 BB 3-bet rounded to the nearest chip, both players must start with 31 to 40 BB. Against a 7.5 BB 3-bet, both must start with 38 to 40 BB. The one-third all-in rule still applies.

At 16 to 40 BB with six players dealt in and no prior callers, early-position openers (`UTG` and `HJ`) facing a standard non-all-in 3-bet fold [suited-ace 4-bet bluffs (`A4s`, `A5s`)](./docs/STRATEGY_PLAN.md#four-bet-bluffs-from-16-to-40-big-blinds), and fold [speculative suited calls (`KJs`, `QJs`, `JTs`, `T9s`)](./docs/STRATEGY_PLAN.md#facing-3-bets-with-calling-hands-from-16-to-40-big-blinds) when in position against a 3-bet from the blinds. When the small blind or big blind faces an uncalled 2 to 3 BB early-position open with `A5s` or `A4s` and a 3-bet would commit the stack, the advisor [calls instead of shoving](./docs/STRATEGY_PLAN.md#three-bet-bluffs-from-the-blinds-against-early-opens).

Postflop, the automatic all-in [stack-commitment threshold](./docs/STRATEGY_PLAN.md#postflop-stack-commitment-threshold) is now 75% of the remaining stack at the start of the street (up from 40%), the [bet-size candidates](./docs/STRATEGY_PLAN.md#postflop-bet-size-candidates-and-flopturn-all-in-cap) include 25% pot on dry flops and 33% pot on wet flops and rivers, and the explicit flop/turn all-in candidate cap is 1.0x pot (down from 1.5x).

In [heads-up play](./docs/STRATEGY_PLAN.md#heads-up-opening-and-3-bet-sizing-from-16-to-40-big-blinds), the button opens to 2 BB at 16 to 34 BB effective stacks, and the big blind uses the same 3x out-of-position 3-bet sizing table (preserving existing all-in shoves).

## Architecture

PokerHelper uses a hybrid architecture:

- **Tauri / Rust host:** orchestrates the application and exposes commands to the frontend.
- **Rust poker agent:** owns poker rules, probability, equity, and decision logic.
- **Python computer-vision sidecar:** reads the screen and returns structured game state only.
- **React / TypeScript frontend:** provides a minimal interface organized with Clean Architecture boundaries.

See [AGENTS.md](./AGENTS.md) for the full system architecture and [Frontend design context](./docs/FRONTEND_DESIGN.md) for the current UI direction.

## Development

Requirements:

- Node.js
- `pnpm`
- Rust and the Tauri prerequisites for your operating system
- Python 3 for computer-vision development

Run the frontend locally:

```bash
cd poker-helper
pnpm install
pnpm dev
```

Create a production frontend build:

```bash
cd poker-helper
pnpm build
```

Run the Tauri application:

```bash
cd poker-helper
pnpm tauri dev
```

## Computer vision

The vision service and its dataset notes live in [`poker-helper/computer_vision`](./poker-helper/computer_vision). The current training dataset was sourced from [Roboflow Universe](https://universe.roboflow.com/poker-nnnrc/poker-cards-nesyh/dataset/6).

## Intended use

This project is currently a learning and experimentation environment for poker mathematics, Rust, computer vision, and desktop application architecture. Calculated results are estimates and should not be treated as financial advice.
