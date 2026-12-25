from __future__ import annotations

import base64
from dataclasses import dataclass
from io import BytesIO
import os
import platform
from typing import Callable

import numpy as np
from PIL import Image

from card_reader import analyze_cards
from screenshot import MAX_BYTES

PROTOCOL_VERSION = 1


@dataclass(frozen=True)
class CaptureWindow:
    window_id: str
    title: str
    left: int
    top: int
    width: int
    height: int

    def to_payload(self) -> dict[str, object]:
        return {
            "id": self.window_id,
            "title": self.title,
            "width": self.width,
            "height": self.height,
        }


class CaptureError(RuntimeError):
    pass


def _is_wayland_without_x11() -> bool:
    session = os.environ.get("XDG_SESSION_TYPE", "").lower()
    return session == "wayland" and not os.environ.get("DISPLAY")


def _linux_windows() -> list[CaptureWindow]:
    if _is_wayland_without_x11():
        raise CaptureError(
            "Wayland without X11 display access cannot list or capture windows. "
            "Use Import screenshot or run under X11/XWayland."
        )
    if not os.environ.get("DISPLAY"):
        raise CaptureError("No graphical display is available for window capture.")
    try:
        from ewmh import EWMH
        from Xlib import X
    except ImportError as error:
        raise CaptureError("Linux window capture dependencies (ewmh, python-xlib) are missing.") from error

    try:
        client = EWMH()
        root = client.root
        raw_windows = client.getClientList() or []
    except Exception as error:
        raise CaptureError("Could not query open windows from the X11 display.") from error

    found: list[CaptureWindow] = []
    for window in raw_windows:
        try:
            attributes = window.get_attributes()
            if attributes.map_state != X.IsViewable:
                continue
            name = client.getWmName(window)
            if isinstance(name, bytes):
                name = name.decode("utf-8", errors="replace")
            title = (name or "").strip()
            if not title:
                continue
            geometry = window.get_geometry()
            if geometry.width <= 0 or geometry.height <= 0:
                continue
            translated = window.translate_coords(root, 0, 0)
            left = -translated.x
            top = -translated.y
            found.append(
                CaptureWindow(
                    window_id=str(window.id),
                    title=title,
                    left=int(left),
                    top=int(top),
                    width=int(geometry.width),
                    height=int(geometry.height),
                )
            )
        except Exception:
            continue
    return found


def _windows_windows() -> list[CaptureWindow]:
    try:
        import pygetwindow as gw
    except ImportError as error:
        raise CaptureError("Windows capture dependency (pygetwindow) is missing.") from error

    try:
        raw_windows = gw.getAllWindows()
    except Exception as error:
        raise CaptureError("Could not query open windows.") from error

    found: list[CaptureWindow] = []
    for index, window in enumerate(raw_windows):
        try:
            title = (window.title or "").strip()
            if not title or getattr(window, "isMinimized", False):
                continue
            width = int(window.width)
            height = int(window.height)
            if width <= 0 or height <= 0:
                continue
            handle = getattr(window, "_hWnd", index)
            found.append(
                CaptureWindow(
                    window_id=str(handle),
                    title=title,
                    left=int(window.left),
                    top=int(window.top),
                    width=width,
                    height=height,
                )
            )
        except Exception:
            continue
    return found


def list_windows() -> list[CaptureWindow]:
    """Return capturable top-level windows for the current operating system."""
    system = platform.system()
    if system == "Linux":
        return _linux_windows()
    if system == "Windows":
        return _windows_windows()
    raise CaptureError(f"Window capture is not supported on {system}.")


def _clip_to_virtual_screen(
    window: CaptureWindow, virtual: dict[str, int]
) -> tuple[int, int, int, int]:
    v_left = int(virtual["left"])
    v_top = int(virtual["top"])
    v_right = v_left + int(virtual["width"])
    v_bottom = v_top + int(virtual["height"])

    left = max(window.left, v_left)
    top = max(window.top, v_top)
    right = min(window.left + window.width, v_right)
    bottom = min(window.top + window.height, v_bottom)
    if right <= left or bottom <= top:
        raise CaptureError("The selected window is outside the visible screen.")
    return left, top, right - left, bottom - top


def grab_window_png(window: CaptureWindow) -> bytes:
    """Capture a window's visible region into in-memory PNG bytes."""
    try:
        import mss
    except ImportError as error:
        raise CaptureError("Screen capture dependency (mss) is missing.") from error

    try:
        with mss.mss() as capture:
            virtual = capture.monitors[0]
            left, top, width, height = _clip_to_virtual_screen(window, virtual)
            raw = capture.grab({"left": left, "top": top, "width": width, "height": height})
            pixels = np.asarray(raw)[:, :, :3][:, :, ::-1]
    except CaptureError:
        raise
    except Exception as error:
        raise CaptureError(
            "Could not capture the selected window. Check screen recording permissions."
        ) from error

    buffer = BytesIO()
    Image.fromarray(pixels, mode="RGB").save(buffer, format="PNG")
    data = buffer.getvalue()
    if len(data) > MAX_BYTES:
        raise CaptureError("The captured window image exceeds 5 MB. Resize the table window smaller.")
    return data


def list_windows_response(
    command: dict,
    enumerator: Callable[[], list[CaptureWindow]] | None = None,
) -> dict:
    """Handle a version 1 `list_capture_windows` sidecar request."""
    response = {"version": PROTOCOL_VERSION, "id": command.get("id")}
    if command.get("version") != PROTOCOL_VERSION:
        return {**response, "status": "error", "error": "Unsupported capture request version."}
    resolve_windows = enumerator or list_windows
    try:
        windows = [window.to_payload() for window in resolve_windows()]
    except CaptureError as error:
        return {**response, "status": "error", "error": str(error)}
    return {**response, "status": "ok", "windows": windows}


def capture_window_response(
    command: dict,
    enumerator: Callable[[], list[CaptureWindow]] | None = None,
    grabber: Callable[[CaptureWindow], bytes] | None = None,
) -> dict:
    """Handle a version 1 `capture_window_cards` sidecar request."""
    response = {"version": PROTOCOL_VERSION, "id": command.get("id")}
    if command.get("version") != PROTOCOL_VERSION:
        return {**response, "status": "error", "error": "Unsupported capture request version."}
    window_id = command.get("window_id")
    if not isinstance(window_id, str) or not window_id.strip():
        return {**response, "status": "error", "error": "Select a window before capturing."}
    resolve_windows = enumerator or list_windows
    capture_png = grabber or grab_window_png
    try:
        windows = resolve_windows()
        target = next((window for window in windows if window.window_id == window_id), None)
        if target is None:
            raise CaptureError("The selected window is no longer available or is minimized.")
        png_bytes = capture_png(target)
        observation = analyze_cards(png_bytes)
    except (CaptureError, ValueError) as error:
        return {**response, "status": "error", "error": str(error)}
    encoded = base64.b64encode(png_bytes).decode("ascii")
    return {**response, "status": "ok", "image": encoded, **observation}
