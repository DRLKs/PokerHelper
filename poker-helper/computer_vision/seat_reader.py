from dataclasses import dataclass

import cv2
import numpy as np

from table_text import consensus, read_amount, symbols

Point = tuple[int, int]


@dataclass(frozen=True)
class Layout:
    size: Point
    stacks: tuple[Point, ...]
    bets: tuple[Point, ...]
    card_backs: tuple[Point, ...]
    stack_height: int
    amount_height: int
    middle: Point | None = None


LAYOUTS = (
    Layout(
        (955, 689),
        ((455, 135), (831, 198), (862, 403), (501, 523), (94, 403), (125, 198)),
        ((541, 172), (668, 213), (690, 375), (451, 413), (264, 375), (285, 213)),
        ((478, 79), (808, 142), (838, 346), (478, 451), (117, 346), (148, 142)),
        12,
        10,
    ),
    Layout(
        (828, 570),
        ((392, 82), (747, 151), (747, 331), (434, 431), (83, 331), (83, 151)),
        ((469, 129), (595, 159), (615, 308), (386, 316), (215, 308), (234, 159)),
        ((414, 35), (726, 103), (726, 282), (414, 350), (103, 282), (103, 103)),
        11,
        10,
        (387, 286),
    ),
    Layout(
        (1919, 835),
        ((925, 182), (1509, 282), (1554, 599), (997, 786), (366, 599), (412, 282)),
        ((1072, 241), (1250, 311), (1300, 557), (905, 640), (620, 557), (676, 311)),
        ((959, 95), (1471, 194), (1520, 510), (959, 698), (400, 510), (447, 194)),
        18,
        16,
        (959, 532),
    ),
)


def crop(
    pixels: np.ndarray, center: Point, half_width: int, half_height: int
) -> np.ndarray:
    column, row = center
    return pixels[
        row - half_height : row + half_height, column - half_width : column + half_width
    ]


def stack_text(strip: np.ndarray, height: int) -> tuple[str | None, bool]:
    green = strip[:, :, 1]
    background = float(np.median(green))
    peak = float(np.percentile(green, 99))
    if peak - background < 45:
        return None, False
    bright = green > background + 0.65 * (peak - background)
    if np.median(strip[:, :, 1][bright].astype(float) - strip[:, :, 2][bright]) < 7:
        return None, False
    contrast = np.clip(
        (green.astype(float) - background) * 255 / (peak - background), 0, 255
    ).astype(np.uint8)
    return amount_in(contrast, height), peak < 165


def amount_in(contrast: np.ndarray, height: int) -> str | None:
    candidates = []
    for threshold in (85, 105, 125, 145, 155, 165, 175, 185):
        letters = symbols(contrast, threshold)
        if not letters or len(letters) > 16:
            continue
        amount = read_amount(letters, height)
        if amount is not None:
            candidates.append(amount)
    return consensus(candidates)


def stack_readings(pixels: np.ndarray, layout: Layout):
    height = layout.stack_height
    return [
        stack_text(
            crop(pixels, point, round(height * 3.5), round(height * 0.75)), height
        )
        for point in layout.stacks
    ]


def bet_text(pixels: np.ndarray, point: Point, height: int) -> str | None:
    patch = crop(pixels, point, round(height * 3.5), round(height * 0.8))
    region = patch.min(axis=2)
    if region.max() < 75:
        felt = crop(pixels, point, 2 * height, round(height * 0.8))
        if np.median(felt[:, :, 1]) < 4 or np.ptp(felt, axis=(0, 1)).max() > 25:
            return None
        return "0"
    center = region.shape[1] // 2
    active = np.flatnonzero(region.max(axis=0) > 100)
    if not len(active):
        return None
    for separation in (0.55, 0.3):
        parts = np.split(
            active, np.flatnonzero(np.diff(active) > height * separation) + 1
        )
        groups = [
            part
            for part in parts
            if abs((part[0] + part[-1]) / 2 - center) < height * 0.55
        ]
        if len(groups) != 1:
            continue
        group = groups[0]
        if group[0] > 0 and group[-1] < region.shape[1] - 1:
            return amount_in(region[:, group[0] : group[-1] + 1], height)
    return None


