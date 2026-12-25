from functools import cache
from pathlib import Path
from typing import NamedTuple

import cv2
import numpy as np
from PIL import ImageFont

SYMBOLS = "0123456789TJQKAPot$FldbCaisRe"
BANK = Path(__file__).with_name("glyphs.npz")
FONTS = (
    "LiberationSans-Regular.ttf",
    "LiberationSans-Bold.ttf",
    "LiberationSerif-Regular.ttf",
    "LiberationSerif-Bold.ttf",
    "DejaVuSans-Bold.ttf",
    "DejaVuSans.ttf",
    "DejaVuSerif.ttf",
    "DejaVuSerif-Bold.ttf",
)


class Match(NamedTuple):
    symbol: str
    score: float
    margin: float


def render(font: ImageFont.FreeTypeFont, symbol: str) -> np.ndarray:
    mask = font.getmask(symbol, mode="L")
    pixels = np.array(mask, dtype=np.uint8).reshape(mask.size[1], mask.size[0])
    x, y, width, height = cv2.boundingRect(pixels)
    return cv2.resize(
        pixels[y : y + height, x : x + width], (20, 24), interpolation=cv2.INTER_AREA
    )


@cache
def glyphs() -> np.ndarray:
    with np.load(BANK, allow_pickle=False) as data:
        return data["glyphs"].astype(np.float32)


@cache
def patterns(alphabet: str) -> np.ndarray:
    return glyphs()[[SYMBOLS.index(symbol) for symbol in alphabet]]


def identify(mask: np.ndarray, alphabet: str) -> Match:
    scaled = cv2.resize(mask, (20, 24), interpolation=cv2.INTER_AREA)
    distances = np.abs(patterns(alphabet) - scaled).mean(axis=(2, 3)).min(axis=1) / 255
    first, second = distances.argsort()[:2]
    return Match(
        alphabet[first],
        float(1 - distances[first]),
        float(distances[second] - distances[first]),
    )


if __name__ == "__main__":
    fonts = [ImageFont.truetype(filename, 50) for filename in FONTS]
    masks = np.array([[render(font, symbol) for font in fonts] for symbol in SYMBOLS])
    np.savez_compressed(BANK, glyphs=masks)
