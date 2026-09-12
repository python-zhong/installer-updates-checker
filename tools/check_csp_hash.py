#!/usr/bin/env python3
"""Verify the CSP hash in tauri.conf.json still matches index.html.

The app's only inline script is the theme bootstrap that has to run before the
first paint (moving it into a module would reintroduce a flash of the wrong
theme). It is allowed by a SHA-256 hash rather than `'unsafe-inline'`, which
keeps `script-src` strict — but it also means that *any* edit to that script,
including reformatting, silently breaks theming under CSP.

This check makes that drift a CI failure instead of a bug report.

Usage: python tools/check_csp_hash.py
Exit status: 0 when in sync (or the assertion is not applicable).
"""

from __future__ import annotations

import base64
import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INDEX = ROOT / "index.html"
CONF = ROOT / "src" / "crates" / "tauri-gui" / "tauri.conf.json"


def inline_script_hash(html: str) -> str | None:
    """SHA-256 (base64) of the first inline <script> body, as CSP defines it."""
    match = re.search(r"<script>(.*?)</script>", html, re.S)
    if not match:
        return None
    digest = hashlib.sha256(match.group(1).encode("utf-8")).digest()
    return "sha256-" + base64.b64encode(digest).decode()


def main() -> int:
    html = INDEX.read_text(encoding="utf-8")
    conf = json.loads(CONF.read_text(encoding="utf-8"))
    csp = conf.get("app", {}).get("security", {}).get("csp")

    actual = inline_script_hash(html)
    if actual is None:
        print("index.html has no inline <script>; nothing to check")
        return 0

    if not isinstance(csp, str):
        print(
            f"FAIL: tauri.conf.json has csp={csp!r}. It must be a policy string; "
            "`null` disables CSP entirely.",
            file=sys.stderr,
        )
        return 1

    if actual not in csp:
        hashes = re.findall(r"sha256-[A-Za-z0-9+/=]+", csp)
        print(
            "FAIL: the CSP does not allow the inline script in index.html.\n"
            f"  index.html  -> {actual}\n"
            f"  csp         -> {hashes or 'no sha256- source'}\n"
            "Update the script-src hash in src/crates/tauri-gui/tauri.conf.json.",
            file=sys.stderr,
        )
        return 1

    print(f"OK: CSP allows the inline script ({actual})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
