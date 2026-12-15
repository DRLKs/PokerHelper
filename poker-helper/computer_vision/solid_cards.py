from collections.abc import Iterator

import cv2
import numpy as np

from card_types import RANKS, Detection, Region
from glyph_bank import Match, identify


def rank_boxes(mask: np.ndarray) -> list[Region]:
    contours, _ = cv2.findContours(mask, cv2.RETR_LIST, cv2.CHAIN_APPROX_SIMPLE)
    boxes = []
    for contour in contours:
        x, y, width, height = cv2.boundingRect(contour)
        if (
            height >= max(10, mask.shape[1] // 75)
            and 0.4 * height <= width <= 1.15 * height
        ):
            boxes.append(Region(x, y, width, height))
    return sorted(boxes, key=lambda box: box.x)


def aligned_rows(boxes: list[Region], width: int) -> Iterator[list[Region]]:
    if len(boxes) > 500:
        return
    for first in boxes:
        if not 0.18 * width < first.x < 0.51 * width:
            continue
        row = [first]
        for box in boxes:
            if (
                abs(first.y - box.y) > 0.16 * first.height
                or abs(first.height - box.height) > 0.18 * first.height
            ):
                continue
            distance = box.x - row[-1].x
            if len(row) == 1:
                if not 2.2 * first.height < distance < 4.7 * first.height:
                    continue
            elif abs(distance - (row[1].x - first.x)) > 0.3 * first.height:
                continue
            row.append(box)
        if 2 <= len(row) <= 5:
            yield row


def background_suit(pixels: np.ndarray, region: Region) -> str | None:
    x, y, width = region.x, region.y, region.width
    patch = pixels[
        y + int(width * 0.22) : y + int(width * 0.67),
        x + int(width * 0.12) : x + int(width * 0.88),
    ]
    red, green, blue = np.median(patch, axis=(0, 1))
    if red > max(green, blue) + 30:
        return "h"
    if green > max(red, blue) + 25:
        return "c"
    if blue > max(red, green) + 15 and blue > red + 28:
        return "d"
    if max(red, green, blue) - min(red, green, blue) < 14 and 48 < green < 165:
        return "s"
    return None


def has_top_edge(pixels: np.ndarray, region: Region) -> bool:
    x, y, width = region.x, region.y, region.width
    strip = pixels[:, x + width // 8 : x + 7 * width // 8]
    offset = round(width * 0.09)
    above = np.median(strip[y - offset : y - offset // 2], axis=(0, 1))
    inside = np.median(strip[y + offset : y + 2 * offset], axis=(0, 1))
    return bool(np.max(np.abs(inside - above)) > 36)


def read_rank(mask: np.ndarray, box: Region, face: Region) -> Match | None:
    corner = identify(
        mask[box.y : box.y + box.height, box.x : box.x + box.width], RANKS
    )
    if box.height > face.width * 0.35 or face.height < face.width:
        return corner
    x, y, width = face.x, face.y, face.width
    middle = mask[
        y + round(0.38 * width) : y + round(1.23 * width),
        x + round(0.24 * width) : x + round(0.91 * width),
    ]
    for symbol in rank_boxes(middle):
        if not 0.48 * width <= symbol.height <= 0.83 * width:
            continue
        left, top = symbol.x, symbol.y
        large = identify(
            middle[top : top + symbol.height, left : left + symbol.width], RANKS
        )
        if large.score >= 0.74 and large.margin >= 0.03:
            if large.symbol != corner.symbol:
                return None
            return max((corner, large), key=lambda match: match.score)
    return corner


def read_row(
    pixels: np.ndarray, mask: np.ndarray, row: list[Region]
) -> list[Detection]:
    pair = len(row) == 2
    spacing = (row[-1].x - row[0].x) / (len(row) - 1)
    width = round(spacing * (0.97 if pair else 0.92))
    if not 35 <= width <= pixels.shape[1] * 0.10:
        return []
    if pair:
        center = row[0].x + width * 0.93
        if (
            abs(center - pixels.shape[1] / 2) > width * 0.5
            or row[0].y < pixels.shape[0] * 0.5
        ):
            return []
    elif row[0].y > pixels.shape[0] * 0.55:
        return []
    readings = []
    suits = set()
    for box in row:
        x, y = box.x, box.y
        left = x - round(width * (0.12 if box.height > width * 0.37 else 0.08))
        top = y - round(width * 0.09)
        height = round(width * (0.74 if pair else 1.4))
        region = Region(left, top, width, height)
        if (
            left < 0
            or top < width * 0.1
            or left + width > pixels.shape[1]
            or top + height > pixels.shape[0]
        ):
            return []
        suit = background_suit(pixels, region)
        if suit is None or not has_top_edge(pixels, region):
            return []
        suits.add(suit)
        rank = read_rank(mask, box, region)
        if rank is None:
            readings.append(Detection(region, None, 0.0))
            continue
        card = (
            rank.symbol + suit if rank.score >= 0.74 and rank.margin >= 0.03 else None
        )
        readings.append(Detection(region, card, round(rank.score, 4)))
    if suits.isdisjoint({"d", "c"}):
        return [Detection(item.region, None, item.similarity) for item in readings]
    return readings


def solid_cards(pixels: np.ndarray) -> list[Detection]:
    mask = cv2.inRange(pixels, (187,) * 3, (255,) * 3)
    boxes = rank_boxes(mask)
    readings = []
    for row in aligned_rows(boxes, pixels.shape[1]):
        group = read_row(pixels, mask, row)
        if group and not any(
            abs(item.region.y - group[0].region.y) < group[0].region.width
            for item in readings
        ):
            readings.extend(group)
    return readings
