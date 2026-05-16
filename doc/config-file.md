# repo.toml Configuration File

The configuration file is named `repo.toml` in the instance directory, which defaults to the current working directory, but can be changed via the CLI `--data-dir` flag or the `INSTUPD_DATA_DIR` environment variable.

## Top-level Structure

```toml
[[config]]       # Repo-level default parameters for source types (optional)
[[sources]]      # Custom source definitions (optional)
[[softwares]]    # Software definitions (at least one required)
```

## Software Definition `[[softwares]]`

```toml
[[softwares]]
id = "7zip.7zip"            # Unique identifier
name = "7-Zip"              # Display name

# Software-level source configuration (inherited and overridable by channels)
[[softwares.sources]]
source = "github-release"   # Source type
[softwares.sources.params]
repo = "ip7z/7zip"          # Source parameters

# Channel list
[[softwares.channels]]
name = "stable"             # Channel name
```

The final source configuration is merged from the **software level** and **channel level**. Channel-level parameters override software-level ones with the same key. When using custom sources (`[[sources]]`), `resolve_sources` recursively resolves and merges them.

> **Tip:** When channel-level sources are identical to software-level ones, you can omit the `[[softwares.channels.sources]]` section entirely — the channel inherits the software-level sources automatically. Only add `[[softwares.channels.sources]]` when you need to override or add source types for a specific channel.

---

## Repo-level Defaults `[[config]]`

Sets default parameters for built-in source types that apply to all softwares. These have lower priority than per-software or per-channel source settings, and higher priority than the source's built-in defaults. Custom sources (`[[sources]]`) are not supported here.

```toml
[[config]]
source = "github-release"
[config.params]
include-prerelease = true
api-key = "github_pat_..."
```

The parameter priority order (highest to lowest) is:

1. **Channel-level** — source params in a channel override everything else
2. **Software-level** — source params in a software definition
3. **Custom-source-level** — params defined in a `[[sources]]` template
4. **Repo-level** — `[[config]]` defaults
5. **Built-in default** — the hardcoded default in each source type

---

## Source Types

All source types use the `(?P<version>...)` named capture group to extract a version string from raw text.

### `github-release`

Fetches version info from the latest GitHub Release.

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `repo` | Yes | — | GitHub repository, format `owner/repo` |
| `type` | Yes | — | `"tag"` (uses tag_name) or `"title"` (uses release title) |
| `version-regex` | Yes | — | Regex to extract version from tag/title |
| `base-url` | No | `https://api.github.com` | GitHub API base URL (for self-hosted instances) |
| `api-key` | No | — | GitHub API token (increases rate limit); falls back to `GH_TOKEN` env var |
| `include-prerelease` | No | `false` | When `true`, also match pre-releases in the fallback; see notes below |

```toml
[[softwares.sources]]
source = "github-release"

[softwares.sources.params]
repo = "ip7z/7zip"
type = "tag"
version-regex = '(?P<version>.+)'
```

> **Notes:**
> - If `version-regex` does not match the latest release, the source automatically falls back to listing all releases and returns the newest matching one.
> - By default, pre-releases are skipped in the fallback. Set `include-prerelease = true` to also consider pre-releases.

### `github-repo`

Retrieves the latest commit SHA from a GitHub repository (useful for tracking development builds).

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `repo` | Yes | — | GitHub repository, format `owner/repo` |
| `branch` | No | Default branch | Target branch name |
| `sha-length` | No | `12` | Length of short SHA (range 6–40); e.g. `7` for a 7-char SHA |
| `base-url` | No | `https://api.github.com` | GitHub API base URL |
| `api-key` | No | — | GitHub API token; falls back to `GH_TOKEN` env var |

```toml
[[softwares.sources]]
source = "github-repo"

[softwares.sources.params]
repo = "astral-sh/uv"
branch = "main"
```

### `github-tag`

Fetches git tags from a GitHub repository and extracts the version from the tag name. Useful when a project tags their repo but does not use GitHub Releases.

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `repo` | Yes | — | GitHub repository, format `owner/repo` |
| `version-regex` | Yes | — | Regex to extract version from the tag name |
| `base-url` | No | `https://api.github.com` | GitHub API base URL (for self-hosted instances) |
| `api-key` | No | — | GitHub API token (increases rate limit); falls back to `GH_TOKEN` env var |

```toml
[[softwares.sources]]
source = "github-tag"

[softwares.sources.params]
repo = "my-org/my-repo"
version-regex = 'v(?P<version>[0-9.]+)'
```

> **Note:** Tags are fetched from the GitHub API sorted by creation time (most recent first). The first tag matching `version-regex` is returned.

### `webpage-tag`

