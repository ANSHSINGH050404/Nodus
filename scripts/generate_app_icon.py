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

from PIL import Image, ImageDraw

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
BG = "#172023"
MINT = "#A8D5C2"
GOLD = "#E7CB8F"
MARK_PATH = "M14 50V14L46 50V14"
MARK_CONTENT = f"""<path d="{MARK_PATH}" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/>
  <g fill="currentColor"><circle cx="14" cy="14" r="3.5"/><circle cx="14" cy="50" r="3.5"/><circle cx="46" cy="50" r="3.5"/></g>
  <circle cx="46" cy="14" r="3.5" fill="{GOLD}"/>"""
APP_ICON_SVG = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none" color="{MINT}">
  <rect width="64" height="64" rx="14" fill="{BG}"/>
  {MARK_CONTENT}
</svg>
"""
MARK_SVG = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none" color="{MINT}">
  {MARK_CONTENT}
</svg>
"""

def load_source() -> Image.Image:
    """Rasterize the geometric Figma mark at 4x for crisp small-size exports."""
    scale = 64
    image = Image.new("RGBA", (4096, 4096))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((0, 0, 4095, 4095), radius=14*scale, fill=BG)
    points = [(14*scale, 50*scale), (14*scale, 14*scale), (46*scale, 50*scale), (46*scale, 14*scale)]
    draw.line(points, fill=MINT, width=round(3.2*scale), joint="curve")
    for index, (x, y) in enumerate(points):
        radius = 3.5*scale
        draw.ellipse((x-radius, y-radius, x+radius, y+radius), fill=GOLD if index == 3 else MINT)
    source = image.resize((1024, 1024), Image.Resampling.LANCZOS)
    source.save(SOURCE, optimize=True)
    return source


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
    (website_public / "nodus-mark.svg").write_text(MARK_SVG, encoding="utf-8")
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
