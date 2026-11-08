# repo.toml Configuration File

The configuration file is named `repo.toml` in the instance directory, which defaults to the current working directory, but can be changed via the CLI `--data-dir` flag or the `INSTUPD_DATA_DIR` environment variable.

## Top-level Structure

```toml
[config]         # Repo-level default parameters for source types (optional)
[[sources]]      # Custom source definitions (optional)
[[softwares]]    # Software definitions (at least one required)
```

## Software Definition `[[softwares]]`

```toml
[[softwares]]
id = "7zip.7zip"            # Unique identifier
name = "7-Zip"              # Display name
description = "File archiver"  # User-editable description (optional)

# Software-level source configuration (inherited and overridable by channels)
[softwares.sources.github-release]
repo = "ip7z/7zip"          # Source parameters (source type is the table key)

# Channel list
[[softwares.channels]]
name = "stable"             # Channel name
description = "Stable releases"  # Channel description (optional)
```

The optional `description` fields on softwares, channels, and source instances provide human-readable notes that are displayed in the CLI `show` command and the GUI Dashboard. Descriptions can be edited through the CLI `repo` subcommands or the GUI Manage Repository editor.

---

## Description Field `description`

The `description` field is an optional, user-editable string that can appear in **five** places:

| Location                      | TOML path                                                  | Example                                   |
| ----------------------------- | ---------------------------------------------------------- | ----------------------------------------- |
| Software                      | `[[softwares]].description`                                | `description = "File archiver"`           |
| Channel                       | `[[softwares.channels]].description`                       | `description = "Stable releases"`         |
| Custom source template        | `[[sources]].description`                                  | `description = "My custom GitHub source"` |
| Custom source arg (param def) | `[[sources.args]].description`                             | `description = "Target project name"`     |
| Source instance               | `[...sources.<kind>].description` (reserved key in params) | `description = "Tags page"`               |

Descriptions are **displayed** in:

- CLI `show <id>` command (text and JSON output)
- GUI Dashboard — click any row to open a read-only detail modal for that software and channel
  (the channel can be switched from the modal's dropdown; a source inherited from the software
  level is marked as inherited)

Descriptions are **edited** in:

- CLI `repo` subcommands (`software add/modify`, `channel add/modify`, `custom-source add/modify`, `custom-source args add/modify`)
- GUI Manage Repository editor (all Add/Edit dialogs)

---

## Download URL `[[...download]]`

Each source can define **download entries** — URLs with optional descriptions that are
computed after a check run and stored in the database. They appear in `show` / GUI
Dashboard detail modal.

Three entry kinds (mutually exclusive — each entry must have exactly one):

| Kind     | Key       | Description                                                |
| -------- | --------- | ---------------------------------------------------------- |
| Template | `url`     | `{key}` placeholders expanded from version/params/metadata |
| Raw      | `url-raw` | Literal URL, no expansion                                  |
| Glob     | `glob`    | Glob pattern matched against github-release assets         |

```toml
[softwares.channels.sources.github-release]
repo = "owner/repo"

# Template URL with prefix shortcut
[[softwares.channels.sources.github-release.download]]
url = "program-{version}-x64.exe"
prefix-type = "release-download"
description = "Installer"

# Raw URL
[[softwares.channels.sources.github-release.download]]
url-raw = "https://mirror.example.com/program-latest.exe"
description = "Mirror"

# Glob match (github-release only)
[[softwares.channels.sources.github-release.download]]
glob = "*-x64.zip"
description = "Portable ZIP"
```

Shorthand for a single template URL without description:

```toml
download-url = "https://example.com/file-{version}.exe"
```

### Template variables

| Syntax             | Meaning                                                 |
| ------------------ | ------------------------------------------------------- |
| `{version}`        | Detected version string                                 |
| `{<key>}`          | Source param or metadata key (metadata > params)        |
| `{json:<path>}`    | Navigate JSON response at dot-separated path (json src) |
| `{re:<pattern>}`   | Apply regex to raw content, extract `value` group       |
| `{sel:<css>}`      | CSS selector on page HTML, get text (webpage-tag)       |
| `{sel:<css>@attr}` | CSS selector on page HTML, get attribute value          |

