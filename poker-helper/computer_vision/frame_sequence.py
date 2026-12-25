from __future__ import annotations

import base64
from dataclasses import dataclass
import hashlib
import time
from typing import Callable

from card_reader import analyze_cards
from window_capture import (
    PROTOCOL_VERSION,
    CaptureError,
    CaptureWindow,
    capture_window_session,
    grab_window_png,
    list_windows,
)

DEFAULT_MAX_FRAMES = 3
MAX_ALLOWED_FRAMES = 5
DEFAULT_INTERVAL_MS = 150
MAX_INTERVAL_MS = 1000


def frame_fingerprint(raw_bytes: bytes) -> str:
    return hashlib.sha256(raw_bytes).hexdigest()


def is_hand_boundary(previous: dict, current: dict) -> bool:
    prev_hero = previous.get("hero_candidate")
    curr_hero = current.get("hero_candidate")
    if prev_hero and curr_hero and prev_hero != curr_hero:
        return True

    prev_table = previous.get("table")
    curr_table = current.get("table")
    if prev_table and curr_table:
        prev_button = prev_table.get("button_seat")
        curr_button = curr_table.get("button_seat")
        if prev_button is not None and curr_button is not None and prev_button != curr_button:
            return True

    prev_board = previous.get("board_candidate") or []
    curr_board = current.get("board_candidate") or []
    if prev_board and curr_board:
        if len(curr_board) < len(prev_board):
            return True
        if curr_board[: len(prev_board)] != prev_board:
            return True
    elif prev_board and not curr_board and curr_table is not None:
        return True

    return False


def has_uncertainty(observation: dict) -> bool:
    table = observation.get("table")
    if not table:
        return True
    if not observation.get("hero_candidate"):
        return True
    if not observation.get("displayed_pot"):
        return True
    if observation.get("call") is None:
        return True
    if table.get("button_seat") is None or table.get("hero_seat") is None:
        return True
    for seat in table.get("seats", ()):
        evidence = seat.get("evidence")
        if evidence == "unknown":
            return True
        if evidence != "empty" and (seat.get("stack") is None or seat.get("bet") is None):
            return True
    return False


def observation_score(observation: dict) -> int:
    score = 0
    if observation.get("hero_candidate"):
        score += 4
    if observation.get("displayed_pot"):
        score += 3
    if observation.get("call") is not None:
        score += 3
    table = observation.get("table")
    if not table:
        return score
    score += 5
    if table.get("button_seat") is not None:
        score += 2
    if table.get("hero_seat") is not None:
        score += 2
    for seat in table.get("seats", ()):
        evidence = seat.get("evidence")
        if evidence == "empty":
            score += 2
        elif evidence != "unknown":
            score += 1
            if seat.get("stack") is not None:
                score += 1
            if seat.get("bet") is not None:
                score += 1
    return score


@dataclass
class SequenceOutcome:
    status: str
    observation: dict | None
    image_bytes: bytes | None
    attempts: int
    duplicates_skipped: int
    hand_reset: bool


