# Helper Scripts

Scripts in this directory are designed for use as `external-command` data sources in
`repo.toml`.  Copy (or symlink) them to your data directory's `scripts/` folder — the
default working directory for external commands.

## Available Scripts

### fetch_json.py

Fetches JSON from a URL and extracts a value using a dot-separated path.

```bash
python3 fetch_json.py <url> <json-path>
```

Path syntax supports dictionary keys and numeric array indices:

| Expression | Meaning |
|-----------|---------|
| `tag_name` | Top-level key |
| `data.version` | Nested key |
| `releases.0.tag_name` | Array index then key |

#### repo.toml integration

```toml
[[softwares.sources]]
source = "external-command"

[softwares.sources.params]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/owner/repo/releases/latest"
arg3 = "tag_name"
version-regex = '(?:v)?(?P<version>.+)'
```

The script prints the extracted value to stdout, and `version-regex` picks out the version
string.  If the path is not found or the URL fails, the script exits with a non-zero code
and prints an error to stderr, which `external-command` propagates as a check failure.

Exit codes: `0` success, `1` network error, `2` JSON parse error, `3` path not found.

No third-party dependencies — uses only Python 3 standard library.
