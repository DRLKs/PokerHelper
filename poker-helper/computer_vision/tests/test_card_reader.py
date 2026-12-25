import base64
import hashlib
import json
import subprocess
import sys
import unittest
from io import BytesIO
from pathlib import Path

import cv2
import numpy as np
from PIL import ImageOps

from card_bench import apply_reviews, evaluate, examples, label_reviews
from card_reader import (
    Detection,
    Region,
    analyze_cards,
    board_candidate,
    hero_candidate,
    read_cards,
)
from glyph_bank import patterns
from screenshot import decode_screenshot
from seat_reader import table_observation
from table_locator import locate_table
from table_text import consensus, displayed_pot, read_amount

ROOT = Path(__file__).resolve().parents[1]
REFERENCES = ROOT / "images" / "references"
CASES = json.loads((ROOT / "tests/pokerstars.json").read_text(encoding="utf-8"))


def reference_data(case):
    data = (REFERENCES / case["file"]).read_bytes()
    if hashlib.sha256(data).hexdigest() != case["sha256"]:
        raise ValueError(f"Unexpected reference image {case['file']}")
    return data


def table_fixture(filename):
    return ROOT / "tests/tables" / Path(filename).with_suffix(".json")


def face(x, card):
    return Detection(Region(x, 100, 100, 140), card, 0.9)


class BoardTests(unittest.TestCase):
    def test_orders_board_and_ignores_short_exposed_cards(self):
        exposed = Detection(Region(40, 35, 100, 70), "Qd", 0.98)
        detections = [face(220, "Th"), exposed, face(0, "9h"), face(110, "As")]
        self.assertEqual(board_candidate(detections), ["9h", "As", "Th"])

    def test_incomplete_or_duplicate_board_needs_review(self):
        flop = [face(0, "5s"), face(110, "Jd"), face(220, "Ac")]
        for cards in (
            flop[:2],
            flop + [face(330, "Ac")],
            flop + [face(330, None)],
            flop + [face(440, "Kh")],
            flop + flop,
        ):
            self.assertIsNone(board_candidate(cards))

    def test_hero_needs_action_evidence_and_unambiguous_seat(self):
        pair = [
            Detection(Region(400, 420, 100, 72), "Qc", 0.94),
            Detection(Region(505, 420, 100, 72), "Qs", 0.95),
        ]
        size = (1000, 700)
        self.assertEqual(hero_candidate(pair, size, True), ["Qc", "Qs"])
        self.assertIsNone(hero_candidate(pair, size, False))
        self.assertIsNone(hero_candidate(pair + [face(100, "Qc")], size, True))
        self.assertIsNone(
            hero_candidate(
                pair + [Detection(Region(450, 420, 100, 72), "Kh", 0.9)], size, True
            )
        )
        self.assertIsNone(hero_candidate(pair, (1700, 700), True))
        self.assertIsNone(
            board_candidate(pair + [face(0, "Qc"), face(110, "Ad"), face(220, "9d")])
        )

    def test_position_matching_and_separate_error_counts(self):
        labels = [
            (face(x, card).region, card)
            for x, card in [(0, "9h"), (110, "As"), (220, "Th")]
        ]
        counts = evaluate(labels, [face(0, "As"), face(110, None), face(330, "Th")])
        self.assertEqual(counts, {"wrong": 1, "uncertain": 1, "missed": 1, "extra": 1})

    def test_reviews_keep_training_data_separate(self):
        self.assertFalse(label_reviews("train"))
        for split in ("valid", "test"):
            reviews = label_reviews(split)
            for path, labels in examples(split):
                original = labels.copy()
                apply_reviews(labels, reviews.pop(path.name, []))
                self.assertEqual(labels, original)
            self.assertFalse(reviews)


class AmountTests(unittest.TestCase):
    def test_consensus_requires_repeated_readings_without_conflicts(self):
        self.assertIsNone(consensus([]))
        self.assertIsNone(consensus(["340"]))
        self.assertIsNone(consensus(["340", "340", "34"]))
        self.assertEqual(consensus(["0", "0"]), "0")

    def test_currency_and_unit_format(self):
        def read(text):
            dot = np.full((3, 3), 255, dtype=np.uint8)
            comma = np.full((5, 3), 255, dtype=np.uint8)
            letters = [
                dot
                if symbol == "."
                else comma
                if symbol == ","
                else patterns(symbol)[0, 0].astype(np.uint8)
                for symbol in text
            ]
            return read_amount(letters, 24)

        self.assertEqual(read("$3,795"), "$3,795")
        self.assertEqual(read("6.25bb"), "6.25bb")
        for invalid in ("$3.795", "$6bb", "3,2", "", "bb"):
            self.assertIsNone(read(invalid))


