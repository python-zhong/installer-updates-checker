# Installer Updates Checker

[中文版](README_cn.md)

A CLI tool that checks for updates of software installers by querying multiple sources
(GitHub releases, web pages, WinGet, etc.). Results are cached in SQLite databases for
offline reference and incremental checking.

## Quick Start

```bash
# Check all configured softwares for updates
instckr check

# List configured softwares
instckr list

# Show detailed info for a specific software
instckr show 7zip.7zip

# Check only specific software (comma-separated ids)
instckr check --include-ids "7zip.7zip,vlc.vlc"

# Refresh local.db from current.db (acknowledge checked versions as current)
instckr refresh
```

## Installation

```bash
cargo build --release
```

The binary is `instckr` (under `target/release/`).

## Configuration

Create a `repo.toml` file in the current directory (or use `--data-dir` /
`INSTUPD_DATA_DIR`). See [doc/config-file.md](doc/config-file.md) for the full reference.
If you run into issues, check [doc/faq.md](doc/faq.md).

```toml
[[softwares]]
id = "7zip.7zip"
name = "7-Zip"

[[softwares.sources]]
source = "winget"
[softwares.sources.params]
winget-id = "7zip.7zip"

[[softwares.channels]]
name = "stable"
```

Custom source templates can be defined via `[[sources]]` to avoid repeating
common configuration — see [doc/config-file.md](doc/config-file.md#custom-sources)
for details.

## Source Types

| Type                  | Description                                                     |
| --------------------- | --------------------------------------------------------------- |
| `github-release`      | Latest GitHub Release (tag or title)                            |
| `github-repo`         | Latest commit SHA of a repo branch                              |
| `github-tag`          | Latest git tag from a GitHub repository                         |
| `webpage-tag`         | CSS selector matched element text                               |
| `webpage-script`      | Fetches scripts from web page, extracts version from JS content |
| `webpage-text`        | Full page text regex search                                     |
| `fixed-link`          | HEAD request (filename/date strategy)                           |
| `external-command`    | Execute an external command and parse stdout                    |
| `json`                | Fetch JSON from a URL and extract a value                       |
| `sourceforge-release` | Latest release from SourceForge (`best_release.json`)           |
| `winget`              | Windows Package Manager cache                                   |

## Commands

See [doc/commands.md](doc/commands.md) for the full commands reference (`init`, `check`, `list`, `show`, `refresh`, `repo`).

## Tools

### fetch_json.py

A Python 3 script that fetches JSON from a URL and extracts a value using a dot-separated
path. Designed as a demo for writing `external-command` data sources in `repo.toml`.

> **Tip:** For the same functionality as a built-in source (no Python required), use the
> [`json`](#source-types) source type — see [doc/config-file.md](doc/config-file.md#json).

```bash
python3 tools/scripts/fetch_json.py [options] <url> <json-path>
```

Supports `--method`, `--data`, `-H`/`--headers`, and `--no-browser-ua` options. See `tools/scripts/README.md` for details.

The path supports dictionary keys and numeric array indices:

```bash
# Extract tag_name from a GitHub release API response
python3 tools/scripts/fetch_json.py \
  https://api.github.com/repos/owner/repo/releases/latest \
  tag_name

# Index into an array, then a key
python3 tools/scripts/fetch_json.py \
  https://api.github.com/repos/owner/repo/releases \
  0.tag_name

# Extract deeply nested field
python3 tools/scripts/fetch_json.py \
  https://example.com/api/version.json \
  data.results.0.version
```

The repository ships ready-to-use scripts under `tools/scripts/`. Copy one
(or symlink it) into your data directory's `scripts/` folder, then wire it up
in `repo.toml`:

```toml
[[softwares.sources]]
source = "external-command"

[softwares.sources.params]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/wofr06/lessmsi/releases/latest"
arg3 = "tag_name"
version-regex = 'v(?P<version>.+)'
```

### selector-extractor

A GUI tool for visually extracting CSS selectors from static HTML pages. It fetches raw HTML
(via Node.js, no JS execution) and renders it as a syntax-highlighted source view where you
can click any element to generate its CSS selector — compatible with the `scraper` Rust crate.

```bash
cd tools/selector-extractor
npm install
npm start
```

Features:

- Fetch URL or open local HTML file (no JavaScript execution — raw server-side HTML only)
- Click elements in syntax-highlighted source view to generate `scraper`-compatible CSS selectors
- Search by tag name, attribute, or text content with keyboard navigation
- Adjustable sidebar width, language toggle (EN/中文)
- Ideal for writing `webpage-tag` source selectors in `repo.toml`

## How It Works

See [doc/commands.md](doc/commands.md#how-it-works) for the workflow overview.