class FrameSequence:
    """Tracks a bounded sequence of captured frames for one hand."""

    def __init__(self, max_attempts: int = DEFAULT_MAX_FRAMES) -> None:
        self.max_attempts = max(1, min(max_attempts, MAX_ALLOWED_FRAMES))
        self._last_fingerprint: str | None = None
        self._last_observation: dict | None = None
        self._best_observation: dict | None = None
        self._best_image: bytes | None = None
        self._best_score: int = -1
        self.attempts: int = 0
        self.duplicates_skipped: int = 0
        self.hand_reset: bool = False

    def _reset_hand(self) -> None:
        self._best_observation = None
        self._best_image = None
        self._best_score = -1
        self.attempts = 0
        self.hand_reset = True

    def push(
        self,
        raw_bytes: bytes,
        analyzer: Callable[[bytes], dict] = analyze_cards,
    ) -> SequenceOutcome:
        fingerprint = frame_fingerprint(raw_bytes)
        if fingerprint == self._last_fingerprint:
            self.duplicates_skipped += 1
            return SequenceOutcome(
                status="duplicate",
                observation=self._best_observation,
                image_bytes=self._best_image,
                attempts=self.attempts,
                duplicates_skipped=self.duplicates_skipped,
                hand_reset=self.hand_reset,
            )

        self._last_fingerprint = fingerprint
        observation = analyzer(raw_bytes)
        if self._last_observation is not None and is_hand_boundary(
            self._last_observation, observation
        ):
            self._reset_hand()
        self._last_observation = observation
        self.attempts += 1

        score = observation_score(observation)
        if score >= self._best_score:
            self._best_score = score
            self._best_observation = observation
            self._best_image = raw_bytes

        if not has_uncertainty(observation):
            return SequenceOutcome(
                status="ready",
                observation=observation,
                image_bytes=raw_bytes,
                attempts=self.attempts,
                duplicates_skipped=self.duplicates_skipped,
                hand_reset=self.hand_reset,
            )

        status = "review_needed" if self.attempts >= self.max_attempts else "retry"
        return SequenceOutcome(
            status=status,
            observation=self._best_observation,
            image_bytes=self._best_image,
            attempts=self.attempts,
            duplicates_skipped=self.duplicates_skipped,
            hand_reset=self.hand_reset,
        )


def capture_sequence_response(
    command: dict,
    enumerator: Callable[[], list[CaptureWindow]] | None = None,
    grabber: Callable[[CaptureWindow], bytes] | None = None,
    analyzer: Callable[[bytes], dict] = analyze_cards,
    sleeper: Callable[[float], None] = time.sleep,
) -> dict:
    """Handle a version 1 `capture_window_sequence` sidecar request."""
    response = {"version": PROTOCOL_VERSION, "id": command.get("id")}
    if command.get("version") != PROTOCOL_VERSION:
        return {**response, "status": "error", "error": "Unsupported capture request version."}
    window_id = command.get("window_id")
    if not isinstance(window_id, str) or not window_id.strip():
        return {**response, "status": "error", "error": "Select a window before capturing."}

    raw_max = command.get("max_frames", DEFAULT_MAX_FRAMES)
    raw_interval = command.get("interval_ms", DEFAULT_INTERVAL_MS)
    if not isinstance(raw_max, int) or not 1 <= raw_max <= MAX_ALLOWED_FRAMES:
        return {**response, "status": "error", "error": "Choose between 1 and 5 capture frames."}
    if not isinstance(raw_interval, int) or not 0 <= raw_interval <= MAX_INTERVAL_MS:
        return {**response, "status": "error", "error": "Choose an interval up to 1000 ms."}

    resolve_windows = enumerator or list_windows
    capture_png = grabber or grab_window_png
    sequence = FrameSequence(max_attempts=raw_max)
    max_polls = raw_max * 2
    outcome: SequenceOutcome | None = None

    try:
        windows = resolve_windows()
        target = next((window for window in windows if window.window_id == window_id), None)
        if target is None:
            raise CaptureError("The selected window is no longer available or is minimized.")
        with capture_window_session(target, sleeper=sleeper):
            for poll in range(max_polls):
                if poll > 0:
                    if raw_interval > 0:
                        sleeper(raw_interval / 1000.0)
                    windows = resolve_windows()
                    target = next(
                        (window for window in windows if window.window_id == window_id), None
                    )
                    if target is None:
                        raise CaptureError(
                            "The selected window is no longer available or is minimized."
                        )
                png_bytes = capture_png(target)
                outcome = sequence.push(png_bytes, analyzer=analyzer)
                if outcome.status in ("ready", "review_needed"):
                    break
    except (CaptureError, ValueError) as error:
        return {**response, "status": "error", "error": str(error)}

    if outcome is None or outcome.observation is None or outcome.image_bytes is None:
        return {**response, "status": "error", "error": "No frame was captured from the window."}

    encoded = base64.b64encode(outcome.image_bytes).decode("ascii")
    return {
        **response,
        "status": "ok",
        "image": encoded,
        "attempts": outcome.attempts,
        "duplicates_skipped": outcome.duplicates_skipped,
        "hand_reset": outcome.hand_reset,
        "needs_review": outcome.status != "ready",
        **outcome.observation,
    }
