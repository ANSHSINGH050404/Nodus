"""Generate Nodus brand assets from the master icon artwork.

The raster master lives at resources/nodus-continuum.png; the vector mark is
defined below. Run this script to refresh the Windows/macOS icons, the in-app
mark, and the website icons:

    python scripts/generate_app_icon.py
"""

from io import BytesIO
from pathlib import Path
import shutil
import struct

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "resources" / "nodus-continuum.png"
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
ICNS_SIZES = (32, 64, 128, 256, 512, 1024)
WEBSITE_SIZES = {
    "nodus-app-icon.png": (1024, False),
    "favicon.png": (64, False),
    # iOS applies its own rounded mask, so this one is opaque.
    "apple-touch-icon.png": (180, True),
}
BG = "#171819"
AMBER = "#F5B64C"

# The N is a single round-capped stroke: up the left side, a wide bend into
# the diagonal, then a bend back up the right side. Keep it in sync with the
# master artwork.
MARK_PATH = (
    "M15.25 47.19V21.19"
    "a3.76 3.76 0 0 1 6.81-2.28"
    "l19.88 26.18"
    "a3.76 3.76 0 0 0 6.81-2.28"
    "V16.81"
)

APP_ICON_SVG = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none">
  <rect x="1" y="1" width="62" height="62" rx="15.5" fill="{BG}"/>
  <path d="{MARK_PATH}" stroke="{AMBER}" stroke-width="6" stroke-linecap="round"/>
</svg>
"""

MARK_SVG = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none" color="{AMBER}">
  <path d="{MARK_PATH}" stroke="currentColor" stroke-width="6" stroke-linecap="round"/>
</svg>
"""


def load_source() -> Image.Image:
    return Image.open(SOURCE).convert("RGBA")


def resize(image: Image.Image, size: int) -> Image.Image:
    """Halve first so small icon frames stay crisp instead of aliasing."""
    current = image
    while current.width > size * 2:
        current = current.resize(
            (current.width // 2, current.height // 2), Image.Resampling.LANCZOS
        )
    return current.resize((size, size), Image.Resampling.LANCZOS)


def write_ico(path: Path, source: Image.Image) -> None:
    images = []
    for size in ICO_SIZES:
        stream = BytesIO()
        resize(source, size).save(stream, format="PNG", optimize=True)
        images.append(stream.getvalue())

    directory_size = 6 + 16 * len(ICO_SIZES)
    directory = bytearray(struct.pack("<HHH", 0, 1, len(ICO_SIZES)))
    offset = directory_size
    for size, image in zip(ICO_SIZES, images):
        dimension = size if size < 256 else 0
        directory.extend(
            struct.pack("<BBBBHHII", dimension, dimension, 0, 0, 1, 32, len(image), offset)
        )
        offset += len(image)
    path.write_bytes(directory + b"".join(images))


def write_icns(path: Path, source: Image.Image) -> None:
    images = [resize(source, size) for size in ICNS_SIZES]
    images[-1].save(path, format="ICNS", append_images=images[:-1])


def main() -> None:
    source = load_source()
    (ROOT / "assets" / "nodus-app-icon.svg").write_text(APP_ICON_SVG, encoding="utf-8")
    (ROOT / "assets" / "nodus-mark.svg").write_text(MARK_SVG, encoding="utf-8")
    write_ico(ROOT / "resources" / "nodus.ico", source)
    write_icns(ROOT / "resources" / "nodus.icns", source)

    website_public = ROOT / "website" / "public"
    for name, (size, opaque) in WEBSITE_SIZES.items():
        target = website_public / name
        if size == source.width:
            shutil.copyfile(SOURCE, target)
            continue
        image = resize(source, size)
        if opaque:
            background = Image.new("RGBA", image.size, BG)
            background.alpha_composite(image)
            image = background.convert("RGB")
        image.save(target, format="PNG", optimize=True)


if __name__ == "__main__":
    main()
