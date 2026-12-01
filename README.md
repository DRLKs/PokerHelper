# PokerHelper site

Source of the GitHub Pages site for [PokerHelper](https://github.com/DRLKs/PokerHelper). It explains how the app reads a table, estimates equity with Monte Carlo deals and picks an action.

This branch holds only the site. Every push to `gh-pages` builds it with Vite and deploys it through the workflow in `.github/workflows/deploy.yml`.

## Run it locally

```bash
pnpm install
pnpm dev
```

`pnpm build` type-checks and writes the site to `dist/`. The Vite `base` is `/PokerHelper/`, so `pnpm preview` serves it at `http://localhost:4173/PokerHelper/`.

## Layout

- `src/lib`: card notation, a seven-card evaluator, the Monte Carlo run and the range parser used by the interactive demos. They follow the Rust engine in `poker_agent` but are separate code.
- `src/components`: the flipping scroll card, the bottom bar, playing cards and the charts.
- `src/sections`: one file per chapter of the page.

The simulator results and opening charts are copied from `docs/STRATEGY_PLAN.md` and `data/preflop/charts.ranges` on `main`. Update them here when those change.
