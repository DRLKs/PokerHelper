from collections.abc import Iterator

import cv2
import numpy as np

from card_types import Region
from screenshot import InvalidScreenshot
from seat_reader import LAYOUTS, Layout


def stack_centers(pixels: np.ndarray) -> np.ndarray:
    red, green, blue = cv2.split(pixels)
    mask = cv2.inRange(cv2.subtract(green, cv2.max(red, blue)), 6, 80)
    mask &= cv2.inRange(cv2.subtract(green, cv2.min(red, blue)), 6, 80)
    mask &= cv2.inRange(green, 50, 255)
    lines = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, np.ones((3, 15), np.uint8))
    contours, _ = cv2.findContours(lines, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    centers = []
    for contour in contours:
        left, top, width, height = cv2.boundingRect(contour)
        if 6 <= height <= 60 and 1.5 * height <= width <= 9 * height:
            centers.append((left + width / 2, top + height / 2, height))
    return np.asarray(centers).reshape(-1, 3)


def matching_rows(centers: np.ndarray) -> Iterator[tuple[np.ndarray, np.ndarray]]:
    columns, rows, heights = centers.T
    for left, top, height in centers:
        span = columns - left
        matches = (
            (span > 300)
            & (abs(rows - top) < height * 0.4)
            & (abs(heights - height) < height * 0.5)
            & (span > 30 * height)
            & (span < 95 * height)
        )
        for right in centers[matches]:
            yield np.array([left, top]), right[:2]


def fit_region(
    centers: np.ndarray, layout: Layout, left: np.ndarray, right: np.ndarray, row: int
) -> tuple[Region, int] | None:
    anchors = np.asarray(layout.stacks)
    span = anchors[row, 0] - anchors[-row, 0]
    scale = (right[0] - left[0]) / span
    predicted = left + scale * (anchors - anchors[-row])
    distances = np.abs(predicted[:, None] - centers[None, :, :2]).max(axis=2)
    nearest = distances.argmin(axis=1)
    matches = distances.min(axis=1) < layout.stack_height * scale * 0.5
    matched_count = int(matches.sum())
    if matched_count < 2:
        return None
    source = anchors[matches]
    target = centers[nearest[matches], :2]
    centered = source - source.mean(axis=0)
    scale = (centered * (target - target.mean(axis=0))).sum() / (centered**2).sum()
    if abs(scale - 1) < 0.003:
        scale = 1.0
    offset = np.median(target - scale * source, axis=0)
    size = scale * np.array(layout.size)
    return Region(*map(int, np.floor(offset)), *map(round, size)), matched_count


def nearby_edge(
    pixels: np.ndarray, estimate: int, start: int, stop: int, radius: int
) -> int | None:
    limit = pixels.shape[0]
    if abs(estimate) <= radius:
        return 0
    if abs(estimate - limit) <= radius:
        return limit
    strip = pixels[
        estimate - radius - 1 : estimate + radius + 1, max(0, start) : stop : 5
    ]
    difference = np.abs(np.diff(strip.astype(np.int16), axis=0)).max(axis=2)
    edges = np.flatnonzero(np.median(difference, axis=1) >= 12)
    if not len(edges):
        return None
    return estimate + int(edges[np.argmin(abs(edges - radius))]) - radius


def refine_region(pixels: np.ndarray, estimate: Region) -> tuple[Region, int] | None:
    height, width = pixels.shape[:2]
    left, top = estimate.x, estimate.y
    right, bottom = left + estimate.width, top + estimate.height
    radius = max(3, round(estimate.height * 0.005))
    native_size = (estimate.width, estimate.height) in (
        layout.size for layout in LAYOUTS
    )
    if native_size and (estimate.width > width or estimate.height > height):
        return None
    if min(left, top, width - right, height - bottom) < -radius:
        return None
    columns = pixels.transpose(1, 0, 2)
    edges = (
        nearby_edge(columns, left, top, bottom, radius),
        nearby_edge(pixels, top, left, right, radius),
        nearby_edge(columns, right, top, bottom, radius),
        nearby_edge(pixels, bottom, left, right, radius),
    )
    support = sum(edge is not None for edge in edges)
    if support < 2:
        return None
    start, first, end, last = (
        found if found is not None else projected
        for found, projected in zip(edges, (left, top, right, bottom), strict=True)
    )
    if native_size:
        start = min(start, width - estimate.width)
        first = min(first, height - estimate.height)
        return Region(start, first, estimate.width, estimate.height), support
    return Region(start, first, end - start, last - first), support


def projected_regions(centers: np.ndarray) -> dict[Region, int]:
    estimates: dict[Region, int] = {}
    for left, right in matching_rows(centers):
        for layout in LAYOUTS:
            for row in (1, 2):
                fitted = fit_region(centers, layout, left, right, row)
                if fitted is not None:
                    region, matched_count = fitted
                    estimates[region] = max(estimates.get(region, 0), matched_count)
    return estimates


def locate_table(pixels: np.ndarray) -> Region | None:
    centers = stack_centers(pixels)
    if not 2 <= len(centers) <= 128:
        return None
    regions = []
    for estimate, matched_count in projected_regions(centers).items():
        candidate = refine_region(pixels, estimate)
        if candidate is None:
            continue
        region, support = candidate
        if matched_count < 4 and support < 4:
            continue
        regions.append((region, support))
    if not regions:
        return None
    best, support = max(regions, key=lambda item: item[1])
    for region, count in regions:
        if region == best:
            continue
        if (
            abs(region.x - best.x) > best.width * 0.4
            or abs(region.y - best.y) > best.height * 0.4
        ):
            raise InvalidScreenshot("Choose a screenshot with one table.")
        if count == support:
            return None
    return best