class ReaderTests(unittest.TestCase):
    def test_white_window_border_does_not_hide_cards(self):
        path, labels = next(examples("valid"))
        image = decode_screenshot(path.read_bytes())
        framed = ImageOps.expand(image, border=(28, 115, 28, 50), fill="white")
        expected = [card for region, card in sorted(labels, key=lambda pair: pair[0].x)]
        self.assertEqual(board_candidate(read_cards(framed)), expected)

    def test_sidecar_recovers_after_invalid_input(self):
        path, labels = next(examples("valid"))
        encoded = base64.b64encode(path.read_bytes()).decode("ascii")
        requests = [
            {"type": "read_cards", "version": 2, "id": 0, "image": encoded},
            {"type": "read_cards", "version": 1, "id": 1, "image": "!!"},
            {"type": "read_cards", "version": 1, "id": 2, "image": encoded},
            {"type": "ping"},
        ]
        process = subprocess.run(
            [sys.executable, str(ROOT / "cv_sidecar.py")],
            input="".join(json.dumps(item) + "\n" for item in requests),
            text=True,
            capture_output=True,
            check=True,
            timeout=15,
        )
        responses = [json.loads(line) for line in process.stdout.splitlines()]
        self.assertEqual(
            [item["status"] for item in responses], ["error", "error", "ok", "pong"]
        )
        self.assertEqual([item["id"] for item in responses[:3]], [0, 1, 2])
        expected = [card for region, card in sorted(labels, key=lambda pair: pair[0].x)]
        self.assertEqual(responses[2]["board_candidate"], expected)

    @unittest.skipUnless(REFERENCES.exists(), "Local reference images unavailable")
    def test_reference_observations(self):
        for case in CASES:
            with self.subTest(file=case["file"]):
                data = reference_data(case)
                result = analyze_cards(data)
                expected = case["expected"]
                self.assertEqual(
                    result["board_candidate"], expected.get("board") or None
                )
                self.assertEqual(result["hero_candidate"], expected.get("hero"))
                for key in ("call", "raise_to", "displayed_pot"):
                    target = (
                        None
                        if expected.get("format") == "legacy tournament"
                        else expected.get(key)
                    )
                    self.assertEqual(result[key], target)
                fixture = table_fixture(case["file"])
                if fixture.exists():
                    fields = json.loads(fixture.read_text(encoding="utf-8"))
                    self.assertEqual({key: result[key] for key in fields}, fields)
                else:
                    self.assertIsNone(result["table"])
                if "reject" in expected:
                    self.assertFalse(any(item["card"] for item in result["detections"]))

    @unittest.skipUnless(REFERENCES.exists(), "Local reference images unavailable")
    def test_embedded_tables_preserve_fields_and_translate_card_coordinates(self):
        lobby = next(case for case in CASES if case["file"] == "web-lobby.webp")
        desktop = decode_screenshot(reference_data(lobby))
        for case in CASES:
            if not table_fixture(case["file"]).exists():
                continue
            with self.subTest(file=case["file"]):
                data = reference_data(case)
                expected = analyze_cards(data)
                screenshot = decode_screenshot(data)
                expected["width"] += 407
                expected["height"] += 170
                regions = [item["region"] for item in expected["detections"]]
                for region in [expected["table_region"], *regions]:
                    region["x"] += 117
                    region["y"] += 129
                background = desktop.resize((expected["width"], expected["height"]))
                background.paste(screenshot, (117, 129))
                for framed in (
                    background,
                    ImageOps.expand(
                        screenshot, border=(117, 129, 290, 41), fill="white"
                    ),
                    ImageOps.expand(
                        screenshot, border=(117, 129, 290, 41), fill="#202020"
                    ),
                ):
                    buffer = BytesIO()
                    framed.save(buffer, format="PNG")
                    self.assertEqual(analyze_cards(buffer.getvalue()), expected)

    @unittest.skipUnless(REFERENCES.exists(), "Local reference images unavailable")
    def test_resized_table_and_blurred_pot_preserve_values_or_return_unknown(self):
        for case in CASES:
            with self.subTest(file=case["file"]):
                data = reference_data(case)
                image = decode_screenshot(data)
                expected = case["expected"].get("displayed_pot")
                for scale in (0.75, 1.25, 1.5):
                    resized = image.resize(
                        (int(image.width * scale), int(image.height * scale))
                    )
                    pixels = np.asarray(resized)
                    self.assertIn(displayed_pot(pixels), (None, expected))
                    self.check_seats(pixels, case)
                    framed = np.pad(
                        pixels, ((83, 27), (51, 210), (0, 0)), constant_values=32
                    )
                    region = locate_table(framed)
                    if region is None:
                        continue
                    self.check_seats(
                        framed[
                            region.y : region.y + region.height,
                            region.x : region.x + region.width,
                        ],
                        case,
                    )
                blurred = cv2.GaussianBlur(np.asarray(image), (0, 0), 2)
                self.assertIn(displayed_pot(blurred), (None, expected))

    def check_seats(self, pixels, case):
        table = table_observation(pixels, bool(case["expected"].get("hero")))
        if table is None:
            return
        fixture = table_fixture(case["file"])
        expected = json.loads(fixture.read_text(encoding="utf-8"))["table"]
        for key in ("button_seat", "hero_seat", "collected_pot"):
            self.assertIn(table[key], (None, expected[key]))
        for seat, target in zip(table["seats"], expected["seats"], strict=True):
            self.assertIn(seat["evidence"], ("unknown", target["evidence"]))
            for key in ("stack", "bet"):
                self.assertIn(seat[key], (None, target[key]))
