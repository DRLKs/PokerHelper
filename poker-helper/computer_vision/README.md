# PokerStars screenshot reader

The Python sidecar reads visible cards from saved screenshots on CPU. It proposes a board and hero cards, and reads the displayed pot and action amounts in supported English layouts. The desktop development build can fill the manual editor after you review the readings.

## Run locally

Use Python 3.10 or later from this directory. Create a virtual environment with `python -m venv .venv`. Activate it with `source .venv/bin/activate` on Linux or `.venv\Scripts\Activate.ps1` in Windows PowerShell.

```sh
python -m pip install -r requirements.txt
python card_reader.py path/to/screenshot.png
```

The reader accepts a single PNG, JPEG or WebP frame up to 5 MB and 12 megapixels. It looks for white card faces with a rank above a suit symbol in the top left corner. Two-color and four-color suit symbols are supported. A second detector looks for rows of light ranks on solid four-color faces. It assumes red hearts, green clubs, blue diamonds and gray spades. It leaves a row uncertain if it contains neither a blue nor a green face.

The command prints JSON. Each detection has a pixel region measured from the top left of the image, a card such as `Td` for the ten of diamonds, and a template similarity score. Similarity is not a probability. A null card indicates an uncertain match. Missing detections can also mean the reader missed a card.

Include one complete table. The reader looks for rows of green stack amounts and nearby window edges. When it locates a supported layout, `table_region` gives the estimated crop as `x`, `y`, `width` and `height` in original screenshot pixels. Card coordinates and the top-level dimensions also refer to the original screenshot. The reader rejects two separately located tables. If it cannot locate a table, both `table_region` and `table` are null. It still checks the full image for cards and amounts.

The `board_candidate` field contains three to five distinct, evenly spaced cards in a row or null. A null result does not establish that the hand is preflop. A missing card at either end can make a longer board look shorter. Review the image before using any result.

The `hero_candidate` field requires two adjacent cards at the bottom center, a visible English Fold button and no conflicting card elsewhere. A different seat arrangement or a missing button can leave this field null.

The `displayed_pot`, `call` and `raise_to` fields preserve the text on screen, including dollar signs, commas and big-blind suffixes. The last two describe the buttons available to the player. They do not record completed actions. The displayed pot can include bets from the current street. Never pass it directly to the advisor as the pot from earlier streets. An unreadable amount returns null.

## Import a screenshot in the desktop app

Set up the virtual environment above. The app looks for `.venv` in `poker-helper/computer_vision` first and then in the repository root. Start the development build with `pnpm tauri dev` from `poker-helper`. The release build does not bundle Python or offer screenshot import.

1. In **Advisor**, choose **Import screenshot** and select a saved PNG, JPEG or WebP. You can leave **Enable vision** off. The app sends one image to a local Python process and keeps it in memory. A read times out after 15 seconds.
2. Compare the fields with the preview. Green outlines the table, blue marks recognized cards and amber marks uncertain cards. The elapsed time includes Python startup and communication. Confirm the street even if the board looks empty. Enter cards separated by spaces, for example `Js 9d`.
3. Check all six seats clockwise from the top. The editor labels them 1 through 6, corresponding to JSON indices 0 through 5. Confirm each status. Enter missing values only when you know them. Use 0 for a confirmed zero. Keep the dollar sign on cash amounts and enter blinds and ante as integer cents for dollar tables.
4. Choose **Fill editor**. Rust checks the corrected readings and subtracts current bets from the displayed total. Success replaces the manual draft, including any player names. **Cancel**, Escape and failed reads leave the draft unchanged. Only **Get advice** submits the table to the session and records a replay step.

To try the reviewed example, run `python fetch_references.py` here and open `images/references/preflop.jpg`. Choose Preflop, enter 50 and 100 for the blinds and 0 for the ante. Set seats 3 and 6 to Folded and the other four to Playing. The editor should show Js and 9d in seat 4, dealer in seat 3, 350 in bets and 0 in the earlier pot.

The other examples need more information. The play-money flop and two-color river lack a recognized hero and call price. The big-blind flop shows rounded amounts. Use exact values from a known hand or cancel. Unknown seat evidence requires manual entry.

To check the desktop reader against all four examples and a lobby screenshot after fetching references, run `cargo test vision_commands -- --include-ignored` from `poker-helper/src-tauri`. Run `node --test tests/*.test.mjs` from `poker-helper` with Node.js 24 or later to check the frontend conversions.

## Review a six-seat screenshot

The `table` field contains six physical seats clockwise from the top (0). The bottom seat (3) is the hero only when the reader recognizes the hero cards. The reader reports the dealer in `button_seat` and a separate pot label in `collected_pot` when available. It returns a null table if no layout matches or several layouts match.

Each seat has a `stack`, a current `bet` and visual `evidence`. A clear patch of felt at the expected bet location counts as zero. Check the image for obscured text. The evidence can be `cards_visible`, `dimmed`, `occupied` or `unknown`. A dimmed seat needs review because the player may have folded or be sitting out.

With the optional references downloaded, run this example from the computer vision directory.

```sh
python card_reader.py images/references/preflop.jpg | cargo run -q --manifest-path ../src-tauri/Cargo.toml -p poker_agent --example vision_snapshot -- tests/tables/preflop-review.json
```

The [sample review](tests/tables/preflop-review.json) assumes both dimmed players folded, blinds of 50 and 100 chips and no ante. For another hand, supply a separate review with the confirmed street, blinds, ante and six statuses in seat order. Use integer chips or cents for the blinds and ante, matching the display.

Rust subtracts current bets from the displayed pot and checks the result against the separate pot label if present. It prints a version 2 table snapshot only when the readings and review agree. Missing stacks, unknown seats, a missing call price and rounded big-blind amounts block conversion. The example runs offline and leaves the desktop session unchanged.

## Sidecar

Run `python cv_sidecar.py`. Send one JSON object per line to stdin. Replace the image placeholder with the base64 encoding of the original file bytes.

```json
{"type":"read_cards","version":1,"id":"frame-1","image":"BASE64"}
```

The response echoes the version and ID. A successful read contains `status` set to `ok`, `width`, `height`, `detections` and the candidate fields above. An invalid image or unsupported version returns `status` set to `error` with an error message. This command never calls the poker engine.

The default install includes window listing and capture dependencies. On Linux, window enumeration uses X11. Saved screenshots work without a display server. The old `analyze` and `analyze_image` commands still require the optional predictor and its model files. Use a separate environment with `requirements-legacy.txt` for those commands. The card reader does not load PyTorch, YOLO or EasyOCR.

## Tests and benchmark

```sh
python -m unittest discover -s tests -v
python card_bench.py
```

Run `python fetch_references.py` with curl installed to include the optional online examples in subsequent offline tests. The [vision plan](../../docs/COMPUTER_VISION_PLAN.md) lists sources, checks and benchmark limitations.

Run `python card_bench.py --rebuild` to replace `card_templates.npz` with median rank and suit masks derived from the training split of [Poker Cards v6](https://universe.roboflow.com/poker-nnnrc/poker-cards-nesyh) by the Roboflow contributor, licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The benchmark reports both original and reviewed labels. Neither validation nor test labels enter template generation.


The solid deck reader and numeric OCR use `glyphs.npz`. To regenerate this file, run `python glyph_bank.py` on a machine with the Liberation and DejaVu font files listed in that script. The application uses the bundled masks at runtime.
