import hashlib
import json
import subprocess
from pathlib import Path
from urllib.parse import urlsplit

from screenshot import MAX_BYTES, decode_screenshot


ROOT = Path(__file__).parent
REFERENCES = ROOT / "images" / "references"
SOURCES = {
    "cms.worldpokerdeals.com",
    "pokerenergy.net",
    "pokerfuse.com",
    "pokerstarslearn.com",
    "www.poker-tastic.com",
}
CONTENT_TYPES = {".png": "image/png", ".jpg": "image/jpeg", ".webp": "image/webp"}


def download(url: str, content_type: str) -> bytes:
    if urlsplit(url).netloc not in SOURCES:
        raise ValueError("Unrecognized reference host.")
    response = subprocess.run(
        [
            "curl", "-q", "--globoff", "--proto", "=https", "--fail", "--silent", "--show-error",
            "--max-time", "20", "--max-filesize", str(MAX_BYTES),
            "--write-out", "\n%{http_code} %{content_type}", "--url", url,
        ],
        stdout=subprocess.PIPE,
        check=True,
    )
    data, status = response.stdout.rsplit(b"\n", 1)
    if status != f"200 {content_type}".encode():
        raise ValueError("Unexpected response status or image type.")
    return data


def restore(case: dict) -> None:
    name = case["file"]
    if Path(name).name != name or Path(name).suffix not in CONTENT_TYPES:
        raise ValueError("Invalid reference filename.")
    path = REFERENCES / name
    cached = path.exists()
    data = path.read_bytes() if cached else download(case["url"], CONTENT_TYPES[path.suffix])
    if hashlib.sha256(data).hexdigest() != case["sha256"]:
        raise ValueError(f"{name} differs from the reviewed image.")
    if decode_screenshot(data).size != tuple(case["size"]):
        raise ValueError(f"{name} has unexpected dimensions.")
    if not cached:
        with path.open("xb") as target:
            target.write(data)


def main() -> None:
    REFERENCES.mkdir(parents=True, exist_ok=True)
    cases = json.loads((ROOT / "tests" / "pokerstars.json").read_text(encoding="utf-8"))
    for case in cases:
        restore(case)
        print(f"Verified {case['file']}")


if __name__ == "__main__":
    main()