def covered_cards(pixels: np.ndarray, point: Point, height: int) -> bool:
    for side in (-1, 1):
        center = (point[0] + side * height * 2, point[1])
        patch = crop(pixels, center, height, height // 2)
        color = np.median(patch, axis=(0, 1))
        if max(color) - min(color) < 26 or max(color) < 75:
            return False
        above = crop(pixels, (center[0], center[1] - height * 2), height, height // 2)
        if np.max(np.abs(color - np.median(above, axis=(0, 1)))) < 30:
            return False
    return True


def marker_centers(
    mask: np.ndarray, height: int, ink: np.ndarray, minimum: float, maximum: float
):
    contours, _ = cv2.findContours(
        mask.astype(np.uint8), cv2.RETR_LIST, cv2.CHAIN_APPROX_SIMPLE
    )
    for contour in contours:
        column, row, width, rows = cv2.boundingRect(contour)
        if (
            not 1.65 * height <= width <= 2.8 * height
            or not 0.72 * width <= rows <= 1.1 * width
        ):
            continue
        if not 0.6 <= cv2.contourArea(contour) / (width * rows) <= 0.87:
            continue
        ink_fraction = ink[row : row + rows, column : column + width].mean()
        if minimum < ink_fraction < maximum:
            yield column + width / 2, row + rows / 2


def dealer_marker(pixels: np.ndarray, layout: Layout) -> int | None:
    height = layout.stack_height
    red, green, blue = cv2.split(pixels)
    dark_green = cv2.subtract(green, cv2.max(red, blue)) > 55
    white = cv2.min(red, cv2.min(green, blue)) > 135
    dark_ink = cv2.max(red, cv2.max(green, blue)) < 60
    red_ink = cv2.subtract(red, green) > 65
    centers = (
        *marker_centers(dark_green, height, dark_ink, 0.15, 0.5),
        *marker_centers(white, height, red_ink, 0.16, 0.42),
    )
    seats = set()
    for center in centers:
        distance = np.linalg.norm(np.array(layout.stacks) - center, axis=1)
        if distance.min() < height * 14:
            seats.add(int(distance.argmin()))
    return seats.pop() if len(seats) == 1 else None


def empty_seat_strip(strip: np.ndarray) -> bool:
    green = strip[:, :, 1]
    peak = float(np.percentile(green, 99))
    background = float(np.median(green))
    if peak - background >= 30:
        return False
    return float(np.ptp(strip, axis=(0, 1)).max()) <= 45


def table_observation(pixels: np.ndarray, hero_visible: bool) -> dict | None:
    height, width = pixels.shape[:2]
    full_candidates = []
    short_candidates = []
    for layout in LAYOUTS:
        if abs(width / height / (layout.size[0] / layout.size[1]) - 1) > 0.09:
            continue
        scaled = cv2.resize(pixels, layout.size, interpolation=cv2.INTER_AREA)
        stacks = stack_readings(scaled, layout)
        readable = sum(stack is not None for stack, _ in stacks)
        if readable >= 4:
            full_candidates.append((readable, layout, scaled, stacks, dealer_marker(scaled, layout)))
        elif readable >= 2:
            button = dealer_marker(scaled, layout)
            if hero_visible or button is not None:
                short_candidates.append((readable, layout, scaled, stacks, button))
    pool = full_candidates or short_candidates
    if not pool:
        return None
    best_count = max(item[0] for item in pool)
    best = [item for item in pool if item[0] == best_count]
    if len(best) > 1:
        aspect = width / height
        close = [
            item
            for item in best
            if abs(aspect / (item[1].size[0] / item[1].size[1]) - 1) < 0.02
        ]
        if len(close) == 1:
            best = close
    if len(best) != 1:
        return None
    _, layout, image, stacks, button = best[0]
    seats = []
    for index, (stack, dimmed) in enumerate(stacks):
        bet = bet_text(image, layout.bets[index], layout.amount_height)
        has_cards = (index == 3 and hero_visible) or covered_cards(
            image, layout.card_backs[index], layout.stack_height
        )
        evidence = "unknown"
        if stack is not None:
            if dimmed:
                evidence = "dimmed"
            elif has_cards:
                evidence = "cards_visible"
            else:
                evidence = "occupied"
        elif not has_cards and bet in (None, "0"):
            strip = crop(
                image,
                layout.stacks[index],
                round(layout.stack_height * 3.5),
                round(layout.stack_height * 0.75),
            )
            if empty_seat_strip(strip):
                evidence = "empty"
                bet = None
        seats.append(
            {
                "stack": stack,
                "bet": bet,
                "evidence": evidence,
            }
        )
    return {
        "button_seat": button,
        "hero_seat": 3 if hero_visible else None,
        "seats": seats,
        "collected_pot": bet_text(image, layout.middle, layout.amount_height)
        if layout.middle
        else None,
    }
