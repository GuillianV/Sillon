"""Génère assets/sillon.ico : un disque vu de face, en aplats, sans reflet."""
from pathlib import Path

from PIL import Image, ImageDraw

AMBER = (242, 165, 65, 255)
DARK = (28, 26, 24, 255)
SCALE = 8


def draw(size: int) -> Image.Image:
    n = size * SCALE
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    c = n / 2

    def disc(ratio: float, color) -> None:
        r = c * ratio
        d.ellipse((c - r, c - r, c + r, c + r), fill=color)

    disc(0.98, AMBER)
    # Moins de sillons en petite taille : ils se brouilleraient.
    rings = [(0.74, 0.60)] if size <= 24 else [(0.84, 0.78), (0.68, 0.62), (0.52, 0.46)]
    for outer, inner in rings:
        disc(outer, DARK)
        disc(inner, AMBER)
    disc(0.22 if size <= 24 else 0.16, DARK)
    return img.resize((size, size), Image.LANCZOS)


sizes = [16, 20, 24, 32, 48, 64, 128, 256]
images = [draw(s) for s in sizes]
out = Path(__file__).resolve().parent.parent / "assets" / "sillon.ico"
images[-1].save(out, sizes=[(s, s) for s in sizes], append_images=images[:-1])
print(out)
