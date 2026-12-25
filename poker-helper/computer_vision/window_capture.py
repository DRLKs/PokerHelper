from __future__ import annotations

import base64
from contextlib import contextmanager
from dataclasses import dataclass
from io import BytesIO
import json
import math
import os
import platform
import subprocess
import time
from typing import Callable, Iterator

import numpy as np
from PIL import Image

from card_reader import analyze_cards
from screenshot import MAX_BYTES

PROTOCOL_VERSION = 1
HYPRLAND_TIMEOUT_SECONDS = 5
HYPRLAND_WORKSPACE_SETTLE_SECONDS = 0.25


@dataclass(frozen=True)
class CaptureWindow:
    window_id: str
    title: str
    left: int
    top: int
    width: int
    height: int
    workspace_id: int | None = None
    workspace_name: str | None = None
    monitor_id: int | None = None

    def to_payload(self) -> dict[str, object]:
        return {
            "id": self.window_id,
            "title": self.title,
            "width": self.width,
            "height": self.height,
        }


class CaptureError(RuntimeError):
    pass


def _is_wayland() -> bool:
    session = os.environ.get("XDG_SESSION_TYPE", "").lower()
    return session == "wayland" or bool(os.environ.get("WAYLAND_DISPLAY"))


def _is_hyprland() -> bool:
    return bool(os.environ.get("HYPRLAND_INSTANCE_SIGNATURE"))


def _is_wayland_without_x11() -> bool:
    return _is_wayland() and not os.environ.get("DISPLAY")


def _run_hyprctl(subcommand: str) -> list[dict]:
    try:
        result = subprocess.run(
            ["hyprctl", subcommand, "-j"],
            capture_output=True,
            text=True,
            check=False,
            timeout=HYPRLAND_TIMEOUT_SECONDS,
        )
    except FileNotFoundError as error:
        raise CaptureError("Hyprland window capture requires hyprctl.") from error
    except subprocess.TimeoutExpired as error:
        raise CaptureError("Querying open windows from Hyprland timed out.") from error

    if result.returncode != 0:
        raise CaptureError("Could not query open windows from Hyprland.")

    try:
        payload = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise CaptureError("Hyprland returned an invalid window list.") from error

    if not isinstance(payload, list):
        raise CaptureError("Hyprland returned an unexpected window list.")
    return payload


def _hyprland_active_workspaces(monitors: list[dict]) -> set[int]:
    active: set[int] = set()
    for monitor in monitors:
        if not isinstance(monitor, dict) or monitor.get("disabled"):
            continue
        for key in ("activeWorkspace", "specialWorkspace"):
            workspace = monitor.get(key)
            if not isinstance(workspace, dict):
                continue
            workspace_id = workspace.get("id")
            if isinstance(workspace_id, int) and (key == "activeWorkspace" or workspace_id != 0):
                active.add(workspace_id)
    return active


def _hyprland_virtual_screen(monitors: list[dict]) -> dict[str, int] | None:
    bounds: list[tuple[int, int, int, int]] = []
    for monitor in monitors:
        if not isinstance(monitor, dict) or monitor.get("disabled"):
            continue
        try:
            left = int(monitor["x"])
            top = int(monitor["y"])
            raw_width = float(monitor["width"])
            raw_height = float(monitor["height"])
            scale = float(monitor.get("scale") or 1.0)
            transform = int(monitor.get("transform") or 0)
        except (KeyError, TypeError, ValueError):
            continue
        if scale <= 0 or raw_width <= 0 or raw_height <= 0:
            continue
        if transform % 2 == 1:
            raw_width, raw_height = raw_height, raw_width
        width = math.ceil(raw_width / scale)
        height = math.ceil(raw_height / scale)
        bounds.append((left, top, left + width, top + height))

    if not bounds:
        return None
    min_left = min(box[0] for box in bounds)
    min_top = min(box[1] for box in bounds)
    max_right = max(box[2] for box in bounds)
    max_bottom = max(box[3] for box in bounds)
    return {
        "left": min_left,
        "top": min_top,
        "width": max_right - min_left,
        "height": max_bottom - min_top,
    }


