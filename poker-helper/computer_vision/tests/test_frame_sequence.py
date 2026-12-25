from __future__ import annotations

import base64
import unittest

from frame_sequence import FrameSequence, capture_sequence_response
from window_capture import CaptureWindow


def complete_observation(hero: list[str], button: int = 2, board: list[str] | None = None) -> dict:
    return {
        "width": 955,
        "height": 689,
        "table_region": {"x": 0, "y": 0, "width": 955, "height": 689},
        "detections": [],
        "raise_to": None,
        "hero_candidate": hero,
        "board_candidate": board,
        "displayed_pot": "350",
        "call": "50",
        "table": {
            "button_seat": button,
            "hero_seat": 3,
            "collected_pot": None,
            "seats": [
                {"stack": "10,000", "bet": "100", "evidence": "cards_visible"},
                {"stack": None, "bet": None, "evidence": "empty"},
                {"stack": "8,000", "bet": "0", "evidence": "dimmed"},
                {"stack": "9,850", "bet": "50", "evidence": "cards_visible"},
                {"stack": "7,200", "bet": "100", "evidence": "cards_visible"},
                {"stack": None, "bet": None, "evidence": "empty"},
            ],
        },
    }


def uncertain_observation(hero: list[str], button: int = 2) -> dict:
    obs = complete_observation(hero, button=button)
    obs["table"]["seats"][0]["evidence"] = "unknown"
    obs["table"]["seats"][0]["stack"] = None
    return obs


class FrameSequenceTests(unittest.TestCase):
    def test_ignores_duplicate_frames_without_reanalyzing(self) -> None:
        calls = 0

        def analyzer(_: bytes) -> dict:
            nonlocal calls
            calls += 1
            return uncertain_observation(["Js", "9d"])

        sequence = FrameSequence(max_attempts=3)
        first = sequence.push(b"frame-1", analyzer=analyzer)
        duplicate = sequence.push(b"frame-1", analyzer=analyzer)
        self.assertEqual(first.status, "retry")
        self.assertEqual(duplicate.status, "duplicate")
        self.assertEqual(calls, 1)
        self.assertEqual(duplicate.attempts, 1)
        self.assertEqual(duplicate.duplicates_skipped, 1)

    def test_retries_until_complete_within_bound(self) -> None:
        observations = {
            b"f1": uncertain_observation(["Js", "9d"]),
            b"f2": complete_observation(["Js", "9d"]),
        }
        sequence = FrameSequence(max_attempts=3)
        first = sequence.push(b"f1", analyzer=observations.__getitem__)
        second = sequence.push(b"f2", analyzer=observations.__getitem__)
        self.assertEqual(first.status, "retry")
        self.assertEqual(second.status, "ready")
        self.assertEqual(second.attempts, 2)
        self.assertEqual(second.image_bytes, b"f2")
        self.assertFalse(second.hand_reset)

    def test_requests_review_after_max_uncertain_attempts(self) -> None:
        sequence = FrameSequence(max_attempts=2)
        first = sequence.push(b"f1", analyzer=lambda _: uncertain_observation(["Js", "9d"]))
        second = sequence.push(b"f2", analyzer=lambda _: uncertain_observation(["Js", "9d"]))
        self.assertEqual(first.status, "retry")
        self.assertEqual(second.status, "review_needed")
        self.assertEqual(second.attempts, 2)

    def test_resets_sequence_across_hand_boundary(self) -> None:
        observations = {
            b"hand1-a": complete_observation(["As", "Kd"], button=2, board=["Ah", "7c", "2d"]),
            b"hand2-a": uncertain_observation(["Qh", "Qd"], button=3),
        }
        sequence = FrameSequence(max_attempts=2)
        first = sequence.push(b"hand1-a", analyzer=observations.__getitem__)
        self.assertEqual(first.status, "ready")

        second = sequence.push(b"hand2-a", analyzer=observations.__getitem__)
        self.assertTrue(second.hand_reset)
        self.assertEqual(second.attempts, 1)
        self.assertEqual(second.status, "retry")
        self.assertEqual(second.observation["hero_candidate"], ["Qh", "Qd"])
        self.assertEqual(second.image_bytes, b"hand2-a")

    def test_capture_sequence_skips_duplicates_and_stops_when_ready(self) -> None:
        frames = iter([b"uncertain", b"uncertain", b"clean"])
        observations = {
            b"uncertain": uncertain_observation(["Js", "9d"]),
            b"clean": complete_observation(["Js", "9d"]),
        }
        window = [CaptureWindow("10", "PokerStars", 0, 0, 955, 689)]
        reply = capture_sequence_response(
            {"version": 1, "id": 4, "window_id": "10", "max_frames": 3, "interval_ms": 0},
            enumerator=lambda: window,
            grabber=lambda _: next(frames),
            analyzer=observations.__getitem__,
            sleeper=lambda _: None,
        )
        self.assertEqual(reply["status"], "ok")
        self.assertEqual(reply["attempts"], 2)
        self.assertEqual(reply["duplicates_skipped"], 1)
        self.assertFalse(reply["needs_review"])
        self.assertFalse(reply["hand_reset"])
        self.assertEqual(base64.b64decode(reply["image"]), b"clean")

    def test_capture_sequence_validates_bounds(self) -> None:
        reply = capture_sequence_response(
            {"version": 1, "id": 5, "window_id": "10", "max_frames": 9},
        )
        self.assertEqual(reply["status"], "error")


if __name__ == "__main__":
    unittest.main()