Scrapes the text content of an element matched by a CSS selector from a web page, then extracts the version via regex.

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `url` | Yes | — | Target web page URL |
| `selector` | Yes | — | CSS selector |
| `version-regex` | Yes | — | Regex to extract version from the element's text |
| `headers` | No | — | Custom HTTP request headers (see note below) |
| `entire-tag` | No | `false` | If `true`, regex searches the entire element HTML (including attributes) instead of just inner text |
| `no-browser-ua` | No | `false` | If `true`, do not send the default browser User-Agent (needed for some hosts like SourceForge) |

```toml
[[softwares.sources]]
source = "webpage-tag"

[softwares.sources.params]
url = "https://example.com/download"
selector = ".version-tag"
version-regex = 'v(?P<version>[0-9.]+)'

[softwares.sources.params.headers]
Referer = "https://example.com"
```

### `webpage-text`

Fetches the full text content of a web page and searches for a version pattern using regex.

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `url` | Yes | — | Target web page URL |
| `version-regex` | Yes | — | Regex to extract version from the entire page |
| `headers` | No | — | Custom HTTP request headers (see note below) |
| `no-browser-ua` | No | `false` | If `true`, do not send the default browser User-Agent |

```toml
[[softwares.sources]]
source = "webpage-text"

[softwares.sources.params]
url = "https://example.com/version.txt"
version-regex = '(?P<version>.+)'
```

### `fixed-link`

Sends a HEAD request to a fixed URL and determines the version by one of the following strategies:

- If `version-in-url` is configured: extracts the version from the final URL (after following redirects)
- If `version-in-filename` is configured: extracts the version from the URL's filename or the `Content-Disposition` header (both standard `filename` and RFC 5987 `filename*=` parameters are recognized; other parameters like `size` are ignored)
- Otherwise: uses the `Last-Modified` or `Date` response header timestamp (formatted as `YYYY-MM-DD HH:MM:SS`)

`version-in-url` and `version-in-filename` are mutually exclusive and cannot be used together.

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `url` | Yes | — | Target file URL |
| `version-in-url` | No | — | Regex to extract version from the final URL; mutually exclusive with `version-in-filename` |
| `version-in-filename` | No | — | Regex to extract version from the filename; mutually exclusive with `version-in-url` |
| `headers` | No | — | Custom HTTP request headers (see note below) |
| `no-browser-ua` | No | `false` | If `true`, do not send the default browser User-Agent |

```toml
[[softwares.sources]]
source = "fixed-link"

[softwares.sources.params]
url = "https://example.com/app-v1.2.3.zip"
version-in-filename = 'v(?P<version>[0-9.]+)'
```

```toml
[[softwares.sources]]
source = "fixed-link"

[softwares.sources.params]
url = "https://dl.example.com/apps/1.2.3/download"
version-in-url = '/(?P<version>[0-9.]+)/'
```

### `external-command`

Executes an external command and extracts the version from its stdout.

