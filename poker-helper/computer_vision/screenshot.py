from io import BytesIO

from PIL import Image, UnidentifiedImageError


MAX_BYTES = 5_000_000
MAX_PIXELS = 12_000_000
FORMATS = ("PNG", "JPEG", "WEBP")


class InvalidScreenshot(ValueError):
    pass


def decode_screenshot(data: bytes) -> Image.Image:
    if len(data) > MAX_BYTES:
        raise InvalidScreenshot("The screenshot exceeds 5 MB.")
    try:
        with Image.open(BytesIO(data), formats=FORMATS) as image:
            if image.width * image.height > MAX_PIXELS:
                raise InvalidScreenshot("The screenshot exceeds 12 megapixels.")
            if getattr(image, "is_animated", False):
                raise InvalidScreenshot("Choose a single frame.")
            image.verify()
        with Image.open(BytesIO(data), formats=FORMATS) as image:
            return image.convert("RGB")
    except (UnidentifiedImageError, OSError, SyntaxError, Image.DecompressionBombError) as error:
        raise InvalidScreenshot("Choose a readable PNG, JPEG or WebP screenshot.") from error
