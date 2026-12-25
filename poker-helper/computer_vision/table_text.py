import re
from collections.abc import Iterator

import cv2
import numpy as np

from glyph_bank import identify, patterns


def runs(active: np.ndarray) -> Iterator[tuple[int, int]]:
    edges = np.flatnonzero(np.diff(active.astype(np.int8), prepend=0, append=0))
    return zip(edges[::2], edges[1::2], strict=True)


def symbols(line: np.ndarray, threshold: int) -> list[np.ndarray]:
    result = []
    for left, right in runs(line.max(axis=0) > threshold):
        patch = line[:, left:right]
        _, top, _, height = cv2.boundingRect((patch > threshold).astype(np.uint8))
        result.append(patch[top : top + height])
    return result


def similarity(patch: np.ndarray, letter: str) -> float:
    resized = cv2.resize(patch, (20, 24), interpolation=cv2.INTER_AREA)
    distances = np.abs(patterns(letter)[0] - resized).mean(axis=(1, 2))
    return float(1 - distances.min() / 255)


def button_lines(
    pixels: np.ndarray, left: float, right: float, threshold: int
) -> list[np.ndarray]:
    height, width = pixels.shape[:2]
    action = pixels[
        round(height * 0.89) :, round(width * left) : round(width * right)
    ].min(axis=2)
    if action.size == 0:
        return []
    return [
        action[top:bottom]
        for top, bottom in runs(action.max(axis=1) > threshold)
        if bottom - top >= 9
    ]


def matches_label(line: np.ndarray, threshold: int, word: str) -> bool:
    letters = symbols(line, threshold)
    return len(letters) == len(word) and all(
        similarity(patch, char) > 0.71
        for patch, char in zip(letters, word, strict=True)
    )


def fold_visible(pixels: np.ndarray) -> bool:
    return any(
        matches_label(line, 130, "Fold")
        for line in button_lines(pixels, 0.51, 0.61, 130)
    )


def amount_character(patch: np.ndarray, height: int) -> str | None:
    rows, cols = patch.shape
    if rows < height * 0.5:
        if cols > height * 0.4:
            return None
        return "," if rows > cols else "."
    if not height * 0.65 <= rows <= height * 1.35 or cols > height * 1.1:
        return None
    match = identify(patch, "0123456789$b")
    if match.symbol == "$" and match.score > 0.66:
        return "$"
    if (
        cols < height * 0.43
        and (patch[rows // 3 :, -1] > 150).all()
        and patch[: rows // 3, 0].max() > 150
    ):
        return "1"
    if match.symbol == "1" and cols > height * 0.7:
        return None
    if match.score < 0.695 or match.margin < 0.014:
        return None
    return match.symbol


def pot_line(line: np.ndarray, threshold: int) -> str | None:
    letters = symbols(line, threshold)
    if not 5 <= len(letters) <= 22:
        return None
    height = len(letters[0])
    if height < 7 or similarity(letters[0], "P") < 0.72:
        return None
    if letters[1].shape[1] > height:
        joined = letters[1]
        cut = round(joined.shape[1] * 0.6)
        letters[1:2] = [joined[:, :cut], joined[:, cut:]]
    if similarity(letters[1], "o") < 0.68 or similarity(letters[2], "t") < 0.62:
        return None
    colon = letters[3]
    if (
        colon.shape[1] > 0.32 * height
        or len(list(runs(colon.max(axis=1) > threshold))) != 2
    ):
        return None
    return read_amount(letters[4:], height)


def read_amount(letters: list[np.ndarray], height: int) -> str | None:
    amount = ""
    for patch in letters:
        symbol = amount_character(patch, height)
        if symbol is None:
            return None
        amount += symbol
    if re.fullmatch(
        r"(?!\$.*bb)\$?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d{1,2})?(?:bb)?", amount
    ):
        return amount
    return None


def consensus(candidates: list[str]) -> str | None:
    if len(candidates) >= 2 and len(set(candidates)) == 1:
        return candidates[0]
    return None


def button_amount(
    pixels: np.ndarray, left: float, right: float, label: str
) -> str | None:
    candidates = []
    for threshold in (110, 130, 150):
        lines = button_lines(pixels, left, right, threshold)
        if len(lines) != 2 or not matches_label(lines[0], threshold, label):
            continue
        amount = read_amount(symbols(lines[1], threshold), len(lines[1]))
        if amount:
            candidates.append(amount)
    return consensus(candidates)


def displayed_pot(pixels: np.ndarray) -> str | None:
    height, width = pixels.shape[:2]
    area = pixels[
        round(height * 0.24) : round(height * 0.48),
        round(width * 0.42) : round(width * 0.58),
    ].min(axis=2)
    if area.size == 0:
        return None
    candidates = []
    for threshold in (110, 120, 130, 140, 150, 160):
        for top, bottom in runs(area.max(axis=1) > threshold):
            if not 7 <= bottom - top <= width * 0.03:
                continue
            amount = pot_line(area[top:bottom], threshold)
            if amount:
                candidates.append(amount)
    return consensus(candidates)
