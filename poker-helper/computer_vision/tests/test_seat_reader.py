import unittest

import numpy as np

from seat_reader import LAYOUTS, bet_text, dealer_marker, table_observation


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