def _hyprland_enabled_monitor_ids(monitors: list[dict]) -> set[int]:
    enabled: set[int] = set()
    for monitor in monitors:
        if not isinstance(monitor, dict) or monitor.get("disabled"):
            continue
        monitor_id = monitor.get("id")
        if isinstance(monitor_id, int):
            enabled.add(monitor_id)
    return enabled


def _hyprland_windows() -> list[CaptureWindow]:
    monitors = _run_hyprctl("monitors")
    enabled_monitors = _hyprland_enabled_monitor_ids(monitors)
    clients = _run_hyprctl("clients")

    found: list[CaptureWindow] = []
    for client in clients:
        if not isinstance(client, dict):
            continue
        if not client.get("mapped") or client.get("hidden"):
            continue
        if client.get("visible") is False:
            continue
        monitor_id = client.get("monitor")
        if enabled_monitors and monitor_id not in enabled_monitors:
            continue
        workspace = client.get("workspace")
        workspace_id = workspace.get("id") if isinstance(workspace, dict) else None
        workspace_name = workspace.get("name") if isinstance(workspace, dict) else None
        address = str(client.get("address") or "").strip()
        title = str(client.get("title") or "").strip()
        position = client.get("at")
        size = client.get("size")
        if (
            not address
            or not title
            or not isinstance(position, list)
            or not isinstance(size, list)
            or len(position) != 2
            or len(size) != 2
        ):
            continue
        try:
            left = int(position[0])
            top = int(position[1])
            width = int(size[0])
            height = int(size[1])
        except (TypeError, ValueError):
            continue
        if width <= 0 or height <= 0:
            continue
        found.append(
            CaptureWindow(
                window_id=address,
                title=title,
                left=left,
                top=top,
                width=width,
                height=height,
                workspace_id=workspace_id if isinstance(workspace_id, int) else None,
                workspace_name=str(workspace_name) if workspace_name else None,
                monitor_id=monitor_id if isinstance(monitor_id, int) else None,
            )
        )
    return found


def _run_hyprland_dispatch(args: list[str]) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(
            ["hyprctl", "dispatch", *args],
            capture_output=True,
            text=True,
            check=False,
            timeout=HYPRLAND_TIMEOUT_SECONDS,
        )
    except FileNotFoundError as error:
        raise CaptureError("Hyprland window capture requires hyprctl.") from error
    except subprocess.TimeoutExpired as error:
        raise CaptureError("Switching Hyprland workspaces timed out.") from error


def _hyprland_switch_workspace(workspace_id: int) -> None:
    attempts = [
        ["workspace", str(workspace_id)],
        [f"hl.dsp.focus({{ workspace = {workspace_id} }})"],
    ]
    for args in attempts:
        result = _run_hyprland_dispatch(args)
        if result.returncode == 0:
            return
    raise CaptureError("Could not switch to the selected window's workspace.")


def _hyprland_toggle_special_workspace(special_name: str) -> None:
    lua_argument = f"hl.dsp.workspace.toggle_special({json.dumps(special_name)})" if special_name else "hl.dsp.workspace.toggle_special()"
    attempts = [
        ["togglespecialworkspace", special_name],
        [lua_argument],
    ]
    for args in attempts:
        result = _run_hyprland_dispatch(args)
        if result.returncode == 0:
            return
    raise CaptureError("Could not switch to the selected window's workspace.")


def _special_workspace_name(workspace_name: str | None) -> str:
    if not workspace_name:
        return ""
    if workspace_name.startswith("special:"):
        return workspace_name[len("special:") :]
    return workspace_name