### Prefix shortcuts

`prefix-type` pre-computes common URL prefixes so you only write the filename part:

| prefix-type        | Pre-computed URL base                    | Available for                    |
| ------------------ | ---------------------------------------- | -------------------------------- |
| `release-download` | `…/releases/download/{tag}`              | github-release, gitcode-release  |
| `tag-archive`      | `…/archive/refs/tags/{tag}`              | github-tag                       |
| `tag-archive`      | `…/releases/download/{tag}`              | gitcode-tag                      |
| `commit-archive`   | `…/archive/{sha}`                        | github-repo, gitcode-repo        |
| `repo-raw`         | `…/raw/refs/tags/{tag}` or `…/raw/{sha}` | github-release/tag/repo          |
| `repo-raw`         | `…/raw/{ref}` (tag or sha)               | gitcode-release/tag/repo         |
| `repo-raw-branch`  | `…/raw/refs/heads/{branch}`              | github-repo (when `branch` set)  |
| `repo-raw-branch`  | `…/raw/branch/{branch}`                  | gitcode-repo (when `branch` set) |
| `sf-download`      | SourceForge download base URL            | sourceforge-release              |
| `url`              | Final URL without filename               | fixed-link                       |

### Per-source metadata keys

| Source                | Metadata keys                                                                                                                                                                                       |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `github-release`      | `repo`, `owner`, `repo_name`, `tag_name`, `release_name`, `html_url`, `tarball_url`, `zipball_url`, `published_at`, `asset_name`, `asset_url`                                                       |
| `github-tag`          | `repo`, `owner`, `repo_name`, `tag_name`, `commit_sha`, `zipball_url`, `tarball_url`                                                                                                                |
| `github-repo`         | `repo`, `owner`, `repo_name`, `full_sha`, `branch`, `html_url`, `commit_message`, `commit_date`, `zipball_url`, `tarball_url`                                                                       |
| `gitcode-release`     | `repo`, `owner`, `repo_name`, `tag_name`, `release_name`, `published_at`, `asset_name`, `asset_url`, `release_download_prefix`, `repo_raw_prefix`                                                   |
| `gitcode-tag`         | `repo`, `owner`, `repo_name`, `tag_name`, `commit_sha`, `tag_archive_prefix`, `repo_raw_prefix`                                                                                                     |
| `gitcode-repo`        | `repo`, `owner`, `repo_name`, `full_sha`, `branch`, `html_url`, `commit_message`, `commit_date`, `zipball_url`, `tarball_url`, `commit_archive_prefix`, `repo_raw_prefix`, `repo_raw_branch_prefix` |
| `gitcode-tag`         | `repo`, `owner`, `repo_name`, `tag_name`, `commit_sha`                                                                                                                                              |
| `gitcode-repo`        | `repo`, `owner`, `repo_name`, `full_sha`, `branch`, `html_url`, `commit_message`, `commit_date`                                                                                                     |
| `json`                | `raw_value` (value at json-path before regex)                                                                                                                                                       |
| `sourceforge-release` | `filename`, `download_url`, `release_name`, `release_date`                                                                                                                                          |
| `fixed-link`          | `final_url`, `filename`, `content_type`, `last_modified`, `etag`, `content_length`                                                                                                                  |
| `webpage-tag`         | `page_url`, `matched_text`, `matched_html`, element attributes (`href`, `src`, …)                                                                                                                   |
| `webpage-text`        | `page_url`                                                                                                                                                                                          |
| `webpage-script`      | `page_url`                                                                                                                                                                                          |
| `winget`              | `winget_id`, `raw_version`                                                                                                                                                                          |
| `external-command`    | —                                                                                                                                                                                                   |

`{version}` is **always** available for every source type.

---

The final source configuration is merged from the **software level** and **channel level**. Channel-level parameters override software-level ones with the same key. When using custom sources (`[[sources]]`), `resolve_sources` recursively resolves and merges them.

