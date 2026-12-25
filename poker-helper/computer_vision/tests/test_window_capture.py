from __future__ import annotations

import base64
from io import BytesIO
from pathlib import Path
import unittest
from unittest.mock import patch

from PIL import Image

import cv_sidecar
from window_capture import (
    CaptureError,
    CaptureWindow,
    _clip_to_virtual_screen,
    capture_window_response,
    list_windows_response,
)

REFERENCES = Path(__file__).resolve().parent.parent / "images" / "references"


def solid_png(width: int = 320, height: int = 240) -> bytes:
    buffer = BytesIO()
    Image.new("RGB", (width, height), (24, 92, 60)).save(buffer, format="PNG")
    return buffer.getvalue()


class WindowCaptureTests(unittest.TestCase):
    def test_rejects_unsupported_protocol_version(self) -> None:
        listed = list_windows_response({"version": 2, "id": 7})
        self.assertEqual(listed["status"], "error")
        self.assertEqual(listed["id"], 7)

        captured = capture_window_response({"version": 2, "id": 8, "window_id": "101"})
        self.assertEqual(captured["status"], "error")
        self.assertEqual(captured["id"], 8)

    def test_lists_windows_with_ids_and_dimensions(self) -> None:
        sample = [
            CaptureWindow("101", "PokerStars - Table 1", 10, 20, 960, 700),
            CaptureWindow("202", "Browser", 0, 0, 1280, 800),
        ]
        reply = list_windows_response({"version": 1, "id": 3}, enumerator=lambda: sample)
        self.assertEqual(reply["status"], "ok")
        self.assertEqual(reply["id"], 3)
        self.assertEqual(
            reply["windows"],
            [
                {"id": "101", "title": "PokerStars - Table 1", "width": 960, "height": 700},
                {"id": "202", "title": "Browser", "width": 1280, "height": 800},
            ],
        )

    def test_reports_missing_or_closed_window(self) -> None:
        sample = [CaptureWindow("101", "Table 1", 0, 0, 800, 600)]
        missing = capture_window_response(
            {"version": 1, "id": 4, "window_id": "999"},
            enumerator=lambda: sample,
            grabber=lambda _: solid_png(),
        )
        self.assertEqual(missing["status"], "error")
        self.assertIn("no longer available", missing["error"])

        empty_id = capture_window_response(
            {"version": 1, "id": 5, "window_id": "  "},
            enumerator=lambda: sample,
            grabber=lambda _: solid_png(),
        )
        self.assertEqual(empty_id["status"], "error")

    def test_propagates_capture_permission_or_display_errors(self) -> None:
        def fail_list() -> list[CaptureWindow]:
            raise CaptureError("Wayland without X11 display access cannot list or capture windows.")

        reply = list_windows_response({"version": 1, "id": 6}, enumerator=fail_list)
        self.assertEqual(reply["status"], "error")
        self.assertIn("Wayland", reply["error"])

    def test_clips_partially_offscreen_window_and_rejects_fully_offscreen(self) -> None:
        virtual = {"left": 0, "top": 0, "width": 1920, "height": 1080}
        clipped = _clip_to_virtual_screen(
            CaptureWindow("1", "Edge", -20, 10, 800, 600),
            virtual,
        )
        self.assertEqual(clipped, (0, 10, 780, 600))

        with self.assertRaises(CaptureError):
            _clip_to_virtual_screen(
                CaptureWindow("2", "Offscreen", 2000, 0, 800, 600),
                virtual,
            )

    def test_capture_returns_base64_image_and_observation(self) -> None:
        png = solid_png(400, 300)
        sample = [CaptureWindow("101", "Table 1", 0, 0, 400, 300)]
        reply = capture_window_response(
            {"version": 1, "id": 9, "window_id": "101"},
            enumerator=lambda: sample,
            grabber=lambda _: png,
        )
        self.assertEqual(reply["status"], "ok")
        self.assertEqual(reply["id"], 9)
        self.assertEqual(reply["width"], 400)
        self.assertEqual(reply["height"], 300)
        self.assertEqual(base64.b64decode(reply["image"]), png)
        self.assertIsNone(reply["table"])

    def test_sidecar_dispatches_capture_commands(self) -> None:
        sample = [CaptureWindow("55", "Test Table", 0, 0, 320, 240)]
        with patch("window_capture.list_windows", return_value=sample), patch(
            "window_capture.grab_window_png", return_value=solid_png(320, 240)
        ):
            listed = cv_sidecar.handle_command(
                {"type": "list_capture_windows", "version": 1, "id": 11}
            )
            self.assertEqual(listed["status"], "ok")
            self.assertEqual(listed["windows"][0]["id"], "55")

            captured = cv_sidecar.handle_command(
                {"type": "capture_window_cards", "version": 1, "id": 12, "window_id": "55"}
            )
            self.assertEqual(captured["status"], "ok")
            self.assertEqual(captured["width"], 320)

    def test_capture_reads_reference_table_when_present(self) -> None:
        reference = REFERENCES / "preflop.jpg"
        if not reference.is_file():
            self.skipTest("Reference screenshots are not downloaded.")
        raw = reference.read_bytes()
        sample = [CaptureWindow("77", "PokerStars", 0, 0, 800, 600)]
        reply = capture_window_response(
            {"version": 1, "id": 13, "window_id": "77"},
            enumerator=lambda: sample,
            grabber=lambda _: raw,
        )
        self.assertEqual(reply["status"], "ok")
        self.assertEqual(reply["hero_candidate"], ["Js", "9d"])
        self.assertIsNotNone(reply["table"])


if __name__ == "__main__":
    unittest.main()
