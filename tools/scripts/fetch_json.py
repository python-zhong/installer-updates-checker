#!/usr/bin/env python3
"""Fetch JSON from a URL and extract a value using a dot-separated path.

Outputs the extracted value to stdout.  For string values the raw string is
printed; for compound types (list, dict) a compact JSON representation is
printed.  This makes the script suitable as an ``external-command`` source in
``repo.toml`` — the ``version-regex`` field then picks the version out of
whatever was printed.

Usage:
    fetch_json.py <url> <json-path>

Path syntax:
    Simple dot-separated keys and numeric indices for arrays.

    Examples:
        tag_name
        data.version
        releases.0.tag_name
        results.0.files.0.version

Exit codes:
    0   Success
    1   Network or HTTP error
    2   JSON parse error
    3   JSON path not found
"""

import json
import sys
import urllib.error
import urllib.request

TIMEOUT = 30


def fetch(url: str) -> str:
    req = urllib.request.Request(url, headers={"User-Agent": "fetch_json.py/1.0"})
    try:
        with urllib.request.urlopen(req, timeout=TIMEOUT) as resp:
            return resp.read().decode("utf-8")
    except urllib.error.HTTPError as e:
        print(f"HTTP {e.code}: {e.reason}", file=sys.stderr)
        sys.exit(1)
    except urllib.error.URLError as e:
        print(f"Network error: {e.reason}", file=sys.stderr)
        sys.exit(1)
    except ValueError as e:
        print(f"Invalid URL: {e}", file=sys.stderr)
        sys.exit(1)


def resolve_path(data, path_parts):
    """Walk *path_parts* into *data*, returning the final value."""
    current = data
    for i, part in enumerate(path_parts):
        if isinstance(current, dict):
            if part not in current:
                full = ".".join(path_parts[: i + 1])
                print(f"Key not found: '{full}'", file=sys.stderr)
                sys.exit(3)
            current = current[part]
        elif isinstance(current, list):
            try:
                idx = int(part)
            except ValueError:
                full = ".".join(path_parts[: i + 1])
                print(f"Cannot index list with non-integer: '{full}'", file=sys.stderr)
                sys.exit(3)
            if idx < 0 or idx >= len(current):
                full = ".".join(path_parts[: i + 1])
                print(
                    f"Index out of range: '{full}' (list length {len(current)})",
                    file=sys.stderr,
                )
                sys.exit(3)
            current = current[idx]
        else:
            full = ".".join(path_parts[: i + 1])
            print(
                f"Cannot descend into {type(current).__name__}: '{full}'",
                file=sys.stderr,
            )
            sys.exit(3)
    return current


def main():
    if len(sys.argv) != 3:
        print(f"Usage: {sys.argv[0]} <url> <json-path>", file=sys.stderr)
        sys.exit(1)

    url = sys.argv[1]
    path = sys.argv[2]

    raw = fetch(url)

    try:
        data = json.loads(raw)
    except json.JSONDecodeError as e:
        print(f"Invalid JSON: {e}", file=sys.stderr)
        sys.exit(2)

    parts = path.split(".")
    value = resolve_path(data, parts)

    if isinstance(value, str):
        print(value)
    else:
        print(json.dumps(value, separators=(",", ":"), ensure_ascii=False))


if __name__ == "__main__":
    main()