> **Tip:** The `tools/scripts/` directory ships with example scripts (such as `fetch_json.py`) that demonstrate how to write your own external commands. If you only need to fetch a value from a JSON API, consider using the built-in [`json`](#json) source instead — it does not require an external script or a Python installation.

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `arg<n>` | Yes | — | Command and its arguments, sorted by `<n>` (n >= 0) |
| `version-regex` | Yes | — | Regex to extract version from stdout |
| `env` | No | — | Environment variables table |
| `cwd` | No | `scripts/` | Working directory |

```toml
[[softwares.sources]]
source = "external-command"

[softwares.sources.params]
arg0 = "python3"
arg1 = "check_version.py"
arg2 = "--flag"
version-regex = '(?P<version>[0-9.]+)'

[softwares.sources.params.env]
PATH = "/usr/local/bin"
```

### `json`

Fetches JSON from a URL and extracts a value using a dot-separated path. This is the built-in equivalent of the [`fetch_json.py`](../tools/scripts/README.md) example script.

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `url` | Yes | — | Target URL returning JSON |
| `json-path` | Yes | — | Dot-separated path to the desired value (e.g. `tag_name`, `releases.0.tag_name`) |
| `version-regex` | Yes | — | Regex to extract version from the extracted value |
| `method` | No | `GET` | HTTP method (`GET`, `POST`, etc.) |
| `data` | No | — | Request body (implies POST when `method` is not explicitly set) |
| `headers` | No | — | Custom HTTP request headers (see [common parameters](#custom-request-headers-headers)) |
| `no-browser-ua` | No | `false` | If `true`, do not send the default browser User-Agent |

```toml
[[softwares.sources]]
source = "json"

[softwares.sources.params]
url = "https://api.github.com/repos/owner/repo/releases/latest"
json-path = "tag_name"
version-regex = 'v(?P<version>[0-9.]+)'
```

For API endpoints that require authentication or POST:

```toml
[[softwares.sources]]
source = "json"

[softwares.sources.params]
url = "https://api.example.com/endpoint"
json-path = "result.version"
method = "POST"
data = '{"query":"status"}'
version-regex = '(?P<version>.+)'

[softwares.sources.params.headers]
Authorization = "Bearer YOUR_TOKEN"
```

### `sourceforge-release`

Fetches the latest release from a SourceForge project via the
`best_release.json` API and extracts the version from the filename.

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `project` | Yes | — | SourceForge project name |
| `version-regex` | Yes | — | Regex to extract version from the release filename |
| `platform` | No | auto | Platform filter: `"windows"`, `"mac"`, or `"linux"` |

The `filename` field from the API response (e.g.,
`/WinSCP/6.5.6/WinSCP-6.5.6-Setup.exe`) is matched against `version-regex`.
If `platform` is specified, the corresponding platform entry is used;
otherwise the default release is matched.

By default the program sends a Windows browser User-Agent, so SourceForge
will return the Windows release as the default. Use `platform` to override
(`"mac"` or `"linux"`) to get the corresponding platform's release.

```toml
[[softwares.sources]]
source = "sourceforge-release"

[softwares.sources.params]
project = "winscp"
version-regex = '(?P<version>[0-9.]+)'
```

### `winget`

Queries the Windows Package Manager (WinGet) Source V2 cache for package versions.

| Parameter | Required | Default | Description |
|-----------|----------|---------|-------------|
| `winget-id` | Yes | — | WinGet package ID |
| `source-url` | No | `https://cdn.winget.microsoft.com/cache` | Custom WinGet cache source URL |

```toml
[[softwares.sources]]
source = "winget"

[softwares.sources.params]
winget-id = "7zip.7zip"
```

The WinGet cache is automatically refreshed during the `check` command's pre-scan phase (each unique `source-url` is refreshed only once).

---

## Common Parameters

### Custom Request Headers `headers`

`webpage-tag`, `webpage-text` and `fixed-link` support custom HTTP request headers via the `headers` parameter. Specify it as an inline table or sub-table in TOML:

```toml
[softwares.sources.params.headers]
User-Agent = "MyCustomAgent/1.0"
Referer = "https://example.com"
Cookie = "session=abc123"
```

### `no-browser-ua`

`webpage-tag`, `webpage-text` and `fixed-link` send a Chrome 120 browser User-Agent by default. Some hosts (e.g. SourceForge) respond with a Cloudflare challenge page when they see a browser UA, instead of the expected content. Set `no-browser-ua = true` to use reqwest's default User-Agent instead, which bypasses the check:

```toml
[softwares.sources.params]
no-browser-ua = true
```

---

## Custom Sources `[[sources]]`

Custom sources allow you to define parameter templates based on an existing source type (`base`), and reference them by name in software configurations.

```toml
[[sources]]
name = "my-app-github"        # Custom source name
base = "github-release"       # Base type: a built-in source type or another custom source name

# Declare expected parameters (supplied by the referencing software in params)
[[sources.args]]
name = "project"              # Parameter name
required = true               # Whether it is required

[[sources.args]]
name = "token"
required = false

# Base parameters (use `{arg_name}` to reference supplied parameter values)
[sources.params]
repo = "my-org/{project}"
type = "tag"
version-regex = '(?P<version>.+)'

# Conditional parameters: injected only when a specific argument exists or does not
[[sources.params.if]]
condition = "arg-exists"       # Condition: "arg-exists" or "arg-not-exist"
arg = "token"                  # Argument name to check

[sources.params.if.params]
api-key = "{token}"
```

### Conditional Parameters

| Condition | Description |
|-----------|-------------|
| `arg-exists` | Injects extra parameters when the specified argument is present |
| `arg-not-exist` | Injects extra parameters when the specified argument is absent |

### Parameter Templates

In custom source `params`, the `{arg_name}` syntax references values supplied by the caller (template substitution is performed via `strfmt`).

### Recursive Resolution

The `base` of a custom source can be another custom source, enabling multi-level inheritance. Circular references trigger a compile-time error.

### Using Custom Sources

Reference a custom source by its `name` as the `source` value in your software configuration:

```toml
[[softwares.sources]]
source = "my-app-github"

[softwares.sources.params]
project = "my-app"
```

## Configuration Merge Rules

1. `resolve_sources()` merges source configurations from the **repo level**, **software level** and **channel level**, in that order
2. Channel-level parameters override software-level parameters, which override repo-level parameters, for the same source type
3. If a channel has no sources defined, only software-level and repo-level sources are used (no override needed)
4. Custom sources (`Costom`) are recursively resolved into concrete types via the `[[sources]]` template definitions
5. The final `SourceConfig` contains only concrete source types (`GitHubRelease`, `WinGet`, etc. — no `Costom` entries remain)

## Version Regex Convention

All `version-regex`, `version-in-filename`, and `version-in-url` fields **must** include the `(?P<version>...)` named capture group. Only the content matched by this named group is extracted as the version string.

Examples:

```regex
# Matches "1.2.3"
(?P<version>[0-9.]+)

# Extracts "1.2.3" from "v1.2.3"
v(?P<version>[0-9.]+)

# Extracts from "App Version 1.2.3.456"
App Version (?P<version>[0-9.]+)
```
