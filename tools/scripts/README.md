# Helper Scripts

Scripts in this directory are designed for use as `external-command` data sources in
`repo.toml`. Copy (or symlink) them to your data directory's `scripts/` folder — the
default working directory for external commands.

> **Demo:** `fetch_json.py` is an example script demonstrating how to write your own
> `external-command` sources. For the same functionality as a built-in source, use the
> [`json`](../../doc/config-file.md#json) source type instead.

## Available Scripts

### fetch_json.py

Fetches JSON from a URL and extracts a value using a dot-separated path.

```bash
python3 fetch_json.py [options] <url> <json-path>
```

Options:

| Flag                  | Description                                                   |
| --------------------- | ------------------------------------------------------------- |
| `--method <method>`   | HTTP method (default: GET, or POST when `--data` is given)    |
| `--data <data>`       | Request body (implies POST; incompatible with `--method GET`) |
| `-H, --headers <hdr>` | Custom header, format `"Name: Value"` (may be repeated)       |
| `--no-browser-ua`     | Do not send the default User-Agent header                     |

Default headers: `Accept: application/json`, `User-Agent: Chrome 120 on Windows`.

Path syntax supports dictionary keys and numeric array indices:

| Expression            | Meaning              |
| --------------------- | -------------------- |
| `tag_name`            | Top-level key        |
| `data.version`        | Nested key           |
| `releases.0.tag_name` | Array index then key |

#### repo.toml integration

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/owner/repo/releases/latest"
arg3 = "tag_name"
version-regex = '(?:v)?(?P<version>.+)'
```

For API endpoints that require authentication or POST:

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "--method"
arg3 = "POST"
arg4 = "-H"
arg5 = "Authorization: Bearer YOUR_TOKEN"
arg6 = "--data"
arg7 = '{"query":"status"}'
arg8 = "https://api.example.com/endpoint"
arg9 = "result.version"
version-regex = '(?P<version>.+)'
```

The script prints the extracted value to stdout, and `version-regex` picks out the version
string. If the path is not found or the URL fails, the script exits with a non-zero code
and prints an error to stderr, which `external-command` propagates as a check failure.

Exit codes: `0` success, `1` invalid arguments, `2` JSON parse error, `3` path not found,
`4` network or HTTP error.

No third-party dependencies — uses only Python 3 standard library.

#### Config comparison: `external-command` vs built-in `json`

The examples above work as `external-command` sources. The same results can be
achieved with the built-in `json` source, without needing Python:

<table>
<tr><th>external-command (fetch_json.py)</th><th>built-in json</th></tr>
<tr>
<td>

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/owner/repo/releases/latest"
arg3 = "tag_name"
version-regex = '(?:v)?(?P<version>.+)'
```

</td>
<td>

```toml
[softwares.sources.json]
url = "https://api.github.com/repos/owner/repo/releases/latest"
json-path = "tag_name"
version-regex = 'v(?P<version>[0-9.]+)'
```

</td>
</tr>
<tr>
<td>

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "--method"
arg3 = "POST"
arg4 = "-H"
arg5 = "Authorization: Bearer TOKEN"
arg6 = "--data"
arg7 = '{"query":"status"}'
arg8 = "https://api.example.com/endpoint"
arg9 = "result.version"
version-regex = '(?P<version>.+)'
```

</td>
<td>

```toml
[softwares.sources.json]
url = "https://api.example.com/endpoint"
json-path = "result.version"
method = "POST"
data = '{"query":"status"}'
version-regex = '(?P<version>.+)'

[softwares.sources.json.headers]
Authorization = "Bearer TOKEN"
```

</td>
</tr>
</table>
