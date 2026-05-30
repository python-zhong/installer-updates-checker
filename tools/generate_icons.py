#!/usr/bin/env python3
"""Generate ICO and ICNS platform icons from a source PNG."""

import argparse
import os
from PIL import Image


def main():
    parser = argparse.ArgumentParser(
        description="Generate ICO and ICNS platform icons from a source PNG."
    )
    parser.add_argument("icon", help="Path to source PNG")
    parser.add_argument(
        "dist",
        nargs="?",
        default=None,
        help="Output directory (default: <project>/icons/)",
    )
    args = parser.parse_args()

    src = args.icon
    if args.dist:
        dist = args.dist
    else:
        dist = os.path.join(os.path.dirname(__file__), "..", "icons")
    os.makedirs(dist, exist_ok=True)

    img = Image.open(src).convert("RGBA")

    # Standalone PNGs (used by Tauri conf)
    for s in [32, 128, 256, 512]:
        path = os.path.join(dist, f"{s}x{s}.png")
        img.resize((s, s), Image.LANCZOS).save(path)
        print(f"  {path}")

    # ICO — explicit sizes from large to small (Tauri reads entries()[0] first,
    # so putting 256 first gives Windows the best resolution to scale from)
    ico_path = os.path.join(dist, "icon.ico")
    sizes = [256, 64, 48, 32, 24, 16]
    sized = [img.resize((s, s), Image.LANCZOS) for s in sizes]
    sized[0].save(
        ico_path,
        format="ICO",
        append_images=sized[1:],
        sizes=[(s, s) for s in sizes],
    )
    print(f"  {ico_path}")

    # ICNS — Pillow auto-generates multiple sizes
    icns_path = os.path.join(dist, "icon.icns")
    img.resize((512, 512), Image.LANCZOS).save(icns_path, format="ICNS")
    print(f"  {icns_path}")

    print("\nDone.")


if __name__ == "__main__":
    main()
