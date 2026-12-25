# PokerStars computer vision plan

The first milestone is to load a saved PokerStars screenshot, review the detected values in the manual editor and produce the same validated table snapshot as manual entry. A failed read must leave the live hand, opponent statistics and replay unchanged.

## Scope

Rewrite the Python vision module for one resizable PokerStars table on Linux and Windows. Support heads-up and six-max No-Limit Hold'em cash layouts, including empty seats. Accept screenshots from the native Windows client and desktop browsers. Target English text and both two-color and four-color decks. Use the same image input on both operating systems. Use the study and simulation scope in the [strategy plan](STRATEGY_PLAN.md). Keep input controls manual.

Process images locally on CPU. Keep screenshots in memory unless the user explicitly saves a debug capture. Exclude private screenshots and screen names from logs and version control. The existing replay archive stores confirmed table data, including any names supplied.

## Screenshot references

The [reference manifest](../poker-helper/computer_vision/tests/pokerstars.json) records the source page, direct image URL, SHA-256, dimensions and manually read fields for each selected image. Missing fields are unknown. Labels use the displayed amount text, including separators. A visible raise button describes an available action and does not prove that a player raised.

- [PokerStars web poker](https://www.pokerstars.com/poker/learn/news/web-poker/) supplies two lobby screens. The [deck preview](https://www.pokerstars.com/poker/learn/news/try-it-out-new-dark-chips-and-kick-off-deck-design-now-available/) contains cards outside a table. All three should be rejected.
- [PokerEnergy's dark theme](https://pokerenergy.net/dark-theme-ps) shows preflop bets. Its [play-money example](https://pokerenergy.net/edu/item/demo-play-ps) shows a 163,400 total with a 50,000 bet and 113,400 in the middle. Its [big-blind example](https://pokerenergy.net/edu/item/how-buy-chips) includes a rounded total. Keep ambiguous amounts out of the advisor.
- [Worldpokerdeals](https://worldpokerdeals.com/blog/pokerstars-completes-the-migration-to-aurora-tables) shows turn and river layouts. [Pokerfuse](https://pokerfuse.com/online-poker/united-states/) shows a Windows two-color river with a lobby behind the table. [Poker-Tastic](https://www.poker-tastic.com/category/triple-shootout/) supplies a historical heads-up all-in for visual testing only.

These are partial visual examples. A confirmed in-hand browser capture and a visible opponent raise still need coverage. The legacy tournament example cannot validate a current heads-up cash layout.

### Reproduce the checks

From `poker-helper/computer_vision` with Python 3.10 or later, Pillow with WebP support and curl available, run the following commands.

```sh
python3 fetch_references.py
python3 -m unittest discover -s tests -v
```

The optional fetch command stores reviewed images in the ignored `images/references/` directory. It only requests missing files, uses HTTPS without redirects and checks the expected hash before decoding. If an image changes, review the new file and labels separately. The offline tests check decoding and label consistency. They skip image verification when the directory is absent. They do not measure recognition accuracy.

## Recognition

1. Locate the table inside the image. Match stable anchors, then scale regions from the table bounds. Reject an unknown layout, cropped frame or obscured region. Recheck anchors after a resize or display scaling change.
2. Use OpenCV and NumPy first. Compare rank and suit templates separately in cropped card corners. Distinguish an empty slot from an unreadable card. Test all 52 cards, including ten and visually similar suits.
3. Read numeric regions using digit templates and explicit decimal separators. Benchmark a small local OCR fallback on difficult examples before adding dependencies. Parse the original text exactly and keep the displayed unit. Do not infer zero from missing text.
4. Locate the button and hero, then read each physical seat clockwise. Detect stack, current wager, occupancy, folds, all-ins and sitting out. Read blinds, antes, pot, available actions and turn indicator. Treat names, action labels, hand ID, timer and showdown cards as separate observations.
5. Measure CPU time and peak memory before considering a neural model. Keep PyTorch, YOLO, EasyOCR and GPU support out of the default installation unless measurements justify them.

## Interface and validation

Python reads images and returns observations. Rust validates and converts them. React displays a draft for review. Only an explicit submission calls the existing advisor during the first milestone.

Use one JSON object per line on stdin and stdout. Reserve stderr for diagnostics. Each request carries a protocol version, request ID and operation. Return the same ID with either an observation or a typed error. Start with file analysis. Add source selection and single capture before continuous capture. Keep one request in flight, time out stalled reads and discard results from a previous source.

An observation includes a frame ID, image dimensions, layout, elapsed time and field results. Each field records its region and one of three outcomes.

| Outcome | Meaning | Handling |
|---|---|---|
| Read | Recognized value and match score | Check consistency in Rust |
| Absent | Confirmed empty slot or inapplicable field | Accept only where the layout allows absence |
| Unknown | Missing, ambiguous or obscured value with reason | Request correction or another frame |

Keep incomplete observations separate from [TableSnapshot v2](../poker-helper/src-tauri/crates/poker_agent/src/table/snapshot.rs). A complete snapshot must satisfy these rules.

- Preserve physical seat indices, including empty seats. Map statuses to the [Rust seat types](../poker-helper/src-tauri/crates/poker_agent/src/table/seat.rs).
- Require two distinct hero cards and zero, three, four or five board cards. Reject duplicates across both groups.
- Convert decimal amounts to integer smallest units consistently across the table. Convert big blinds only when the blind value and displayed precision determine the amount. Flag ambiguous rounding.
- Keep stacks behind separate from current street commitments. The snapshot pot contains earlier streets and antes. Verify whether the displayed pot includes current bets against labeled examples before subtracting anything.
- Check button, blinds, active seats, call price and chip totals. Leave unknown names unset. Surface inconsistent fields in the editor.

## Delivery and tests

| Stage | Acceptance check |
|---|---|
| 1. Fixtures and protocol | A labeled screenshot has expected fields, regions and a manually verified v2 snapshot. Rust accepts the fixture. A missing digit stays unknown. |
| 2. Cards and layout | Tests cover both seat layouts, multiple sizes, all streets, empty slots, animations and obscured cards. |
| 3. Amounts and seats | Compare every critical field against held-out labels. Include a folded player, an all-in, a zero bet, a decimal amount and a pot with outstanding bets. |
| 4. Review in the app | Show regions, scores, timing and corrections. Compare submitted snapshots with manual entry and use a fixed seed for advice comparisons. Canceling leaves session data unchanged. |
| 5. Capture | Test one selected window on Windows and Linux, including Wayland where available. Cover permission denial, resize, source loss and sidecar restart. Keep manual entry usable. |
| 6. Repeated frames | Test recorded sequences first. Ignore duplicates, retry uncertainty across a bounded number of frames, then request review. Never combine observations across hand boundaries. |

## Dataset and benchmarks

At commit `337547a`, the repository contains 511 JPEGs. The [annotation files](../poker-helper/computer_vision/RoboFlowDataset/anotaciones/) reference 286 images across the three splits and contain 39 distinct card labels. The [legacy conversion script](../poker-helper/computer_vision/RoboFlowDataset/arreglarDataSet.bat) assigns both clubs and diamonds to T.

Use [cards.csv](../poker-helper/computer_vision/RoboFlowDataset/anotaciones/cards.csv) for the rewrite. It restores the original German suit labels from commit `5e79a40` under `analisisCartas/{split}/_annotations.csv` and converts them to Rust card notation. Kreuz maps to c, Karo to d, Herz to h and Piek to s. The rank T means ten. The file preserves the existing split, filenames and pixel coordinates.

All 1,115 boxes matched by split, filename, dimensions and coordinates. The 286 labeled images matched the original Git blobs and the JPEG dimensions matched the annotations. Training and test each cover 52 cards. Validation covers 50. These checks verify the conversion, not the accuracy of the original human labels. The remaining 225 images have no matching annotations and must not be treated as empty tables.

Source credit goes to the Roboflow contributor for [Poker Cards v6](https://universe.roboflow.com/poker-nnnrc/poker-cards-nesyh), distributed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The original images and CSV files remain unchanged.

Collect representative PokerStars images at native resolution. Record the platform, theme, deck, window size, display scale, amount format and expected values. Split by hand or recording session so adjacent frames do not leak into the test set. Use separate negative examples for transitions and unsupported layouts.

Initial targets are 99.9% card accuracy, 99.5% numeric accuracy, 99% seat status accuracy and a 500 ms 95th percentile processing time per frame on CPU. Report sample counts, errors, unknown rates, exact whole-table matches and incorrectly accepted frames separately for each platform and layout. Count unknown required fields as misses. Record cold startup time, peak memory and hardware alongside latency. These targets await measurement.

## First card recognition benchmark

The [card reader](../poker-helper/computer_vision/README.md) locates white card faces with OpenCV. It normalizes the rank and suit separately and compares them with median masks from training examples at least 80 pixels wide. Color narrows the possible suits. Low similarity or a close match between symbols leaves the card uncertain. This stage does not assign cards to a player.

Run `python card_bench.py --rebuild` in `poker-helper/computer_vision` to reproduce the measurements. The run below used Linux, a Ryzen 5 5500U, Python 3.14, OpenCV 5.1, NumPy 2.5.5 and Pillow 13. The test split took 23.2 ms per frame at the median and 29.6 ms at the 95th percentile. The timer includes decoding and detection. It excludes disk reads, template loading, capture and JSON transport.

| Split | Labels | Correct | Wrong | Uncertain | Missed | Extra | Exact frames |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Validation | Original | 190 | 3 | 1 | 1 | 2 | 46/50 |
| Validation | Reviewed | 195 | 0 | 1 | 1 | 0 | 48/50 |
| Test | Original | 340 | 17 | 5 | 26 | 3 | 70/108 |
| Test | Reviewed | 360 | 0 | 6 | 5 | 0 | 101/108 |

Each detection matches at most one label. Its top left corner must fall within 20% of the detected width on both axes. Uncertain detections have a location but no accepted card. Missed labels have no matching detection. Extras are accepted cards without matching labels. An exact frame matches all labeled cards without extras. It says nothing about stacks, bets or turn detection.

The [review file](../poker-helper/computer_vision/tests/label_reviews.csv) records changes separately. In the test split, 21 boxes labeled as the four of hearts point to the same Windows taskbar icon. Review also changed 18 card labels and added four missing boxes. The review followed inspection of the detector output. The resulting 360/371 agreement (97.0%) is a diagnostic result. Independent screenshots labeled before running the reader are needed to measure accuracy on new hands.

The four white-faced board references passed. Two solid-background flop references produced no board candidate. The three non-table references produced no accepted cards. A synthetic white window border tests nested contours. An actual in-hand browser screenshot and a Windows runtime test are still outstanding.

## Solid decks, hero cards and displayed amounts

The second reader uses the spacing between light rank symbols to locate solid card faces. It checks for a top edge and samples the background color of each card. If a large central rank disagrees with the corner, the reader leaves that card unknown. White faces get a second pass at different contrast levels to catch dimmed cards.

The hero candidate requires two adjacent, partially exposed cards at the bottom center and a visible English Fold button. The preflop reference uses a custom deck. Its candidate of Js and 9d assumes gray spades and blue diamonds. The big-blind reference shows Qd and Qh. A pair exposed at the top left of the river reference stays separate from the hero.

The reader checks the central Pot label and the Call and Raise To buttons at several thresholds. At least two reads must agree and no accepted read can conflict. The reader keeps the displayed units and accepts up to two decimal places. A resized screenshot made the comma in `$3,795` resemble a decimal point. The reader now rejects `$3.795`. The amount tests use the original images, three resize factors and a blurred copy.

All six references with a visible board matched at original size. The reader returned the expected pot text in six of seven table references and left the legacy tournament pot unknown. Both references with visible Call and Raise To amounts matched. All three non-table images returned null candidates and amounts. These examples guided development and do not measure performance on new layouts.

| Split | Labels | Correct | Wrong | Uncertain | Missed | Extra | Exact frames |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Validation | Original | 191 | 3 | 0 | 1 | 2 | 47/50 |
| Validation | Reviewed | 196 | 0 | 0 | 1 | 0 | 49/50 |
| Test | Original | 346 | 18 | 2 | 22 | 4 | 73/108 |
| Test | Reviewed | 368 | 0 | 2 | 1 | 0 | 105/108 |

On the same Linux machine, the test split took 45.4 ms at the median and 49.2 ms at the 95th percentile for decoding and card detection. This measurement excludes text recognition. The reviewed test split informed the contrast retries. Its 99.2% agreement is a regression check. The 99.9% accuracy target still requires validation on independently labeled hands.

## Six-seat screenshots and Rust validation

The [seat reader](../poker-helper/computer_vision/seat_reader.py) scales the entire image to each candidate layout and requires at least four readable stacks in exactly one layout. It uses three calibrated six-seat examples. At their original sizes, all 18 stacks and wager fields matched the [reviewed readings](../poker-helper/computer_vision/tests/tables), as did the three button positions. The other seven references yielded no table. Some resized images lost fields or the whole table. These images guided calibration, so the results do not estimate accuracy on new hands.

The [offline example](../poker-helper/computer_vision/README.md#review-a-six-seat-screenshot) combines the readings with a manual review of the street, seat statuses, blinds and ante. Rust checks the cards, seat evidence, blind commitments before the flop, total chip range and call price. It accepts integer chip displays and dollar amounts in cents. The three examples cover different outcomes.

- In the preflop example, bets total 350, leaving zero in the earlier pot. The reviewed snapshot has Js and 9d in seat 3, with 50 to call.
- On the play-money flop, 163,400 minus 50,000 agrees with the separate 113,400 pot label. The hero is unknown, so the pot can be checked independently of a complete snapshot.
- The big-blind display shows 16bb with a 6bb bet and 9.5bb in the middle. Rust rejects this display because the total is rounded.

On Linux, 30 calls to `analyze_cards` took 75.0 ms at the median and 100.3 ms at the 95th percentile. The run cycled through the three original JPEGs ten times after one warm-up per image. It included decoding, card detection, text and seat recognition. It excluded file reads, capture, JSON transport and Rust validation.

## Finding a table inside a screenshot

The [locator](../poker-helper/computer_vision/table_locator.py) groups green text and uses a pair of stacks on the same row to estimate the table scale and position. At least four stack positions and two nearby edges must match. The reader checks the crop for cards, amounts and seats, then translates card coordinates back to the full screenshot. Two distinct table locations trigger an error. When no region matches, the reader still checks the full image for cards and amounts and leaves seat data unset.

The Windows [river example](../poker-helper/computer_vision/tests/tables/river-two-color.json) shows a cash table over the lobby. The reader found a 955 by 689 region at (19, 61), read six dollar stacks, identified the dealer at seat 2 and returned the five board cards and $82 pot. The bottom seat shows green felt above the player name. Checking for a change in color above each card back prevents that felt from counting as cards.

All four supported screenshots kept the same readings and card coordinates after accounting for the offset in three test backgrounds (white, dark gray and a resized lobby image). These are synthetic desktop tests. They do not establish browser gameplay support. Resizing can still leave fields unreadable. With the locator enabled, the same 30-call Linux benchmark took 81.1 ms at the median and 116.0 ms at the 95th percentile.

## Desktop screenshot review

The [development build](../poker-helper/computer_vision/README.md#import-a-screenshot-in-the-desktop-app) reads one saved image at a time through the version 1 sidecar protocol. The review shows the table crop and card regions over the original screenshot. Scores are available for cards only. Canceling discards pending results. Neither reading nor validating a screenshot accesses the advisor session, opponent book or replay store.

The [host tests](../poker-helper/src-tauri/src/vision_commands.rs) check the four supported references and a lobby screenshot with the local Python environment. The reviewed preflop snapshot matches manual entry and yields the same advice with a fixed seed. The other three images test partial or rounded readings. They do not establish three more complete hands.

Open work includes packaging the sidecar, reading empty seats and heads-up layouts, testing browser gameplay and running the reader on Windows.

### Native Linux check

The Tauri development app opened the four supported images through the GTK file picker under Xvfb with WebKitGTK 2.50.5. The lobby image produced no table. In the [preflop example](../poker-helper/computer_vision/README.md#import-a-screenshot-in-the-desktop-app), submitting 51 for the call price with Enter showed the error in the review header. Correcting it to 50 filled the editor without saving a replay. **Get advice** recorded one preflop step with 350 in bets, zero in the earlier pot and a fold recommendation.

To check cancellation, record that step in a disposable session, import the two-color river and press Escape while the reader is running. Wait for the process to finish. The editor and advice should still show the preflop hand. The test left the replay file byte-for-byte unchanged and created no opponent file. This check covers saved files on Linux, not live capture or Windows.

## Single-window capture

The [window capture module](../poker-helper/computer_vision/window_capture.py) adds two version 1 sidecar operations:

- `list_capture_windows`: lists visible, non-minimized top-level windows with stable window IDs, titles and pixel dimensions on Linux X11 (`ewmh` / `python-xlib`) and Windows (`pygetwindow`). On Wayland without X11 display access, it returns a typed error explaining that file import or X11/XWayland is required.
- `capture_window_cards`: re-queries the selected window's geometry by ID on every capture so resizes and moves are reflected, clips partially off-screen windows to the virtual screen bounds, rejects closed, minimized or off-screen windows, captures pixels in memory with `mss` as PNG bytes, and runs `analyze_cards` without writing to disk.

The [Rust host](../poker-helper/src-tauri/src/vision_commands.rs) exposes `list_capture_windows` and `capture_window` under the same single-request-in-flight lock and request timeouts (10 s for listing, 15 s for capture). In the desktop app, **Capture window** opens the window selector in the same review dialog as **Import screenshot**, supports refreshing the list, retrying or recapturing from the same window, and canceling without modifying the active session, opponent book or replay archive.

Automated checks in [test_window_capture.py](../poker-helper/computer_vision/tests/test_window_capture.py) and `vision_commands::tests` cover protocol version validation, closed or minimized window errors, Wayland/display errors, off-screen clipping, sidecar dispatch, and in-memory capture round-trips. Live Wayland portal capture, Windows runtime verification, sidecar packaging and Stage 6 continuous capture remain open.

## Empty seats and heads-up tables

`seat_reader.py` and `table_locator.py` now accept 2-to-3-player tables (including heads-up) on the calibrated six-seat layouts:

- When fewer than four stacks are readable, `table_observation` accepts 2 or 3 readable stacks only if the hero cards or dealer button are also detected, breaking aspect-ratio ties cleanly. Unoccupied seats with no cards, no bet text and a low-contrast empty plate are reported with `evidence: "empty"` (`stack: null`, `bet: null`), while obscured or noisy seats stay `evidence: "unknown"`.
- `table_locator.py` allows 2 or 3 matched stack anchors when all four table edges are confirmed (`support == 4`).
- `poker_agent::vision` validates `Evidence::Empty` exclusively against `SeatStatus::Empty` with zero stack and zero bet, and `ScreenshotReview` allows confirming empty seats without requiring stack or bet text.

## Repeated-frame capture and hand boundaries

The [frame sequence module](../poker-helper/computer_vision/frame_sequence.py) adds a version 1 `capture_window_sequence` operation and a `FrameSequence` state machine:

- Duplicate frames are detected by SHA-256 fingerprint and skipped without re-running `analyze_cards`.
- Uncertain frames (missing table, hero cards, pot, call price, button, or any seat with `unknown` evidence) are retried up to `max_frames` (1 to 5, default 3) spaced by `interval_ms` (default 150 ms). Capture stops immediately when a complete frame is read; otherwise it returns the highest-scoring observation from the current hand with `needs_review: true`.
- Hand boundaries (changed hero cards, moved dealer button, or shrunken/changed board) reset the retry buffer so observations are never combined across hands.

`vision_commands::capture_window` now uses `capture_window_sequence`, and `ScreenshotReview` displays the frame count, skipped duplicate count, hand-reset notice and review notice in the preview caption. Automated sequence checks live in [test_frame_sequence.py](../poker-helper/computer_vision/tests/test_frame_sequence.py).
