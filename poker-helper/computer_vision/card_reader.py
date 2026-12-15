from collections.abc import Iterator
from dataclasses import asdict
from functools import cache
from pathlib import Path

import cv2
import numpy as np
from PIL import Image

from card_types import RANKS, SUITS, Detection, Region
from screenshot import decode_screenshot
from seat_reader import table_observation
from solid_cards import solid_cards
from table_locator import locate_table
from table_text import button_amount, displayed_pot, fold_visible

TEMPLATES = Path(__file__).with_name("card_templates.npz")


def card_regions(pixels: np.ndarray, threshold: int = 172) -> Iterator[Region]:
    white = cv2.inRange(pixels, (threshold,) * 3, (255, 255, 255))
    contours, _ = cv2.findContours(white, cv2.RETR_LIST, cv2.CHAIN_APPROX_SIMPLE)
    for contour in contours:
        x, y, width, height = cv2.boundingRect(contour)
        if width < 38 or not 0.63 * width <= height <= 1.7 * width:
            continue
        if cv2.contourArea(contour) < 0.45 * width * height:
            continue
        outline = np.zeros((height, width), dtype=np.uint8)
        cv2.drawContours(outline, [contour], -1, 1, cv2.FILLED, offset=(-x, -y))
        band = outline[width // 10 : width // 3]
        columns = np.flatnonzero(band.sum(axis=0) > len(band) * 0.6)
        if columns.size == 0:
            continue
        left, right = int(columns[0]), int(columns[-1])
        trimmed_width = right - left + 1
        if trimmed_width >= width - 1 or trimmed_width - 1 < 0.8 * width:
            yield Region(x, y, width, height)
        else:
            yield Region(x + left, y, trimmed_width, height)


def glyph(patch: np.ndarray, threshold: int = 145) -> np.ndarray | None:
    ink = cv2.threshold(patch, threshold, 255, cv2.THRESH_BINARY_INV)[1]
    x, y, width, height = cv2.boundingRect(ink)
    if width < patch.shape[1] * 0.45 or height < patch.shape[0] * 0.5:
        return None
    return cv2.resize(
        ink[y : y + height, x : x + width], (20, 24), interpolation=cv2.INTER_AREA
    )


def corner_symbols(
    pixels: np.ndarray, region: Region, *, retry: bool = False
) -> tuple[np.ndarray, np.ndarray, np.ndarray] | None:
    x, y, width = region.x, region.y, region.width
    corner = pixels[y : y + round(width * 0.69), x : x + round(width * 0.31)]
    if corner.shape[0] < width * 0.66:
        return None
    darkness = np.min(corner, axis=2)
    normalized = cv2.resize(darkness, (31, 69))
    rank = glyph(normalized[6 if retry else 3 : 41, 3:30], 115 if retry else 145)
    suit = glyph(normalized[42:69, 4:30], 115 if retry else 145)
    if rank is None or suit is None:
        return None
    suit_pixels = corner[
        round(0.44 * width) :, round(0.06 * width) : round(0.27 * width)
    ]
    ink = suit_pixels[np.min(suit_pixels, axis=2) < 145]
    if len(ink) == 0:
        return None
    return rank, suit, np.mean(ink, axis=0)


@cache
def templates() -> tuple[np.ndarray, np.ndarray]:
    with np.load(TEMPLATES, allow_pickle=False) as data:
        return data["ranks"].astype(np.float32), data["suits"].astype(np.float32)


def match(
    symbol: np.ndarray, patterns: np.ndarray, labels: str
) -> tuple[str, float, float]:
    distances = np.mean(np.abs(patterns - symbol), axis=(1, 2)) / 255
    first, second = distances.argsort()[:2]
    return (
        labels[first],
        float(1 - distances[first]),
        float(distances[second] - distances[first]),
    )


def match_suit(
    symbol: np.ndarray, color: np.ndarray, patterns: np.ndarray
) -> tuple[str, float, float]:
    red, green, blue = color
    if green > max(red, blue) + 32:
        allowed = "c"
    elif blue > max(red, green) + 32:
        allowed = "d"
    elif red > max(green, blue) + 32:
        allowed = "hd"
    else:
        allowed = "sc"
    if len(allowed) == 1:
        distance = np.mean(np.abs(patterns[SUITS.index(allowed)] - symbol)) / 255
        return allowed, float(1 - distance), 1.0
    return match(symbol, patterns[[SUITS.index(key) for key in allowed]], allowed)


def read_face(
    pixels: np.ndarray, region: Region, *, retry: bool = False
) -> Detection | None:
    symbols = corner_symbols(pixels, region, retry=retry)
    if symbols is None:
        return None
    ranks, suits = templates()
    rank, rank_score, rank_margin = match(symbols[0], ranks, RANKS)
    suit, suit_score, suit_margin = match_suit(symbols[1], symbols[2], suits)
    certain = (
        rank_score >= (0.84 if retry else 0.71)
        and suit_score >= 0.78
        and rank_margin >= (0.06 if retry else 0.045)
        and suit_margin >= 0.015
    )
    return Detection(
        region, rank + suit if certain else None, round(min(rank_score, suit_score), 4)
    )


def recover_faces(pixels: np.ndarray, readings: list[Detection]) -> None:
    for threshold in (140, 225):
        for region in card_regions(pixels, threshold):
            if any(
                abs(item.region.x - region.x) < 0.45 * region.width
                and abs(item.region.y - region.y) < 0.45 * region.width
                for item in readings
            ):
                continue
            if not any(
                abs(item.region.width - region.width) < 0.15 * region.width
                and item.card
                for item in readings
            ):
                continue
            recovered = read_face(pixels, region, retry=True)
            if recovered and recovered.card:
                readings.append(recovered)


def detect_cards(pixels: np.ndarray) -> list[Detection]:
    readings = []
    for region in card_regions(pixels):
        detection = read_face(pixels, region)
        if detection is None:
            continue
        if detection.card is None:
            retry = read_face(pixels, region, retry=True)
            if retry and retry.card:
                detection = retry
        readings.append(detection)
    if sum(item.card is not None for item in readings) >= 2:
        recover_faces(pixels, readings)
    readings.extend(solid_cards(pixels))
    return sorted(readings, key=lambda reading: reading.region.x)


def read_cards(image: Image.Image) -> list[Detection]:
    return detect_cards(
        np.asarray(image if image.mode == "RGB" else image.convert("RGB"))
    )


def board_candidate(detections: list[Detection]) -> list[str] | None:
    faces = sorted(
        (item for item in detections if item.region.height >= 1.15 * item.region.width),
        key=lambda item: item.region.x,
    )
    if not 3 <= len(faces) <= 5:
        return None
    visible = [item.card for item in detections if item.card]
    first = faces[0].region
    cards = []
    previous = None
    for face in faces:
        box = face.region
        if face.card is None or visible.count(face.card) != 1:
            return None
        if abs(box.y - first.y) > 0.25 * first.width:
            return None
        if abs(box.width - first.width) > 0.15 * first.width:
            return None
        if previous and not 0.9 <= (box.x - previous.x) / first.width <= 1.25:
            return None
        cards.append(face.card)
        previous = box
    return cards


def hero_candidate(
    detections: list[Detection], size: tuple[int, int], fold_visible: bool
) -> list[str] | None:
    if not fold_visible:
        return None
    width, height = size
    pair = sorted(
        (
            item
            for item in detections
            if 0.52 * height < item.region.y < 0.8 * height
            and abs(item.region.x + item.region.width / 2 - width / 2)
            < item.region.width * 1.1
        ),
        key=lambda item: item.region.x,
    )
    if len(pair) != 2:
        return None
    first, second = pair
    if first.card is None or second.card is None:
        return None
    left, right = first.region, second.region
    if (
        abs(left.y - right.y) > 0.12 * left.width
        or abs(left.width - right.width) > 0.12 * left.width
    ):
        return None
    if not 0.9 * left.width <= right.x - left.x <= 1.2 * left.width:
        return None
    if any(item.region.height >= 1.15 * item.region.width for item in pair):
        return None
    visible = [item.card for item in detections if item.card]
    if visible.count(first.card) != 1 or visible.count(second.card) != 1:
        return None
    return [first.card, second.card]


def screenshot_detection(item: Detection, table: Region | None) -> dict:
    result = asdict(item)
    if table is not None:
        result["region"]["x"] += table.x
        result["region"]["y"] += table.y
    return result


def analyze_cards(data: bytes) -> dict:
    image = decode_screenshot(data)
    pixels = np.asarray(image)
    region = locate_table(pixels)
    if region is not None:
        pixels = pixels[
            region.y : region.y + region.height, region.x : region.x + region.width
        ]
    detections = detect_cards(pixels)
    fold = fold_visible(pixels)
    hero = hero_candidate(detections, (pixels.shape[1], pixels.shape[0]), fold)
    return {
        "width": image.width,
        "height": image.height,
        "board_candidate": board_candidate(detections),
        "hero_candidate": hero,
        "table_region": asdict(region) if region else None,
        "table": table_observation(pixels, hero is not None) if region else None,
        "displayed_pot": displayed_pot(pixels),
        "call": button_amount(pixels, 0.69, 0.81, "Call") if fold else None,
        "raise_to": button_amount(pixels, 0.85, 0.98, "RaiseTo") if fold else None,
        "detections": [screenshot_detection(item, region) for item in detections],
    }


if __name__ == "__main__":
    import argparse
    import json

    from screenshot import MAX_BYTES

    parser = argparse.ArgumentParser(
        description="Locate visible cards in a saved screenshot."
    )
    parser.add_argument("screenshot", type=Path)
    arguments = parser.parse_args()
    try:
        with arguments.screenshot.open("rb") as source:
            print(json.dumps(analyze_cards(source.read(MAX_BYTES + 1))))
    except (OSError, ValueError) as error:
        parser.error(str(error))
