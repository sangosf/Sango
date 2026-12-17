"""Shrink the main page's app screenshots: shots.py PREFIX PNG... writes
shots/PREFIX-N-WIDTH.webp (lossless) for every width the page can ask for,
with Bicubic in linear light (gamma-correct), and the original as -1920.
The pictures have game art in them: shots/ is gitignored."""
import sys
from pathlib import Path
import numpy as np
from PIL import Image

WIDTHS = (400, 575, 700, 719, 863, 1006, 1150, 1438)
out = Path(__file__).resolve().parent.parent / "shots"
out.mkdir(exist_ok=True)

def to_linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)

def to_srgb(l):
    l = np.clip(l, 0, 1)
    return np.where(l <= 0.0031308, l * 12.92, 1.055 * l ** (1 / 2.4) - 0.055)

prefix, files = sys.argv[1], sys.argv[2:]
for n, f in enumerate(files, 1):
    im = Image.open(f).convert("RGB")
    im.save(out / f"{prefix}-{n}-1920.webp", "WEBP", lossless=True, method=6)
    lin = to_linear(np.asarray(im, dtype=np.float64) / 255).astype(np.float32)
    for w in WIDTHS:
        h = round(w * 9 / 16)
        ch = [np.asarray(Image.fromarray(lin[:, :, k], "F").resize((w, h), Image.BICUBIC)) for k in range(3)]
        px = np.round(to_srgb(np.stack(ch, 2)) * 255).astype(np.uint8)
        Image.fromarray(px, "RGB").save(out / f"{prefix}-{n}-{w}.webp", "WEBP", lossless=True, method=6)
    print(f"{prefix}-{n}")