> **Tip:** When channel-level sources are identical to software-level ones, you can omit the `[softwares.channels.sources]` section entirely — the channel inherits the software-level sources automatically. Only add `[softwares.channels.sources]` when you need to override or add source types for a specific channel.
>
> The `channels` array is optional. A software without channels (or whose every channel has no sources) is hidden from the `list` command, the GUI Dashboard, and the Check Updates modal, but can still be viewed with `show` and edited via CLI `repo` subcommands or the GUI Manage Repository.

---

## Repo-level Defaults `[config]`

Sets default parameters for built-in source types that apply to all softwares. These have lower priority than per-software or per-channel source settings, and higher priority than the source's built-in defaults. Custom sources (`[[sources]]`) are not supported here.

```toml
[config.github-release]
include-prerelease = true
api-key = "github_pat_..."
```

The parameter priority order (highest to lowest) is:

1. **Channel-level** — source params in a channel override everything else
2. **Software-level** — source params in a software definition
3. **Custom-source-level** — params defined in a `[[sources]]` template
4. **Repo-level** — `[config]` defaults
5. **Built-in default** — the hardcoded default in each source type

---

## Source Types

All source types use the `(?P<version>...)` named capture group to extract a version string from raw text.

### `external-command`

Executes an external command and extracts the version from its stdout.

