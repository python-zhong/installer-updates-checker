#!/usr/bin/env python3
"""Fetch JSON from a URL and extract a value using a dot-separated path.

Outputs the extracted value to stdout.  For string values the raw string is
printed; for compound types (list, dict) a compact JSON representation is
printed.  This makes the script suitable as an ``external-command`` source in
``repo.toml`` — the ``version-regex`` field then picks the version out of
whatever was printed.

Usage:
    fetch_json.py [options] <url> <json-path>

Options:
    --method <method>       HTTP method (default: GET, or POST when --data is given)
    --data <data>           Request body (implies POST; incompatible with --method GET)
    -H, --headers <hdr>     Custom header, format: "Name: Value" (may be repeated)
    --no-browser-ua         Do not send the default User-Agent header

Default headers: Accept: application/json, User-Agent: Chrome 120 on Windows

Path syntax:
    Simple dot-separated keys and numeric indices for arrays.

    Examples:
        tag_name
        data.version
        releases.0.tag_name
        results.0.files.0.version

Exit codes:
    0   Success
    1   Invalid arguments
    2   JSON parse error
    3   JSON path not found
    4   Network or HTTP error
"""

import argparse
import json
import sys
import urllib.error
import urllib.request

from typing import Optional

TIMEOUT = 30
DEFAULT_HEADERS = {
    "Accept": "application/json",
    "User-Agent": (
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64)"
        " AppleWebKit/537.36 (KHTML, like Gecko)"
        " Chrome/120.0.0.0 Safari/537.36"
    ),
}


def fetch(
    url: str,
    method: str,
    data: Optional[bytes],
    headers: dict[str, str],
) -> str:
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=TIMEOUT) as resp:
            return resp.read().decode("utf-8")
    except urllib.error.HTTPError as e:
        print(f"HTTP {e.code}: {e.reason}", file=sys.stderr)
        sys.exit(4)
    except urllib.error.URLError as e:
        print(f"Network error: {e.reason}", file=sys.stderr)
        sys.exit(4)
    except ValueError as e:
        print(f"Invalid URL: {e}", file=sys.stderr)
        sys.exit(4)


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
                print(
                    f"Cannot index list with non-integer: '{full}'",
                    file=sys.stderr,
                )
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
    parser = argparse.ArgumentParser(
        description="Fetch JSON from a URL and extract a value using a dot-separated path."
    )
    parser.add_argument("url", help="URL to fetch JSON from")
    parser.add_argument("json_path", help="Dot-separated path to the desired value")
    parser.add_argument(
        "--method",
        default=None,
        help="HTTP method (default: GET, or POST when --data is given)",
    )
    parser.add_argument("--data", default=None, help="Request body data (implies POST)")
    parser.add_argument(
        "-H",
        "--headers",
        action="append",
        dest="custom_headers",
        default=[],
        help='Custom header, format: "Name: Value" (may be repeated)',
    )
    parser.add_argument(
        "--no-browser-ua",
        action="store_true",
        help="Do not send the default User-Agent header",
    )

    args = parser.parse_args()

    # Validate: --data + --method GET is contradictory
    if (
        args.data is not None
        and args.method is not None
        and args.method.upper() == "GET"
    ):
        print("Error: --data cannot be used with --method GET", file=sys.stderr)
        sys.exit(1)

    # Determine method: explicitly given, or POST when --data is present, else GET
    method = args.method.upper() if args.method else ("POST" if args.data else "GET")

    # Parse custom headers, overriding defaults
    headers = dict(DEFAULT_HEADERS)
    if args.no_browser_ua:
        headers.pop("User-Agent", None)
    for hdr in args.custom_headers:
        if ":" not in hdr:
            print(
                f"Error: invalid header format '{hdr}' — expected 'Name: Value'",
                file=sys.stderr,
            )
            sys.exit(1)
        name, _, value = hdr.partition(":")
        headers[name.strip()] = value.strip()

    data = args.data.encode("utf-8") if args.data else None

    raw = fetch(args.url, method, data, headers)

    try:
        parsed = json.loads(raw)
    except json.JSONDecodeError as e:
        print(f"Invalid JSON: {e}", file=sys.stderr)
        sys.exit(2)

    parts = args.json_path.split(".")
    value = resolve_path(parsed, parts)

    if isinstance(value, str):
        print(value)
    else:
        print(json.dumps(value, separators=(",", ":"), ensure_ascii=False))


if __name__ == "__main__":
    main()
