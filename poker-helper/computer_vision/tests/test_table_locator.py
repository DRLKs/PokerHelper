import unittest

import numpy as np

from card_types import Region
from screenshot import InvalidScreenshot
from seat_reader import LAYOUTS, covered_cards
from table_locator import locate_table


def table_with_anchors(layout, count=6):
    width, height = layout.size
    pixels = np.full((height, width, 3), 25, dtype=np.uint8)
    for column, row in layout.stacks[:count]:
        pixels[row - 6 : row + 6, column - 20 : column + 20] = (100, 130, 100)
    return pixels


class LocatorTests(unittest.TestCase):
    def test_recovers_all_layouts_from_asymmetric_margins(self):
        for layout in LAYOUTS:
            with self.subTest(size=layout.size):
                frame = np.pad(
                    table_with_anchors(layout),
                    ((100, 127), (220, 311), (0, 0)),
                    constant_values=191,
                )
                self.assertEqual(locate_table(frame), Region(220, 100, *layout.size))

    def test_incomplete_table_or_too_few_anchors(self):
        table = table_with_anchors(LAYOUTS[0])
        for frame in (
            table[55:],
            table[:-55],
            table[:, 55:],
            table[:, :-55],
            table_with_anchors(LAYOUTS[0], 3),
        ):
            self.assertIsNone(locate_table(frame))

    def test_one_pixel_crop_cannot_produce_a_negative_origin(self):
        for layout in LAYOUTS:
            table = table_with_anchors(layout)
            for frame in (table[1:], table[:-1], table[:, 1:], table[:, :-1]):
                self.assertIsNone(locate_table(frame))

    def test_two_tables_are_ambiguous(self):
        table = table_with_anchors(LAYOUTS[0])
        for axis in (0, 1):
            with self.assertRaisesRegex(InvalidScreenshot, "one table"):
                locate_table(np.concatenate([table, table], axis=axis))

    def test_continuous_green_felt_is_not_a_pair_of_card_backs(self):
        pixels = np.full((100, 160, 3), (6, 79, 27), dtype=np.uint8)
        self.assertFalse(covered_cards(pixels, (80, 60), 12))