> **Tip:** The `tools/scripts/` directory ships with example scripts (such as `fetch_json.py`) that demonstrate how to write your own external commands. If you only need to fetch a value from a JSON API, consider using the built-in [`json`](#json) source instead — it does not require an external script or a Python installation.

| Parameter       | Required | Default    | Description                                                                       |
| --------------- | -------- | ---------- | --------------------------------------------------------------------------------- |
| `args`          | Yes      | —          | Command and arguments as an array. Shorthand for `arg<n>`. Mutually exclusive.    |
| `arg<n>`        | Yes      | —          | Command and its arguments, sorted by `<n>` (n >= 0). Alternative to `args` array. |
| `version-regex` | Yes      | —          | Regex to extract version from stdout                                              |
| `env`           | No       | —          | Environment variables table                                                       |
| `cwd`           | No       | `scripts/` | Working directory                                                                 |
| `timeout`       | No       | `30`       | Timeout in seconds for command execution                                          |

```toml
# Using the `args` array (recommended for most cases)
[softwares.sources.external-command]
args = ["python3", "check_version.py", "--flag"]
version-regex = '(?P<version>[0-9.]+)'

[softwares.sources.external-command.env]
PATH = "/usr/local/bin"
```

The `args` array is the recommended shorthand. The `arg0`, `arg1`, ... numbered-key form
is still supported for backward compatibility and for use with custom source conditional
params:

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "check_version.py"
arg2 = "--flag"
version-regex = '(?P<version>[0-9.]+)'
```

The two forms are **mutually exclusive** — you cannot use both `args` and `arg<n>` in the
same source definition.

### `fixed-link`

Sends a HEAD request to a fixed URL and determines the version by one of the following strategies:

- If `version-in-url` is configured: extracts the version from the final URL (after following redirects)
- If `version-in-filename` is configured: extracts the version from the URL's filename or the `Content-Disposition` header (both standard `filename` and RFC 5987 `filename*=` parameters are recognized; other parameters like `size` are ignored)
- Otherwise: uses the `Last-Modified` or `Date` response header timestamp (formatted as `YYYY-MM-DD HH:MM:SS`)

`version-in-url` and `version-in-filename` are mutually exclusive and cannot be used together.

| Parameter             | Required | Default | Description                                                                                |
| --------------------- | -------- | ------- | ------------------------------------------------------------------------------------------ |
| `url`                 | Yes      | —       | Target file URL                                                                            |
| `version-in-url`      | No       | —       | Regex to extract version from the final URL; mutually exclusive with `version-in-filename` |
| `version-in-filename` | No       | —       | Regex to extract version from the filename; mutually exclusive with `version-in-url`       |
| `headers`             | No       | —       | Custom HTTP request headers (see note below)                                               |
| `timeout`             | No       | `30`    | Timeout in seconds for HTTP requests                                                       |

```toml
[softwares.sources.fixed-link]
url = "https://example.com/app-v1.2.3.zip"
version-in-filename = 'v(?P<version>[0-9.]+)'
```

```toml
[softwares.sources.fixed-link]
url = "https://dl.example.com/apps/1.2.3/download"
version-in-url = '/(?P<version>[0-9.]+)/'
```

### `github-release`

Fetches version info from the latest GitHub Release.

| Parameter            | Required | Default                  | Description                                                                                     |
| -------------------- | -------- | ------------------------ | ----------------------------------------------------------------------------------------------- |
| `repo`               | Yes      | —                        | GitHub repository, format `owner/repo`                                                          |
| `type`               | Yes      | —                        | Type of release data to fetch. Allowed: `"tag"` (release tag) or `"title"` (release title).     |
| `version-regex`      | Yes      | —                        | Regex to extract version from tag/title                                                         |
| `base-url`           | No       | `https://api.github.com` | GitHub API base URL (for self-hosted instances)                                                 |
| `api-key`            | No       | —                        | GitHub API token (increases rate limit); falls back to the `GH_TOKEN` / `GITHUB_TOKEN` env vars |
| `include-prerelease` | No       | `false`                  | When `true`, also match pre-releases in the fallback; see notes below                           |
| `timeout`            | No       | `30`                     | Timeout in seconds for HTTP requests                                                            |

```toml
[softwares.sources.github-release]
repo = "ip7z/7zip"
type = "tag"
version-regex = '(?P<version>.+)'
```

> **Notes:**
>
> - If `version-regex` does not match the latest release, the source automatically falls back to listing recent releases (up to 10 pages) and returns the newest matching one.
> - By default, pre-releases are skipped in the fallback. Set `include-prerelease = true` to also consider pre-releases.

### `github-repo`

Retrieves the latest commit SHA from a GitHub repository (useful for tracking development builds).

| Parameter    | Required | Default                  | Description                                                              |
| ------------ | -------- | ------------------------ | ------------------------------------------------------------------------ |
| `repo`       | Yes      | —                        | GitHub repository, format `owner/repo`                                   |
| `branch`     | No       | Default branch           | Target branch name                                                       |
| `sha-length` | No       | `12`                     | Length of short SHA (range 6–40); e.g. `7` for a 7-char SHA              |
| `base-url`   | No       | `https://api.github.com` | GitHub API base URL                                                      |
| `api-key`    | No       | —                        | GitHub API token; falls back to the `GH_TOKEN` / `GITHUB_TOKEN` env vars |
| `timeout`    | No       | `30`                     | Timeout in seconds for HTTP requests                                     |

```toml
[softwares.sources.github-repo]
repo = "astral-sh/uv"
branch = "main"
```

### `github-tag`

Fetches git tags from a GitHub repository and extracts the version from the tag name. Useful when a project tags their repo but does not use GitHub Releases.

| Parameter       | Required | Default                  | Description                                                                                     |
| --------------- | -------- | ------------------------ | ----------------------------------------------------------------------------------------------- |
| `repo`          | Yes      | —                        | GitHub repository, format `owner/repo`                                                          |
| `version-regex` | Yes      | —                        | Regex to extract version from the tag name                                                      |
| `base-url`      | No       | `https://api.github.com` | GitHub API base URL (for self-hosted instances)                                                 |
| `api-key`       | No       | —                        | GitHub API token (increases rate limit); falls back to the `GH_TOKEN` / `GITHUB_TOKEN` env vars |
| `timeout`       | No       | `30`                     | Timeout in seconds for HTTP requests                                                            |

```toml
[softwares.sources.github-tag]
repo = "my-org/my-repo"
version-regex = 'v(?P<version>[0-9.]+)'
```

> **Note:** Tags are fetched from the GitHub API sorted by creation time (most recent first), following pagination up to 10 pages. The first tag matching `version-regex` is returned.

### `gitcode-release`

Fetches version info from the latest GitCode Release (gitcode.com).

| Parameter            | Required | Default                          | Description                                                                                 |
| -------------------- | -------- | -------------------------------- | ------------------------------------------------------------------------------------------- |
| `repo`               | Yes      | —                                | GitCode repository, format `owner/repo`                                                     |
| `type`               | Yes      | —                                | Type of release data to fetch. Allowed: `"tag"` (release tag) or `"title"` (release title). |
| `version-regex`      | Yes      | —                                | Regex to extract version from tag/title                                                     |
| `base-url`           | No       | `https://api.gitcode.com/api/v5` | GitCode API base URL (for self-hosted instances)                                            |
| `api-key`            | No       | —                                | GitCode API token (increases rate limit); falls back to `GITCODE_TOKEN` env var             |
| `include-prerelease` | No       | `false`                          | When `true`, also match pre-releases                                                        |
| `timeout`            | No       | `30`                             | Timeout in seconds for HTTP requests                                                        |

```toml
[softwares.sources.gitcode-release]
repo = "owner/repo"
type = "tag"
version-regex = '(?P<version>.+)'
```

> **Notes:**
>
> - GitCode API lists releases sorted by creation time; the source requests them newest first (`direction=desc`) and follows pagination (up to 10 pages), returning the first one matching `version-regex`.
> - By default, pre-releases are skipped. Set `include-prerelease = true` to also consider pre-releases.
> - The GitCode API returns `browser_download_url` with the `api.gitcode.com` domain. The source automatically rewrites it to `gitcode.com` so that download URLs (glob match, `{asset_url}`) are functional.

### `gitcode-repo`

Retrieves the latest commit SHA from a GitCode repository (useful for tracking development builds).

| Parameter    | Required | Default                          | Description                                                 |
| ------------ | -------- | -------------------------------- | ----------------------------------------------------------- |
| `repo`       | Yes      | —                                | GitCode repository, format `owner/repo`                     |
| `branch`     | No       | Default branch                   | Target branch name                                          |
| `sha-length` | No       | `12`                             | Length of short SHA (range 6–40); e.g. `7` for a 7-char SHA |
| `base-url`   | No       | `https://api.gitcode.com/api/v5` | GitCode API base URL                                        |
| `api-key`    | No       | —                                | GitCode API token; falls back to `GITCODE_TOKEN` env var    |
| `timeout`    | No       | `30`                             | Timeout in seconds for HTTP requests                        |

```toml
[softwares.sources.gitcode-repo]
repo = "owner/repo"
branch = "main"
```

### `gitcode-tag`

Fetches git tags from a GitCode repository and extracts the version from the tag name. Useful when a project tags their repo but does not use GitCode Releases.

| Parameter       | Required | Default                          | Description                                                                     |
| --------------- | -------- | -------------------------------- | ------------------------------------------------------------------------------- |
| `repo`          | Yes      | —                                | GitCode repository, format `owner/repo`                                         |
| `version-regex` | Yes      | —                                | Regex to extract version from the tag name                                      |
| `base-url`      | No       | `https://api.gitcode.com/api/v5` | GitCode API base URL (for self-hosted instances)                                |
| `api-key`       | No       | —                                | GitCode API token (increases rate limit); falls back to `GITCODE_TOKEN` env var |
| `timeout`       | No       | `30`                             | Timeout in seconds for HTTP requests                                            |

```toml
[softwares.sources.gitcode-tag]
repo = "my-org/my-repo"
version-regex = 'v(?P<version>[0-9.]+)'
```

> **Note:** Tags are fetched from the GitCode API sorted by creation time (most recent first), following pagination up to 10 pages. The first tag matching `version-regex` is returned. The GitCode API returns some URLs with the `api.gitcode.com` domain; the source automatically rewrites them to `gitcode.com` for functional download links.

### `json`

Fetches JSON from a URL and extracts a value using a dot-separated path. This is the built-in equivalent of the [`fetch_json.py`](../tools/scripts/README.md) example script.

| Parameter       | Required | Default | Description                                                                            |
| --------------- | -------- | ------- | -------------------------------------------------------------------------------------- |
| `url`           | Yes      | —       | Target URL returning JSON                                                              |
| `json-path`     | Yes      | —       | Dot-separated path to the desired value (e.g. `tag_name`, `releases.0.tag_name`)       |
| `version-regex` | Yes      | —       | Regex to extract version from the extracted value                                      |
| `method`        | No       | `GET`   | HTTP method. Allowed: `"GET"`, `"POST"`.                                               |
| `data`          | No       | —       | Request body (implies POST when `method` is not explicitly set)                        |
| `headers`       | No       | —       | Custom HTTP request headers (see [common parameters](#custom-request-headers-headers)) |
| `timeout`       | No       | `30`    | Timeout in seconds for HTTP requests                                                   |

```toml
[softwares.sources.json]
url = "https://api.github.com/repos/owner/repo/releases/latest"
json-path = "tag_name"
version-regex = 'v(?P<version>[0-9.]+)'
```

For API endpoints that require authentication or POST:

```toml
[softwares.sources.json]
url = "https://api.example.com/endpoint"
json-path = "result.version"
method = "POST"
data = '{"query":"status"}'
version-regex = '(?P<version>.+)'

[softwares.sources.json.headers]
Authorization = "Bearer YOUR_TOKEN"
```

### `sourceforge-release`

Fetches the latest release from a SourceForge project via the
`best_release.json` API and extracts the version from the filename.

| Parameter       | Required | Default | Description                                         |
| --------------- | -------- | ------- | --------------------------------------------------- |
| `project`       | Yes      | —       | SourceForge project name                            |
| `version-regex` | Yes      | —       | Regex to extract version from the release filename  |
| `platform`      | No       | auto    | Platform filter: `"windows"`, `"mac"`, or `"linux"` |
| `timeout`       | No       | `30`    | Timeout in seconds for HTTP requests                |

The `filename` field from the API response (e.g.,
`/WinSCP/6.5.6/WinSCP-6.5.6-Setup.exe`) is matched against `version-regex`.
If `platform` is specified, the corresponding platform entry is used;
otherwise the default release is matched.

By default the program sends a Windows browser User-Agent, so SourceForge
will return the Windows release as the default. Use `platform` to override
(`"mac"` or `"linux"`) to get the corresponding platform's release.

```toml
[softwares.sources.sourceforge-release]
project = "winscp"
version-regex = '(?P<version>[0-9.]+)'
```

### `webpage-script`

Fetches a web page, discovers external `<script src="...">` tags, fetches their content, and extracts the version from the combined JavaScript content. This is useful for websites that dynamically render version information in JavaScript files whose paths change with each release (e.g. `app.abc123.js` → `app.def456.js`), while the HTML always references the current files.

| Parameter          | Required | Default | Description                                                                            |
| ------------------ | -------- | ------- | -------------------------------------------------------------------------------------- |
| `url`              | Yes      | —       | Target web page URL                                                                    |
| `version-regex`    | Yes      | —       | Regex to extract version from combined script content                                  |
| `script-src-regex` | No       | —       | Regex to filter which script src attributes to follow                                  |
| `headers`          | No       | —       | Custom HTTP request headers (see [common parameters](#custom-request-headers-headers)) |
| `timeout`          | No       | `30`    | Timeout in seconds for HTTP requests                                                   |

The source works in three steps:

1. **Fetch HTML** — downloads the page at `url`
2. **Discover scripts** — finds all `<script src="...">` elements; if `script-src-regex` is set, only scripts whose `src` attribute matches are kept
3. **Extract version** — fetches all matching scripts concurrently, concatenates their content, and applies `version-regex`

```toml
[softwares.sources.webpage-script]
url = "https://example.com/download"
script-src-regex = "version"
version-regex = 'version\s*=\s*"(?P<version>[0-9.]+)"'
```

With custom headers:

```toml
[softwares.sources.webpage-script]
url = "https://example.com/download"
version-regex = '(?P<version>[0-9.]+)'

[softwares.sources.webpage-script.headers]
Referer = "https://example.com"
```

### `webpage-tag`

Scrapes the text content of an element matched by a CSS selector from a web page, then extracts the version via regex.

| Parameter       | Required | Default | Description                                                                                         |
| --------------- | -------- | ------- | --------------------------------------------------------------------------------------------------- |
| `url`           | Yes      | —       | Target web page URL                                                                                 |
| `selector`      | Yes      | —       | CSS selector                                                                                        |
| `version-regex` | Yes      | —       | Regex to extract version from the element's text                                                    |
| `headers`       | No       | —       | Custom HTTP request headers (see note below)                                                        |
| `entire-tag`    | No       | `false` | If `true`, regex searches the entire element HTML (including attributes) instead of just inner text |
| `timeout`       | No       | `30`    | Timeout in seconds for HTTP requests                                                                |

```toml
[softwares.sources.webpage-tag]
url = "https://example.com/download"
selector = ".version-tag"
version-regex = 'v(?P<version>[0-9.]+)'

[softwares.sources.webpage-tag.headers]
Referer = "https://example.com"
```

### `webpage-text`

Fetches the full text content of a web page and searches for a version pattern using regex.

| Parameter       | Required | Default | Description                                   |
| --------------- | -------- | ------- | --------------------------------------------- |
| `url`           | Yes      | —       | Target web page URL                           |
| `version-regex` | Yes      | —       | Regex to extract version from the entire page |
| `headers`       | No       | —       | Custom HTTP request headers (see note below)  |
| `timeout`       | No       | `30`    | Timeout in seconds for HTTP requests          |

```toml
[softwares.sources.webpage-text]
url = "https://example.com/version.txt"
version-regex = '(?P<version>.+)'
```

### `winget`

Queries the Windows Package Manager (WinGet) Source V2 cache for package versions.

| Parameter       | Required | Default                                  | Description                                                                                                                                                                                          |
| --------------- | -------- | ---------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `winget-id`     | Yes      | —                                        | WinGet package ID                                                                                                                                                                                    |
| `version-regex` | No       | —                                        | Optional regex to extract a clean version from the raw WinGet version string (e.g. to strip a `v` prefix or pre-release suffix). When omitted, the raw version from the package cache is used as-is. |
| `source-url`    | No       | `https://cdn.winget.microsoft.com/cache` | Custom WinGet cache source URL                                                                                                                                                                       |
| `timeout`       | No       | `30`                                     | Timeout in seconds for HTTP requests                                                                                                                                                                 |

```toml
[softwares.sources.winget]
winget-id = "7zip.7zip"
```

With version-regex and version-type:

```toml
[softwares.sources.winget]
winget-id = "Some.Package"
version-regex = 'v(?P<version>[0-9.]+)'
version-type = "dotted"
```

The WinGet cache is automatically refreshed during the `check` command's pre-scan phase (each unique `source-url` is refreshed only once).

---

## Common Parameters

### Custom Request Headers `headers`

`fixed-link`, `json`, `webpage-script`, `webpage-tag`, `webpage-text` support custom HTTP request headers via the `headers` parameter. Specify it as a sub-table in TOML:

```toml
[softwares.sources.webpage-tag.headers]
User-Agent = "MyCustomAgent/1.0"
Referer = "https://example.com"
Cookie = "session=abc123"
```

### Version Type `version-type`

Specifies the version type for a source, used by the `list` command to merge sources of the same type within a channel. The default depends on the source type (see table below).

> **Note:** `version-type` is meaningful only for sources that extract a version string via `version-regex`, `version-in-filename`, or `version-in-url`. For `winget`, the source version is built-in so the field is optional without `version-regex`.

| Value        | Description                                                                                                                                |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------ |
| `"text"`     | Plain text. No merging — each source is shown individually.                                                                                |
| `"dotted"`   | Dotted numeric version (e.g. `1.2.3`, `0.1.3.4-beta1+git2`). Sources are merged by semantic comparison. **Default for most source types.** |
| `"date"`     | Date only (e.g. `2024-01-15` or `2024.01.15`). Sources are merged chronologically.                                                         |
| `"datetime"` | Date with time (e.g. `2024-01-15 10:30:00`). Sources are merged chronologically.                                                           |

**Per-source defaults:**

| Source type                             | Default `version-type` | Notes                                                                                                      |
| --------------------------------------- | ---------------------- | ---------------------------------------------------------------------------------------------------------- |
| `fixed-link` (no `version-in-*`)        | `datetime`             | Falls back to `Last-Modified`/`Date` headers. `version-type` is ignored (type is always `datetime`).       |
| `fixed-link` (with `version-in-*`)      | `dotted`               | User may override with any type.                                                                           |
| `github-repo`                           | `text`                 | Commit SHA — always `text`. `version-type` is not supported. Uses `sha-length` instead of `version-regex`. |
| `webpage-script`                        | `dotted`               | `version-regex` is required. `script-src-regex` optionally filters scripts.                                |
| `winget`                                | `dotted`               | `version-regex` is optional. `version-type` can be set independently.                                      |
| All others (github-release, json, etc.) | `dotted`               | `version-regex` is required by the source. `version-type` is optional (defaults to `dotted`).              |

When multiple sources on the same channel share a non-`"text"` type, the `list` command merges them into a single row showing the latest version. Merge rules:

- **`"dotted"`**: Compare numeric segments segment-by-segment (shorter arrays are zero-padded). Prefer more segments (e.g. `5.3.0` > `5.3`); when segment count is equal, prefer shorter text without leading zeros (e.g. `3.10.303.10` > `3.010.0303.0010`).
- **`"date"`** / **`"datetime"`**: Pick the most recent date or datetime.
- **`"text"`**: No merging — each source is displayed individually.

```toml
[softwares.sources.github-release]
repo = "ip7z/7zip"
version-regex = '(?P<version>.+)'
version-type = "dotted"
```

`version-type` follows the normal parameter inheritance rules (channel overrides software) and can also be set in custom source templates.

---

## Custom Sources `[[sources]]`

Custom sources allow you to define parameter templates based on an existing source type (`base`), and reference them by name in software configurations.

```toml
[[sources]]
name = "my-app-github"        # Custom source name
base = "github-release"       # Base type: a built-in source type only
description = "My custom GitHub release source"  # User-editable description (optional)

# Declare expected parameters (supplied by the referencing software in params)
[[sources.args]]
name = "project"              # Parameter name
required = true               # Whether it is required
description = "Target project name"  # Arg description (optional)

[[sources.args]]
name = "token"
required = false
description = "GitHub API token"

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

| Condition       | Description                                                     |
| --------------- | --------------------------------------------------------------- |
| `arg-exists`    | Injects extra parameters when the specified argument is present |
| `arg-not-exist` | Injects extra parameters when the specified argument is absent  |

### Parameter Templates

In custom source `params`, the `{arg_name}` syntax references values supplied by the caller (template substitution is performed via `strfmt`).

### Base Type Restriction

The `base` must be a built-in source type. Custom sources cannot inherit from other custom sources.

### Using Custom Sources

Reference a custom source by its `name` as the source table key in your software configuration:

```toml
[softwares.sources.my-app-github]
project = "my-app"
```

### Source Instance Descriptions

Each source instance under a software or channel can have its own `description` field, stored as a key inside the source's parameter table. It is displayed in the CLI `show` command and the GUI Dashboard.

The field labels the definition it is written on and is **not inherited**: a channel-level source that omits `description` shows none, even when the software-level source of the same type has one. Real configuration parameters, by contrast, are merged — see [Configuration Merge Rules](#configuration-merge-rules).

```toml
[softwares.channels.sources.github-release]
description = "Tags page"
repo = "ip7z/7zip"
type = "tag"
version-regex = '(?P<version>.+)'
```

## Configuration Merge Rules

1. `resolve_sources()` merges source configurations from the **repo level**, **software level** and **channel level**, in that order
2. Channel-level parameters override software-level parameters, which override repo-level parameters, for the same source type
3. If a channel has no sources defined, only software-level and repo-level sources are used (no override needed)
4. Custom sources (`Custom`) are recursively resolved into concrete types via the `[[sources]]` template definitions
5. The final `SourceConfig` contains only concrete source types (`GitHubRelease`, `WinGet`, etc. — no `Custom` entries remain)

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

> **Important:** The `version` capture group should match only the raw version number. Any `v`/`V` prefix or other decoration must be excluded by positioning `v?` etc. _outside_ the named group, as shown in the second example. The program's version comparison logic expects clean version strings and does not strip prefixes.```
