import argparse
import csv
from collections import Counter, defaultdict
from pathlib import Path
from time import perf_counter

import numpy as np

from card_reader import (
    RANKS,
    SUITS,
    TEMPLATES,
    Region,
    card_regions,
    corner_symbols,
    read_cards,
    templates,
)
from screenshot import decode_screenshot

DATASET = Path(__file__).parent / "RoboFlowDataset"


def examples(split):
    labels = defaultdict(list)
    with (DATASET / "anotaciones/cards.csv").open() as source:
        for row in csv.DictReader(source):
            if row["split"] != split:
                continue
            x, y, right, bottom = (
                int(row[key]) for key in ("xmin", "ymin", "xmax", "ymax")
            )
            labels[row["filename"]].append(
                (Region(x, y, right - x, bottom - y), row["card"])
            )
    for filename, boxes in labels.items():
        yield DATASET / split / filename, boxes


def nearest(region, labels):
    def distance(label):
        box = label[0]
        return max(abs(box.x - region.x), abs(box.y - region.y))

    return min(
        (label for label in labels if distance(label) < region.width * 0.2),
        key=distance,
        default=None,
    )


def build_templates():
    samples = defaultdict(list)
    for path, labels in examples("train"):
        pixels = np.asarray(decode_screenshot(path.read_bytes()))
        for region in card_regions(pixels):
            label = nearest(region, labels)
            if label is None or region.width < 80:
                continue
            symbols = corner_symbols(pixels, region)
            if symbols is not None:
                for key, symbol in zip(label[1], symbols[:2], strict=True):
                    samples[key].append(symbol)

    def patterns(keys):
        return np.stack([np.median(samples[key], axis=0) for key in keys]).astype(
            np.uint8
        )

    np.savez_compressed(TEMPLATES, ranks=patterns(RANKS), suits=patterns(SUITS))


def label_reviews(split):
    reviews = defaultdict(list)
    with (DATASET.parent / "tests/label_reviews.csv").open() as source:
        for row in csv.DictReader(source):
            if row["split"] == split:
                box = Region(*(int(row[key]) for key in ("x", "y", "width", "height")))
                reviews[row["filename"]].append((box, row["original"], row["reviewed"]))
    return reviews


def apply_reviews(labels, reviews):
    revised = labels.copy()
    for box, original, reviewed in reviews:
        if original:
            revised.remove((box, original))
        if reviewed:
            revised.append((box, reviewed))
    return revised


def evaluate(labels, detections):
    remaining = labels.copy()
    counts = Counter()
    for detection in detections:
        label = nearest(detection.region, remaining)
        if label is None:
            if detection.card:
                counts["extra"] += 1
            continue
        remaining.remove(label)
        if detection.card is None:
            counts["uncertain"] += 1
        elif detection.card == label[1]:
            counts["correct"] += 1
        else:
            counts["wrong"] += 1
    counts["missed"] += len(remaining)
    if counts["correct"] == len(labels) and not counts["extra"]:
        counts["exact_frames"] += 1
    return counts


def benchmark(split):
    reviews = label_reviews(split)
    results = {"original": Counter(), "reviewed": Counter()}
    timings = []
    templates()
    for path, labels in examples(split):
        data = path.read_bytes()
        start = perf_counter()
        detections = read_cards(decode_screenshot(data))
        timings.append((perf_counter() - start) * 1000)
        revised = apply_reviews(labels, reviews.pop(path.name, []))
        results["original"].update(evaluate(labels, detections))
        results["reviewed"].update(evaluate(revised, detections))
    if reviews:
        raise ValueError(f"Unmatched reviews for {list(reviews)}")
    median, p95 = np.percentile(timings, [50, 95])
    print(f"{split} {len(timings)} frames, median {median:.1f} ms, p95 {p95:.1f} ms")
    for name, counts in results.items():
        fields = ("correct", "wrong", "uncertain", "missed", "extra", "exact_frames")
        print(name, *(f"{field}={counts[field]}" for field in fields))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--rebuild",
        action="store_true",
        help="Regenerate templates from training data.",
    )
    args = parser.parse_args()
    if args.rebuild:
        build_templates()
    for split_name in ("valid", "test"):
        benchmark(split_name)
