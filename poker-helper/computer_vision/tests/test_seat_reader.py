from pathlib import Path
import unittest

import cv2
import numpy as np

from seat_reader import LAYOUTS, bet_text, dealer_marker, table_observation

REFERENCES = Path(__file__).resolve().parent.parent / "images" / "references"


class SeatTests(unittest.TestCase):
    def test_blank_frame_has_no_seats_or_button(self):
        layout = LAYOUTS[0]
        width, height = layout.size
        pixels = np.full((height, width, 3), 24, dtype=np.uint8)
        self.assertIsNone(table_observation(pixels, True))
        self.assertIsNone(dealer_marker(pixels, layout))

    def test_only_clear_felt_counts_as_no_bet(self):
        pixels = np.full((32, 90, 3), 8, dtype=np.uint8)
        center = (45, 16)
        self.assertEqual(bet_text(pixels, center, 10), "0")
        for obscured in (55, 255, 0):
            pixels[10:22, 30:60] = obscured
            self.assertIsNone(bet_text(pixels, center, 10))

    def test_detects_empty_seats_and_heads_up_in_six_seat_layout(self):
        reference = REFERENCES / "preflop.jpg"
        if not reference.is_file():
            self.skipTest("Reference screenshots are not downloaded.")
        bgr = cv2.imread(str(reference))
        pixels = cv2.cvtColor(bgr, cv2.COLOR_BGR2RGB)
        layout = LAYOUTS[0]
        scaled = cv2.resize(pixels, layout.size, interpolation=cv2.INTER_AREA)

        def clear_seat(image: np.ndarray, seat_index: int) -> None:
            height = layout.stack_height
            for center, half_w, half_h in (
                (layout.stacks[seat_index], round(height * 4), round(height * 1.2)),
                (layout.bets[seat_index], round(layout.amount_height * 4), round(layout.amount_height * 1.2)),
                (layout.card_backs[seat_index], height * 4, height * 2),
            ):
                col, row = center
                image[
                    max(0, row - half_h) : row + half_h,
                    max(0, col - half_w) : col + half_w,
                ] = (18, 22, 20)

        heads_up = scaled.copy()
        for empty_seat in (0, 1, 4, 5):
            clear_seat(heads_up, empty_seat)
        result = table_observation(heads_up, True)
        self.assertIsNotNone(result)
        self.assertEqual(result["hero_seat"], 3)
        self.assertEqual(result["button_seat"], 2)
        for empty_seat in (0, 1, 4, 5):
            self.assertEqual(result["seats"][empty_seat]["evidence"], "empty")
            self.assertIsNone(result["seats"][empty_seat]["stack"])
            self.assertIsNone(result["seats"][empty_seat]["bet"])
        self.assertEqual(result["seats"][2]["stack"], "7,983")
        self.assertEqual(result["seats"][3]["stack"], "9,850")

        obscured = heads_up.copy()
        col, row = layout.stacks[0]
        obscured[row - 10 : row + 10, col - 25 : col + 25] = 240
        obscured[row - 10 : row + 10, col : col + 25] = 10
        obscured_result = table_observation(obscured, True)
        self.assertIsNotNone(obscured_result)
        self.assertEqual(obscured_result["seats"][0]["evidence"], "unknown")
