from io import BytesIO
from pathlib import Path
import struct

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
ICNS_SIZES = (32, 64, 128, 256, 512, 1024)
BG = (20, 22, 27, 255)
AMBER = (234, 167, 82, 255)


def render(size: int) -> Image.Image:
    scale = size / 50
    offset = (size - 64 * scale) / 2
    aa = 4
    canvas = Image.new("RGBA", (size * aa, size * aa), (0, 0, 0, 0))
    draw = ImageDraw.Draw(canvas)

    def point(x: float, y: float) -> tuple[float, float]:
        return ((offset + x * scale) * aa, (offset + y * scale) * aa)

    def width(value: float, minimum: float) -> int:
        return max(round(minimum * aa), round(value * scale * aa))

    inset = size * 0.06 * aa
    draw.rounded_rectangle(
        (inset, inset, size * aa - inset, size * aa - inset),
        radius=round(size * 0.22 * aa),
        fill=BG,
    )
    vertices = [(16, 46), (16, 18), (48, 46), (48, 18)]
    draw.line([point(x, y) for x, y in vertices], fill=AMBER, width=width(5, 1.55), joint="curve")

    for x, y in ((16, 18), (16, 46), (48, 46), (48, 18)):
        cx, cy = point(x, y)
        radius = max(1.35 * aa, 4 * scale * aa)
        outline = width(2.5, 0.9)
        draw.ellipse((cx - radius, cy - radius, cx + radius, cy + radius), outline=AMBER, width=outline)

    cx, cy = point(32, 32)
    radius = max(1.35 * aa, 3.5 * scale * aa)
    draw.ellipse((cx - radius, cy - radius, cx + radius, cy + radius), fill=AMBER)
    return canvas.resize((size, size), Image.Resampling.LANCZOS)


def write_svg(path: Path) -> None:
    path.write_text(
        '''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none">
  <rect x="3.84" y="3.84" width="56.32" height="56.32" rx="14.08" fill="#14161B"/>
  <path d="M16 46V18L48 46V18" stroke="#EAA752" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="16" cy="18" r="4" stroke="#EAA752" stroke-width="2.5"/>
  <circle cx="16" cy="46" r="4" stroke="#EAA752" stroke-width="2.5"/>
  <circle cx="48" cy="46" r="4" stroke="#EAA752" stroke-width="2.5"/>
  <circle cx="48" cy="18" r="4" stroke="#EAA752" stroke-width="2.5"/>
  <circle cx="32" cy="32" r="3.5" fill="#EAA752"/>
</svg>
''',
        encoding="utf-8",
    )


def write_ico(path: Path) -> None:
    images = []
    for size in SIZES:
        stream = BytesIO()
        render(size).save(stream, format="PNG", optimize=True)
        images.append(stream.getvalue())

    directory_size = 6 + 16 * len(SIZES)
    directory = bytearray(struct.pack("<HHH", 0, 1, len(SIZES)))
    offset = directory_size
    for size, image in zip(SIZES, images):
        dimension = size if size < 256 else 0
        directory.extend(struct.pack("<BBBBHHII", dimension, dimension, 0, 0, 1, 32, len(image), offset))
        offset += len(image)
    path.write_bytes(directory + b"".join(images))


def write_icns(path: Path) -> None:
    images = [render(size) for size in ICNS_SIZES]
    images[-1].save(path, format="ICNS", append_images=images[:-1])


if __name__ == "__main__":
    write_svg(ROOT / "assets" / "nodus-app-icon.svg")
    write_ico(ROOT / "resources" / "nodus.ico")
    write_icns(ROOT / "resources" / "nodus.icns")
