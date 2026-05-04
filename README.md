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

## Source Types

| Type | Description |
|------|-------------|
| `github-release` | Latest GitHub Release (tag or title) |
| `github-repo`    | Latest commit SHA of a repo branch |
| `webpage-tag`    | CSS selector matched element text |
| `webpage-text`   | Full page text regex search |
| `fixed-link`     | HEAD request (filename/date strategy) |
| `external-command` | Execute an external command and parse stdout |
| `sourceforge-release` | Latest release from SourceForge (`best_release.json`) |
| `winget`         | Windows Package Manager cache |

## Commands

| Command | Description |
|---------|-------------|
| `check`   | Query all sources, store results in `current.db` |
| `list`    | List configured softwares (table or JSON) |
| `show`    | Show detailed info for a software by id |
| `refresh` | Copy `current.db` entries into `local.db` |

### Global Flags

| Flag | Description |
|------|-------------|
| `--color <MODE>` | Color mode: `auto`, `always`, `never` (default: `auto`) |
| `--data-dir <PATH>` | Override data directory |

### Check Options

| Flag | Description |
|------|-------------|
| `-q`, `--quiet` | Suppress per-source output |
| `--include-ids <IDS>` | Comma-separated list of software ids to check |
| `--exclude-ids <IDS>` | Comma-separated list of software ids to skip |
| `--retry <N>` | Retry failed checks up to N times |

## Tools

### fetch_json.py

A Python 3 script that fetches JSON from a URL and extracts a value using a dot-separated
path.  Designed for use as an `external-command` data source in `repo.toml`.

```bash
python3 tools/scripts/fetch_json.py <url> <json-path>
```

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

The repository ships ready-to-use scripts under `tools/scripts/`.  Copy one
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

1. `check` queries all configured sources and writes results to `current.db`
2. `refresh` copies entries from `current.db` to `local.db` (acknowledging them as the new baseline)
3. `list` shows which softwares have updates available by comparing `current.db` against `local.db`
4. `show` displays detailed per-source info for a single software

Configurations can define multiple **channels** per software (e.g. `stable`, `beta`) and merge
source definitions across software-level and channel-level for flexibility.
