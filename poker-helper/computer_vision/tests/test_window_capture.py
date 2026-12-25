from __future__ import annotations

import base64
from io import BytesIO
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

from PIL import Image

import cv_sidecar
from window_capture import (
    CaptureError,
    CaptureWindow,
    _clip_to_virtual_screen,
    _grab_hyprland_window_png,
    _hyprland_virtual_screen,
    _hyprland_windows,
    _linux_windows,
    capture_window_response,
    capture_window_session,
    grab_window_png,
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

    def test_hyprland_lists_visible_windows_across_all_workspaces(self) -> None:
        monitors = [
            {
                "id": 0,
                "x": 0,
                "y": 0,
                "width": 1920,
                "height": 1080,
                "scale": 1.5,
                "transform": 0,
                "disabled": False,
                "activeWorkspace": {"id": 1, "name": "1"},
                "specialWorkspace": {"id": 0, "name": ""},
            },
            {
                "id": 1,
                "x": 1280,
                "y": 0,
                "width": 1920,
                "height": 1080,
                "scale": 1.0,
                "transform": 0,
                "disabled": True,
                "activeWorkspace": {"id": 5, "name": "5"},
                "specialWorkspace": {"id": 0, "name": ""},
            },
        ]
        clients = [
            {
                "address": "0x1",
                "title": "PokerStars Table 1",
                "mapped": True,
                "hidden": False,
                "visible": True,
                "monitor": 0,
                "workspace": {"id": 1, "name": "1"},
                "at": [16, 46],
                "size": [1248, 658],
            },
            {
                "address": "0x2",
                "title": "Firefox Other Workspace",
                "mapped": True,
                "hidden": False,
                "visible": True,
                "monitor": 0,
                "workspace": {"id": 2, "name": "2"},
                "at": [0, 0],
                "size": [800, 600],
            },
            {
                "address": "0x3",
                "title": "Occluded Window",
                "mapped": True,
                "hidden": False,
                "visible": False,
                "monitor": 0,
                "workspace": {"id": 1, "name": "1"},
                "at": [0, 0],
                "size": [800, 600],
            },
            {
                "address": "0x4",
                "title": "Hidden Window",
                "mapped": True,
                "hidden": True,
                "visible": True,
                "monitor": 0,
                "workspace": {"id": 1, "name": "1"},
                "at": [0, 0],
                "size": [800, 600],
            },
            {
                "address": "0x5",
                "title": "Disabled Monitor Window",
                "mapped": True,
                "hidden": False,
                "visible": True,
                "monitor": 1,
                "workspace": {"id": 5, "name": "5"},
                "at": [1280, 0],
                "size": [800, 600],
            },
        ]

        def fake_run(args: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
            if args == ["hyprctl", "monitors", "-j"]:
                return subprocess.CompletedProcess(args, 0, stdout=json.dumps(monitors), stderr="")
            if args == ["hyprctl", "clients", "-j"]:
                return subprocess.CompletedProcess(args, 0, stdout=json.dumps(clients), stderr="")
            raise AssertionError(f"Unexpected command: {args}")

        with patch("window_capture.subprocess.run", side_effect=fake_run):
            windows = _hyprland_windows()

        self.assertEqual(
            windows,
            [
                CaptureWindow(
                    "0x1",
                    "PokerStars Table 1",
                    16,
                    46,
                    1248,
                    658,
                    workspace_id=1,
                    workspace_name="1",
                    monitor_id=0,
                ),
                CaptureWindow(
                    "0x2",
                    "Firefox Other Workspace",
                    0,
                    0,
                    800,
                    600,
                    workspace_id=2,
                    workspace_name="2",
                    monitor_id=0,
                ),
            ],
        )

    def test_hyprland_capture_session_switches_and_restores_workspace(self) -> None:
        monitors = [
            {
                "id": 0,
                "disabled": False,
                "activeWorkspace": {"id": 3, "name": "3"},
                "specialWorkspace": {"id": 0, "name": ""},
            }
        ]
        commands: list[list[str]] = []

        def fake_run(args: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
            commands.append(args)
            if args == ["hyprctl", "monitors", "-j"]:
                return subprocess.CompletedProcess(args, 0, stdout=json.dumps(monitors), stderr="")
            return subprocess.CompletedProcess(args, 0, stdout="ok", stderr="")

        target = CaptureWindow(
            "0x2",
            "PokerStars",
            16,
            46,
            1248,
            658,
            workspace_id=2,
            workspace_name="2",
            monitor_id=0,
        )
        env = {"HYPRLAND_INSTANCE_SIGNATURE": "sig-123"}
        with patch.dict("window_capture.os.environ", env, clear=True), patch(
            "window_capture.platform.system", return_value="Linux"
        ), patch("window_capture.subprocess.run", side_effect=fake_run):
            with self.assertRaises(RuntimeError):
                with capture_window_session(target, sleeper=lambda _: None):
                    raise RuntimeError("capture failed")

        self.assertEqual(
            commands,
            [
                ["hyprctl", "monitors", "-j"],
                ["hyprctl", "dispatch", "workspace", "2"],
                ["hyprctl", "dispatch", "workspace", "3"],
            ],
        )

    def test_hyprland_capture_session_skips_switch_when_already_active(self) -> None:
        monitors = [
            {
                "id": 0,
                "disabled": False,
                "activeWorkspace": {"id": 2, "name": "2"},
                "specialWorkspace": {"id": 0, "name": ""},
            }
        ]
        commands: list[list[str]] = []

        def fake_run(args: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
            commands.append(args)
            return subprocess.CompletedProcess(args, 0, stdout=json.dumps(monitors), stderr="")

        target = CaptureWindow(
            "0x2",
            "PokerStars",
            16,
            46,
            1248,
            658,
            workspace_id=2,
            workspace_name="2",
            monitor_id=0,
        )
        env = {"HYPRLAND_INSTANCE_SIGNATURE": "sig-123"}
        with patch.dict("window_capture.os.environ", env, clear=True), patch(
            "window_capture.platform.system", return_value="Linux"
        ), patch("window_capture.subprocess.run", side_effect=fake_run):
            with capture_window_session(target, sleeper=lambda _: None):
                pass

        self.assertEqual(commands, [["hyprctl", "monitors", "-j"]])

    def test_hyprland_capture_session_falls_back_to_lua_dispatch(self) -> None:
        monitors = [
            {
                "id": 0,
                "disabled": False,
                "activeWorkspace": {"id": 3, "name": "3"},
                "specialWorkspace": {"id": 0, "name": ""},
            }
        ]
        commands: list[list[str]] = []

        def fake_run(args: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
            commands.append(args)
            if args == ["hyprctl", "monitors", "-j"]:
                return subprocess.CompletedProcess(args, 0, stdout=json.dumps(monitors), stderr="")
            if args[:3] == ["hyprctl", "dispatch", "workspace"]:
                return subprocess.CompletedProcess(args, 7, stdout="dispatch in lua", stderr="")
            return subprocess.CompletedProcess(args, 0, stdout="ok", stderr="")

        target = CaptureWindow(
            "0x2",
            "PokerStars",
            16,
            46,
            1248,
            658,
            workspace_id=2,
            workspace_name="2",
            monitor_id=0,
        )
        env = {"HYPRLAND_INSTANCE_SIGNATURE": "sig-123"}
        with patch.dict("window_capture.os.environ", env, clear=True), patch(
            "window_capture.platform.system", return_value="Linux"
        ), patch("window_capture.subprocess.run", side_effect=fake_run):
            with capture_window_session(target, sleeper=lambda _: None):
                pass

        self.assertEqual(
            commands,
            [
                ["hyprctl", "monitors", "-j"],
                ["hyprctl", "dispatch", "workspace", "2"],
                ["hyprctl", "dispatch", "hl.dsp.focus({ workspace = 2 })"],
                ["hyprctl", "dispatch", "workspace", "3"],
                ["hyprctl", "dispatch", "hl.dsp.focus({ workspace = 3 })"],
            ],
        )

    def test_legacy_list_windows_uses_window_capture(self) -> None:
        sample = [
            CaptureWindow("0x1", "PokerStars", 0, 0, 800, 600),
            CaptureWindow("0x2", "Mozilla Firefox", 0, 0, 1280, 720),
        ]
        with patch("cv_sidecar.list_windows", return_value=sample):
            reply = cv_sidecar.handle_command({"type": "list_windows"})
        self.assertEqual(reply, {"windows": ["PokerStars", "Mozilla Firefox"]})

    def test_hyprland_virtual_screen_accounts_for_scale_and_rotation(self) -> None:
        monitors = [
            {
                "x": 0,
                "y": 0,
                "width": 1920,
                "height": 1080,
                "scale": 1.5,
                "transform": 0,
                "disabled": False,
            },
            {
                "x": 1280,
                "y": 0,
                "width": 1920,
                "height": 1080,
                "scale": 1.0,
                "transform": 1,
                "disabled": False,
            },
        ]
        self.assertEqual(
            _hyprland_virtual_screen(monitors),
            {"left": 0, "top": 0, "width": 2360, "height": 1920},
        )

    def test_hyprland_capture_clips_to_monitors_and_runs_grim(self) -> None:
        png = solid_png(400, 300)
        monitors = [
            {
                "x": 0,
                "y": 0,
                "width": 1920,
                "height": 1080,
                "scale": 1.5,
                "transform": 0,
                "disabled": False,
            }
        ]
        recorded: list[list[str]] = []

        def fake_run(args: list[str], **_kwargs: object) -> subprocess.CompletedProcess[object]:
            recorded.append(args)
            if args == ["hyprctl", "monitors", "-j"]:
                return subprocess.CompletedProcess(args, 0, stdout=json.dumps(monitors), stderr="")
            if args[0] == "grim":
                return subprocess.CompletedProcess(args, 0, stdout=png, stderr=b"")
            raise AssertionError(f"Unexpected command: {args}")

        window = CaptureWindow("0x1", "PokerStars", -20, 40, 600, 400)
        with patch("window_capture.subprocess.run", side_effect=fake_run):
            captured = _grab_hyprland_window_png(window)

        self.assertEqual(captured, png)
        self.assertEqual(recorded[-1], ["grim", "-g", "0,40 580x400", "-"])

    def test_hyprland_reports_missing_dependencies(self) -> None:
        with patch("window_capture.subprocess.run", side_effect=FileNotFoundError):
            with self.assertRaisesRegex(CaptureError, "hyprctl"):
                _hyprland_windows()

        monitors = [
            {
                "x": 0,
                "y": 0,
                "width": 1920,
                "height": 1080,
                "scale": 1.0,
                "transform": 0,
                "disabled": False,
            }
        ]

        def missing_grim(args: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
            if args[0] == "hyprctl":
                return subprocess.CompletedProcess(args, 0, stdout=json.dumps(monitors), stderr="")
            raise FileNotFoundError

        with patch("window_capture.subprocess.run", side_effect=missing_grim):
            with self.assertRaisesRegex(CaptureError, "grim"):
                _grab_hyprland_window_png(CaptureWindow("0x1", "Table", 0, 0, 400, 300))

    def test_linux_prefers_hyprland_even_when_xwayland_display_is_set(self) -> None:
        sample = [CaptureWindow("0x1", "PokerStars", 10, 20, 800, 600)]
        png = solid_png(320, 240)
        env = {
            "XDG_SESSION_TYPE": "wayland",
            "WAYLAND_DISPLAY": "wayland-1",
            "DISPLAY": ":0",
            "HYPRLAND_INSTANCE_SIGNATURE": "sig-123",
        }
        with patch.dict("window_capture.os.environ", env, clear=True), patch(
            "window_capture.platform.system", return_value="Linux"
        ), patch("window_capture._hyprland_windows", return_value=sample) as hypr_list, patch(
            "window_capture._grab_hyprland_window_png", return_value=png
        ) as hypr_grab:
            self.assertEqual(_linux_windows(), sample)
            self.assertEqual(grab_window_png(sample[0]), png)
            hypr_list.assert_called_once()
            hypr_grab.assert_called_once_with(sample[0])


if __name__ == "__main__":
    unittest.main()
