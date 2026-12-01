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

Manual input is the primary workflow today. Computer vision support is under active development and is intended to read the same state from an online poker window without moving decision logic into the vision service.

## How well the engine plays

The `poker_sim` crate measures the decision engine by playing it against bots for tens of thousands of hands. Every deck is dealt once per seat with the players rotated, so each player gets every seat's cards and luck largely cancels out. Results are big blinds won per 100 hands (bb/100) with a 95% confidence interval, at six-max with 100 big blind stacks and no rake.

The baseline, with seed 1 and 60,000 hands per matchup:

| Opponent | How the bot plays | bb/100 (95% CI) |
|---|---|---|
| random | picks any legal action | +209.2 ± 23.5 |
| calling station | calls everything | +1807.5 ± 69.5 |
| nit | plays one hand in eight, bets only two pair or better | +29.9 ± 5.6 |
| maniac | raises 70% of hands preflop, bets the pot 70% of the time after | +237.6 ± 38.1 |
| old engine | the app's first decision rule: all-in above 50% equity, otherwise check or fold | +47.1 ± 20.2 |
| engine | a copy of itself | 0.0 ± 0.0 |
| engine with reads | a copy that learns opponent statistics during the match | -13.5 ± 3.4 |

What these numbers show:

- The engine beats every exploitable bot, and every interval is clear of zero. The nit is the hardest to beat, because it folds almost everything and only puts money in with strong hands.
- The mirror match comes out exactly even, which confirms that duplicate dealing removes the luck of the cards.
- Reading opponents is worth 13.5 bb/100: the version that tracks how each player plays beats the version that does not.

The first tuning pass changed five of the engine's starting values one at a time, four values each: how much of an opponent's range it assumes is left after a call, a bet or a raise, how much equity it expects to realize out of position, and how often it assumes opponents defend against its bets. None of the 20 variants beat the current values, so the engine keeps them:

- Against the nit, the maniac and the old engine the results barely moved. Those hands are mostly decided preflop or all-in, where these values do not apply.
- Against the random bot the results moved by up to 25 bb/100 in either direction with no trend. One changed decision changes every hand after it, so this is noise.
- Assuming opponents defend at minimum defence frequency, instead of calling whenever the price is right, only lowered the results.
- Assuming a raise keeps 45% of the range instead of 25% won about 20 bb/100 more against the random bot on two seeds, and nothing against the others. The random bot raises with any hand, so this rewards treating raises as weak, which would cost money against people.

These values only matter against opponents who play sensible ranges after the flop, and none of the bots do. The next tuning pass needs a bot that plays like a regular. The full method and the values tried are in [the strategy plan](./docs/STRATEGY_PLAN.md).

Run the baseline (about 10 minutes on a 12-thread desktop):

```bash
cd poker-helper/src-tauri
cargo run --release -p poker_sim -- --bot all --deals 10000
```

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
