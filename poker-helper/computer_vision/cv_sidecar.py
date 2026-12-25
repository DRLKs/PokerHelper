import base64
import json
import platform
import sys
import time
from datetime import datetime
from functools import cache
from io import BytesIO
from typing import Any, Dict, List, Optional, Tuple

import numpy as np
from PIL import Image

from card_reader import analyze_cards
from frame_sequence import capture_sequence_response
from screenshot import MAX_BYTES, decode_screenshot
from window_capture import capture_window_response, list_windows_response

try:
    import mss
    MSS_AVAILABLE = True
except ImportError:
    MSS_AVAILABLE = False
    from PIL import ImageGrab

if platform.system() == "Linux":
    try:
        from ewmh import EWMH
        ewmh = EWMH()
        EWMH_AVAILABLE = True
    except Exception:
        ewmh = None
        EWMH_AVAILABLE = False
else:
    ewmh = None
    EWMH_AVAILABLE = False


@cache
def legacy_predictor():
    from predictor import get_predictor

    predictor = get_predictor(verbose=False)
    if not predictor.is_ready():
        raise RuntimeError("The legacy card model is unavailable.")
    return predictor


@cache
def legacy_extractor():
    from predictor.core.number_extractor import get_extractor

    return get_extractor()


def screenshot_bytes(command: dict) -> bytes:
    encoded = command.get("image")
    if not isinstance(encoded, str) or not encoded:
        raise ValueError("Provide a base64 screenshot.")
    if len(encoded) > 4 * ((MAX_BYTES + 2) // 3):
        raise ValueError("The screenshot exceeds 5 MB.")
    return base64.b64decode(encoded, validate=True)


def card_response(command: dict) -> dict:
    response = {"version": 1, "id": command.get("id")}
    if command.get("version") != 1:
        return {**response, "status": "error", "error": "Unsupported card request version."}
    try:
        observation = analyze_cards(screenshot_bytes(command))
    except ValueError as error:
        return {**response, "status": "error", "error": str(error)}
    return {**response, "status": "ok", **observation}


FractionalRegion = Tuple[float, float, float, float]

DEFAULT_REGIONS: Dict[str, FractionalRegion] = {
    "hand": (0.40, 0.70, 0.60, 0.90),
    "community": (0.30, 0.35, 0.70, 0.50),
    "pot": (0.40, 0.25, 0.60, 0.35),
    "call": (0.45, 0.85, 0.55, 0.95),
    "player_stack": (0.40, 0.92, 0.60, 0.98),
}

HAND_SIZE = 2
BOARD_SIZE = 5

RANK_VALUES = {
    'A': 14, 'K': 13, 'Q': 12, 'J': 11,
    '10': 10, 'T': 10,
    '9': 9, '8': 8, '7': 7, '6': 6,
    '5': 5, '4': 4, '3': 3, '2': 2
}

SUIT_LETTERS = {
    'hearts': 'h', 'diamonds': 'd',
    'clubs': 'c', 'spades': 's',
    'h': 'h', 'd': 'd', 'c': 'c', 's': 's'
}

OPPONENT_REGIONS = [
    {"name": "opponent_1", "position": (0.10, 0.30, 0.25, 0.50)},
    {"name": "opponent_2", "position": (0.10, 0.50, 0.25, 0.70)},
    {"name": "opponent_3", "position": (0.35, 0.05, 0.65, 0.20)},
    {"name": "opponent_4", "position": (0.75, 0.30, 0.90, 0.50)},
    {"name": "opponent_5", "position": (0.75, 0.50, 0.90, 0.70)},
]


def bgra_to_rgb(pixels: np.ndarray) -> np.ndarray:
    return pixels[:, :, :3][:, :, ::-1]


def capture_screen_region(bbox: Tuple[int, int, int, int]) -> Optional[np.ndarray]:
    """
    Captures a region of the screen.
    
    Args:
        bbox: (left, top, right, bottom) in absolute pixels
        
    Returns:
        RGB numpy array, or None on failure
    """
    try:
        if MSS_AVAILABLE:
            with mss.mss() as sct:
                monitor = {
                    "left": bbox[0],
                    "top": bbox[1],
                    "width": bbox[2] - bbox[0],
                    "height": bbox[3] - bbox[1]
                }
                screenshot = sct.grab(monitor)
                return bgra_to_rgb(np.array(screenshot))
        else:
            screenshot = ImageGrab.grab(bbox=bbox)
            return np.array(screenshot)
    except Exception as e:
        print(f"[ERROR] capture_screen_region: {e}", file=sys.stderr)
        return None


def capture_full_screen() -> Optional[np.ndarray]:
    """Captures the full screen."""
    try:
        if MSS_AVAILABLE:
            with mss.mss() as sct:
                primary_monitor = sct.monitors[1]
                screenshot = sct.grab(primary_monitor)
                return bgra_to_rgb(np.array(screenshot))
        else:
            screenshot = ImageGrab.grab()
            return np.array(screenshot)
    except Exception as e:
        print(f"[ERROR] capture_full_screen: {e}", file=sys.stderr)
        return None


def get_poker_windows() -> List[str]:
    """Returns the list of available windows."""
    try:
        if platform.system() == "Linux" and EWMH_AVAILABLE and ewmh:
            windows = ewmh.getClientList()
            poker_windows = []
            for win in windows:
                try:
                    name = ewmh.getWmName(win)
                    if name:
                        if isinstance(name, bytes):
                            name = name.decode('utf-8', errors='ignore')
                        poker_windows.append(name)
                except Exception:
                    continue
            return poker_windows
        else:
            try:
                import pygetwindow as gw
                windows = gw.getAllTitles()
                return [w for w in windows if w.strip()]
            except ImportError:
                return []
    except Exception as e:
        print(f"[ERROR] get_poker_windows: {e}", file=sys.stderr)
        return []


def get_window_bbox(window_title: str) -> Optional[Tuple[int, int, int, int]]:
    """
    Returns the bounding box of a window by title.
    
    Returns:
        (left, top, right, bottom) or None
    """
    try:
        if platform.system() == "Linux" and EWMH_AVAILABLE and ewmh:
            windows = ewmh.getClientList()
            for win in windows:
                try:
                    name = ewmh.getWmName(win)
                    if isinstance(name, bytes):
                        name = name.decode('utf-8', errors='ignore')
                    if name == window_title:
                        geo = ewmh.getWmGeometry(win)
                        return (geo[0], geo[1], geo[0] + geo[2], geo[1] + geo[3])
                except Exception:
                    continue
            return None
        else:
            try:
                import pygetwindow as gw
                windows = gw.getWindowsWithTitle(window_title)
                if windows:
                    w = windows[0]
                    return (w.left, w.top, w.right, w.bottom)
                return None
            except ImportError:
                return None
    except Exception:
        return None


def capture_window(window_title: str) -> Dict[str, Any]:
    """
    Captures a specific window and returns the image.
    
    Args:
        window_title: Title of the window to capture
        
    Returns:
        Dict with the base64 image and its dimensions, or an error
    """
    try:
        bbox = get_window_bbox(window_title)
        
        if not bbox:
            return {"error": f"Window not found: {window_title}"}
        
        img_array = capture_screen_region(bbox)
        
        if img_array is None:
            return {"error": "Failed to capture screen"}
        
        image = Image.fromarray(img_array)
        buffered = BytesIO()
        image.save(buffered, format="PNG")
        img_str = base64.b64encode(buffered.getvalue()).decode()
        
        return {
            "image": img_str,
            "width": image.width,
            "height": image.height,
            "bbox": list(bbox)
        }
    except Exception as e:
        return {"error": str(e)}


def extract_region(image: np.ndarray, region: Tuple[float, float, float, float]) -> np.ndarray:
    """
    Crops a region of the image using relative coordinates (0-1).
    
    Args:
        image: Image as a numpy array
        region: (x1, y1, x2, y2) as fractions between 0 and 1
        
    Returns:
        Cropped region as a numpy array
    """
    height, width = image.shape[:2]
    x1, y1, x2, y2 = region
    
    left = int(x1 * width)
    top = int(y1 * height)
    right = int(x2 * width)
    bottom = int(y2 * height)
    
    return image[top:bottom, left:right]


def detect_cards_in_region(
    image: np.ndarray,
    region_name: str
) -> List[Dict[str, Any]]:
    """
    Detects cards in an image using the predictor.
    
    Args:
        image: Image as a numpy array (already cropped)
        region_name: Region name used for logging
        
    Returns:
        Detected cards, in the format the Rust backend expects
    """
    try:
        result = legacy_predictor().analyze_image(
            image,
            detect_cards=True,
            extract_numbers=False
        )
        
        cards = []
        for card in result.cards:
            rank = RANK_VALUES.get(card.rank.upper(), 0)
            suit = SUIT_LETTERS.get(card.suit.lower(), 'h')
            
            if rank > 0:
                cards.append({
                    "suit": suit,
                    "rank": rank,
                    "confidence": card.confidence
                })
        
        return cards
        
    except Exception as e:
        print(f"[ERROR] detect_cards_in_region ({region_name}): {e}", file=sys.stderr)
        return []


def extract_number_from_region(
    image: np.ndarray,
    region: Tuple[float, float, float, float],
    region_name: str = "unknown"
) -> float:
    """
    Extracts a number from a region using EasyOCR.
    
    Args:
        image: Full image as a numpy array
        region: Relative coordinates (0-1)
        region_name: Region name
        
    Returns:
        Extracted value, or 0.0
    """
    try:
        height, width = image.shape[:2]
        x1, y1, x2, y2 = region
        roi = (int(x1 * width), int(y1 * height), int(x2 * width), int(y2 * height))
        
        results = legacy_extractor().extract_from_region(image, roi)
        
        if results:
            amounts = [amount for amount, *_ in results if amount > 0]
            if amounts:
                return max(amounts)
        
        return 0.0
        
    except Exception as e:
        print(f"[ERROR] extract_number_from_region ({region_name}): {e}", file=sys.stderr)
        return 0.0


def count_active_opponents(image: np.ndarray) -> int:
    """
    Counts the active opponents at the table.
    
    TODO: Detect opponents with YOLO or heuristics
    """
    return 1


def analyze_game_state(image: np.ndarray) -> Dict[str, Any]:
    """
    Analyzes a full image of the poker table and extracts the game state.
    
    Args:
        image: RGB numpy array of the poker table
    
    Returns:
        Dict compatible with the Rust CvState (poker_agent)
    """
    start_time = time.time()
    
    result = {
        "status": "ok",
        "small_blind": 0.0,
        "pot": 0.0,
        "call_amount": 0.0,
        "opponents": [],
        "hand": [],
        "community_cards": [],
        "num_opponents": 0,
        "timestamp": datetime.utcnow().isoformat(),
        "processing_time_ms": 0.0,
        "confidence_avg": 0.0
    }
    
    try:
        hand_region = extract_region(image, DEFAULT_REGIONS["hand"])
        hand_cards = detect_cards_in_region(hand_region, "hand")
        result["hand"] = hand_cards[:HAND_SIZE]
        
        community_region = extract_region(image, DEFAULT_REGIONS["community"])
        community_cards = detect_cards_in_region(community_region, "community")
        result["community_cards"] = community_cards[:BOARD_SIZE]
        
        result["pot"] = extract_number_from_region(
            image, DEFAULT_REGIONS["pot"], "pot"
        )
        result["call_amount"] = extract_number_from_region(
            image, DEFAULT_REGIONS["call"], "call"
        )
        
        num_opponents = count_active_opponents(image)
        result["num_opponents"] = num_opponents
        result["opponents"] = [{"opponent_bet": 0.0} for _ in range(num_opponents)]
        
        all_cards = result["hand"] + result["community_cards"]
        if all_cards:
            confidences = [c.get("confidence", 0) for c in all_cards]
            result["confidence_avg"] = sum(confidences) / len(confidences)
        
        if not result["hand"]:
            result["status"] = "no_hand_detected"
        
    except Exception as e:
        result["status"] = "error"
        result["error"] = str(e)
        print(f"[ERROR] analyze_game_state: {e}", file=sys.stderr)
    
    result["processing_time_ms"] = (time.time() - start_time) * 1000
    return result


def analyze_from_capture(window_title: str) -> Dict[str, Any]:
    """
    Captures a window and analyzes its content.
    
    Args:
        window_title: Title of the window to capture and analyze
        
    Returns:
        Game state, or an error
    """
    bbox = get_window_bbox(window_title)
    
    if not bbox:
        return {
            "status": "error",
            "error": f"Window not found: {window_title}",
            "hand": [],
            "community_cards": [],
            "opponents": [],
            "pot": 0.0,
            "call_amount": 0.0,
            "num_opponents": 0,
            "small_blind": 0.0
        }
    
    img_array = capture_screen_region(bbox)
    
    if img_array is None:
        return {
            "status": "error",
            "error": "Failed to capture screen",
            "hand": [],
            "community_cards": [],
            "opponents": [],
            "pot": 0.0,
            "call_amount": 0.0,
            "num_opponents": 0,
            "small_blind": 0.0
        }
    
    return analyze_game_state(img_array)


def handle_command(command: dict) -> dict:
    command_type = command.get("type")
    if command_type in ("ping", "status"):
        return {
            "status": "pong" if command_type == "ping" else "ok",
            "card_reader_version": 1,
            "platform": platform.system(),
            "mss_available": MSS_AVAILABLE,
            "ewmh_available": EWMH_AVAILABLE,
            "regions": DEFAULT_REGIONS,
        }
    if command_type == "read_cards":
        return card_response(command)
    if command_type == "list_capture_windows":
        return list_windows_response(command)
    if command_type == "capture_window_cards":
        return capture_window_response(command)
    if command_type == "capture_window_sequence":
        return capture_sequence_response(command)
    if command_type == "list_windows":
        return {"windows": get_poker_windows()}
    if command_type == "capture":
        return capture_window(command.get("window_title", ""))
    return legacy_command(command)


def legacy_command(command: dict) -> dict:
    command_type = command.get("type")
    if command_type == "get_regions":
        return {"regions": DEFAULT_REGIONS}
    if command_type == "set_regions":
        for key, region in command.get("regions", {}).items():
            if key in DEFAULT_REGIONS:
                DEFAULT_REGIONS[key] = tuple(region)
        return {"status": "ok", "regions": DEFAULT_REGIONS}
    if command_type not in ("analyze", "analyze_image"):
        return {"status": "error", "error": "Unknown command."}

    legacy_predictor()
    legacy_extractor()
    if command_type == "analyze":
        return analyze_from_capture(command.get("window_title", ""))
    return analyze_game_state(np.asarray(decode_screenshot(screenshot_bytes(command))))


def main():
    for line in sys.stdin:
        try:
            command = json.loads(line)
            if not isinstance(command, dict):
                raise ValueError("Expected a JSON object.")
            response = handle_command(command)
        except (ValueError, RuntimeError) as error:
            response = {"status": "error", "error": str(error)}
        except ImportError:
            response = {"status": "error", "error": "Legacy analysis dependencies are missing."}
        except Exception as error:
            print(type(error).__name__, file=sys.stderr)
            response = {"status": "error", "error": "Vision request failed."}
        print(json.dumps(response), flush=True)


if __name__ == "__main__":
    main()