@contextmanager
def capture_window_session(
    window: CaptureWindow,
    sleeper: Callable[[float], None] = time.sleep,
) -> Iterator[None]:
    """Ensure the target window is visible for capture and restore workspace state afterward."""
    if platform.system() != "Linux" or not _is_hyprland() or window.workspace_id is None:
        yield
        return

    monitors = _run_hyprctl("monitors")
    active_workspaces = _hyprland_active_workspaces(monitors)
    if window.workspace_id in active_workspaces:
        yield
        return

    if window.workspace_id < 0:
        special_name = _special_workspace_name(window.workspace_name)
        _hyprland_toggle_special_workspace(special_name)
        sleeper(HYPRLAND_WORKSPACE_SETTLE_SECONDS)
        try:
            yield
        finally:
            try:
                _hyprland_toggle_special_workspace(special_name)
            except CaptureError:
                pass
        return

    previous_workspace_id: int | None = None
    for monitor in monitors:
        if not isinstance(monitor, dict) or monitor.get("disabled"):
            continue
        if window.monitor_id is not None and monitor.get("id") != window.monitor_id:
            continue
        active = monitor.get("activeWorkspace")
        if isinstance(active, dict) and isinstance(active.get("id"), int):
            previous_workspace_id = active["id"]
            break

    _hyprland_switch_workspace(window.workspace_id)
    sleeper(HYPRLAND_WORKSPACE_SETTLE_SECONDS)
    try:
        yield
    finally:
        if previous_workspace_id is not None:
            try:
                _hyprland_switch_workspace(previous_workspace_id)
            except CaptureError:
                pass


def _x11_windows() -> list[CaptureWindow]:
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
        if _is_wayland():
            raise CaptureError(
                "Could not query open windows from XWayland. "
                "Use Import screenshot or run under Hyprland or X11."
            ) from error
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


def _linux_windows() -> list[CaptureWindow]:
    if _is_hyprland():
        return _hyprland_windows()
    if _is_wayland_without_x11():
        raise CaptureError(
            "Wayland without X11 display access cannot list or capture windows. "
            "Use Import screenshot or run under Hyprland or X11."
        )
    return _x11_windows()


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


def _grab_hyprland_window_png(window: CaptureWindow) -> bytes:
    if window.width <= 0 or window.height <= 0:
        raise CaptureError("The selected window is outside the visible screen.")

    virtual = _hyprland_virtual_screen(_run_hyprctl("monitors"))
    if virtual is not None:
        left, top, width, height = _clip_to_virtual_screen(window, virtual)
    else:
        left, top, width, height = window.left, window.top, window.width, window.height

    geometry = f"{left},{top} {width}x{height}"
    try:
        result = subprocess.run(
            ["grim", "-g", geometry, "-"],
            capture_output=True,
            check=False,
            timeout=HYPRLAND_TIMEOUT_SECONDS,
        )
    except FileNotFoundError as error:
        raise CaptureError("Hyprland window capture requires grim.") from error
    except subprocess.TimeoutExpired as error:
        raise CaptureError("Capturing the selected window with grim timed out.") from error

    if result.returncode != 0 or not result.stdout:
        raise CaptureError("Could not capture the selected window with grim.")

    data = result.stdout
    if len(data) > MAX_BYTES:
        raise CaptureError("The captured window image exceeds 5 MB. Resize the table window smaller.")
    return data


def grab_window_png(window: CaptureWindow) -> bytes:
    """Capture a window's visible region into in-memory PNG bytes."""
    if platform.system() == "Linux" and _is_hyprland():
        return _grab_hyprland_window_png(window)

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
        with capture_window_session(target):
            png_bytes = capture_png(target)
        observation = analyze_cards(png_bytes)
    except (CaptureError, ValueError) as error:
        return {**response, "status": "error", "error": str(error)}
    encoded = base64.b64encode(png_bytes).decode("ascii")
    return {**response, "status": "ok", "image": encoded, **observation}
