import hashlib
import json
import unittest
from io import BytesIO
from pathlib import Path

from PIL import Image

from screenshot import MAX_BYTES, InvalidScreenshot, decode_screenshot

TESTS = Path(__file__).parent
REFERENCES = TESTS.parent / "images" / "references"
CASES = json.loads((TESTS / "pokerstars.json").read_text(encoding="utf-8"))


class ScreenshotTests(unittest.TestCase):
    def test_supported_formats(self):
        for format_name in ("JPEG", "PNG", "WEBP"):
            with self.subTest(format_name=format_name):
                buffer = BytesIO()
                Image.new("RGB", (32, 24)).save(buffer, format_name)
                image = decode_screenshot(buffer.getvalue())
                self.assertEqual(image.size, (32, 24))
                self.assertEqual(image.mode, "RGB")

    def test_invalid_input(self):
        for data in (b"", b"MZ", b"<svg/>", b"\x89PNG\r\n\x1a\n", bytes(MAX_BYTES + 1)):
            with self.assertRaises(InvalidScreenshot):
                decode_screenshot(data)

    def test_animation(self):
        buffer = BytesIO()
        Image.new("RGB", (8, 8)).save(
            buffer, "PNG", save_all=True, append_images=[Image.new("RGB", (8, 8), "red")]
        )
        with self.assertRaisesRegex(InvalidScreenshot, "single frame"):
            decode_screenshot(buffer.getvalue())

    def test_reference_labels(self):
        streets = {"preflop": 0, "flop": 3, "turn": 4, "river": 5}
        labels = [case["expected"] for case in CASES if "street" in case["expected"]]
        self.assertEqual({label["street"] for label in labels}, set(streets))
        self.assertEqual({label["deck"] for label in labels if "deck" in label}, {2, 4})
        for label in labels:
            self.assertEqual(len(label["board"]), streets[label["street"]])
            cards = label["board"] + label.get("hero", [])
            self.assertEqual(len(set(cards)), len(cards))
            for card in cards:
                self.assertRegex(card, r"^[2-9TJQKA][cdhs]$")
            if "earlier_pot" in label:
                bets = sum(int(bet.replace(",", "")) for bet in label["bets"])
                total = int(label["displayed_pot"].replace(",", ""))
                self.assertEqual(total - bets, int(label["earlier_pot"].replace(",", "")))

    @unittest.skipUnless(REFERENCES.exists(), "Local reference images unavailable")
    def test_reference_images(self):
        for case in CASES:
            with self.subTest(file=case["file"]):
                data = (REFERENCES / case["file"]).read_bytes()
                self.assertEqual(hashlib.sha256(data).hexdigest(), case["sha256"])
                self.assertEqual(decode_screenshot(data).size, tuple(case["size"]))
