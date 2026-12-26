#!/usr/bin/env python3
"""Makes phone-like photos of the drawn bills: turned, blurred, unevenly lit, noisy, JPEG.

Usage: python3 scripts/bill-photos.py <pages> <photos> [fresh|designs]. Needs Pillow and numpy. The noise has a
fixed seed. These are made pictures, not photographs.
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

# name: dots to the inch, turn in degrees, blur in pixels, light lost across the page, noise, JPEG
KINDS = {
    "1 clean 300 dpi": (300, 0, 0, 0, 0, None),
    "2 clean 200 dpi": (200, 0, 0, 0, 0, None),
    "3 clean 150 dpi": (150, 0, 0, 0, 0, None),
    "4 photo 300 dpi": (300, 1.2, 1.5, 0.45, 6, 70),
    "5 photo 200 dpi": (200, -1.6, 1.0, 0.45, 6, 60),
    "6 photo 150 dpi": (150, 0.8, 0.7, 0.35, 5, 50),
}

# Not used while the reader was worked on; drawn in Liberation Serif.
FRESH = {
    "7 fresh clean 250 dpi": (250, 0, 0, 0, 0, None),
    "8 fresh photo 220 dpi": (220, 0.6, 1.2, 0.5, 8, 65),
    "9 fresh photo 170 dpi": (170, -2.1, 0.9, 0.3, 6, 55),
}

# For the designs of `support/unseen.rs` (their PDFs drawn with `pdftoppm -r 300 -png`).
DESIGNS = {
    "a clean 200 dpi": (200, 0, 0, 0, 0, None),
    "b clean 300 dpi": (300, 0, 0, 0, 0, None),
    "c photo 200 dpi, 1 degree": (200, 1.0, 1.0, 0.4, 6, 65),
    "d photo 250 dpi, 3 degrees": (250, -3.0, 1.2, 0.45, 7, 60),
}


def photo(page, kind, seed):
    dpi, turn, blur, dark, noise, quality = kind
    size = (round(page.width * dpi / 300), round(page.height * dpi / 300))
    image = page.resize(size, Image.LANCZOS)
    if quality is None:
        return image
    image = image.rotate(turn, Image.BICUBIC, expand=True, fillcolor=(205, 200, 190))
    image = image.filter(ImageFilter.GaussianBlur(blur))
    pixels = np.asarray(image, dtype=np.float32)
    down, across = np.mgrid[0 : image.height, 0 : image.width]
    light = 1 - dark * (across / image.width * 0.6 + down / image.height * 0.4)
    grain = np.random.default_rng(seed).normal(0, noise, pixels.shape[:2])
    pixels = pixels * light[..., None] + grain[..., None]
    return Image.fromarray(np.clip(pixels, 0, 255).astype(np.uint8))


pages, photos = Path(sys.argv[1]), Path(sys.argv[2])
for name, kind in {"fresh": FRESH, "designs": DESIGNS}.get("".join(sys.argv[3:]), KINDS).items():
    (photos / name).mkdir(parents=True, exist_ok=True)
    for seed, file in enumerate(sorted(pages.glob("*.png"))):
        image = photo(Image.open(file).convert("RGB"), kind, seed)
        if kind[5] is None:
            image.save(photos / name / file.name)
        else:
            image.save(photos / name / f"{file.stem}.jpg", quality=kind[5])
