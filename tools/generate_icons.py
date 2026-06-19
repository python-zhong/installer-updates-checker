#!/usr/bin/env python3
"""Generate ICO and ICNS platform icons from a source 512×512 PNG."""

import argparse
import os
from PIL import Image


def write_ico(img: Image.Image, dist: str) -> None:
    """Single-entry 256×256 ICO.

    Tauri's codegen reads only ``ico_dir.entries()[0]``, so a single
    high-resolution entry guarantees the best source for Windows to
    downscale from.

    Pillow defaults to 7 sizes (16×16 … 256×256) with 16×16 first.
    Always pass ``sizes=[(256, 256)]`` to produce exactly one entry.
    """
    ico_path = os.path.join(dist, "icon.ico")
    img.save(ico_path, format="ICO", sizes=[(256, 256)])
    print(f"  {ico_path}")


def write_icns(img: Image.Image, dist: str) -> None:
    """ICNS — Pillow auto-generates the required sub-sizes."""
    icns_path = os.path.join(dist, "icon.icns")
    img.save(icns_path, format="ICNS")
    print(f"  {icns_path}")


def main():
    parser = argparse.ArgumentParser(
        description="Generate ICO and ICNS platform icons from a 512×512 PNG."
    )
    parser.add_argument("icon", help="Path to source 512×512 PNG")
    parser.add_argument(
        "dist",
        nargs="?",
        default=None,
        help="Output directory (default: <project>/icons/)",
    )
    args = parser.parse_args()

    if args.dist:
        dist = args.dist
    else:
        dist = os.path.join(os.path.dirname(__file__), "..", "icons")
    os.makedirs(dist, exist_ok=True)

    img = Image.open(args.icon).convert("RGBA")

    write_ico(img, dist)
    write_icns(img, dist)
    print("\nDone.")


if __name__ == "__main__":
    main()
