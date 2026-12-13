# Installer Updates Checker

[中文版](README_cn.md)

> [!WARNING]
> This project is no longer maintained. Please consider using an alternative.

A CLI tool that checks for updates of software installers by querying multiple sources
(GitHub releases, web pages, WinGet, etc.). Results are cached in SQLite databases for
offline reference and incremental checking. Supports user-editable descriptions on
software, channels, custom sources, and individual source instances.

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

The CLI binary is `instckr` (under `target/release/`).

### Desktop GUI (Tauri)

The repository also ships a **Tauri desktop app** with a graphical interface for managing
configurations, running checks, and browsing results.

**Prerequisites:** [Rust](https://rustup.rs/) and [Node.js](https://nodejs.org/).

```bash
# Install frontend dependencies
npm install

# Development mode (hot-reload)
npm run tauri dev

# Production build
npx tauri build
```

The GUI binary is `Installer Updates Checker GUI` (under `target/release/`
or the system-specific bundle output).

**What's included:**

- **Dashboard** — lists all configured software with update status (compares `current.db`
  vs `local.db`), one row per channel and source. Run checks, refresh acknowledgements,
  search and filter results; click a row to open that software/channel's details.
- **Manage Repository** — full visual editor for `repo.toml`: add, edit and remove
  softwares, channels, sources (with typed parameter editing), custom source templates
  (with arguments and conditional params), and repo-level defaults.
- **Selector Extractor** — fetch raw server-side HTML (no JavaScript execution) or open
  a local HTML file, then click elements in a syntax-highlighted source view to generate
  `scraper`-compatible CSS selectors for `webpage-tag` sources. Features include search
  by tag name/attribute/text content with keyboard navigation, adjustable sidebar width,
  and language toggle (EN/中文).
- **Config Editor** — raw `repo.toml` editing with Monaco editor, syntax highlighting
  and built-in validation.
- **i18n** — English and Simplified Chinese UI, toggleable at any time.
- Dark/light theme, custom monospace font, window state persistence (size & position),
  and startup behavior configuration (restore last directory or always open default).

## Configuration

Create a `repo.toml` file in the current directory (or use `--data-dir` /
`INSTUPD_DATA_DIR`). See [doc/config-file.md](doc/config-file.md) for the full reference.
If you run into issues, check [doc/faq.md](doc/faq.md).

```toml
[[softwares]]
id = "7zip.7zip"
name = "7-Zip"
description = "File archiver"

[softwares.sources.winget]
winget-id = "7zip.7zip"

[[softwares.channels]]
name = "stable"
description = "Stable releases"

[[softwares.channels.sources.github-release.download]]
url = "7z{version}-x64.exe"
prefix-type = "release-download"
description = "Installer"
```

Custom source templates can be defined via `[[sources]]` to avoid repeating
common configuration — see [doc/config-file.md](doc/config-file.md#custom-sources)
for details.

## Source Types

| Type                  | Description                                                     |
| --------------------- | --------------------------------------------------------------- |
| `external-command`    | Execute an external command and parse stdout                    |
| `fixed-link`          | HEAD request (filename/date strategy)                           |
| `github-release`      | Latest GitHub Release (tag or title)                            |
| `github-repo`         | Latest commit SHA of a repo branch                              |
| `github-tag`          | Latest git tag from a GitHub repository                         |
| `gitcode-release`     | Latest GitCode Release (tag or title)                           |
| `gitcode-repo`        | Latest commit SHA of a repo branch (GitCode)                    |
| `gitcode-tag`         | Latest git tag from a GitCode repository                        |
| `json`                | Fetch JSON from a URL and extract a value                       |
| `sourceforge-release` | Latest release from SourceForge (`best_release.json`)           |
| `webpage-script`      | Fetches scripts from web page, extracts version from JS content |
| `webpage-tag`         | CSS selector matched element text                               |
| `webpage-text`        | Full page text regex search                                     |
| `winget`              | Windows Package Manager cache                                   |

## Commands

See [doc/commands.md](doc/commands.md) for the full commands reference (`init`, `check`, `list`, `show`, `refresh`, `repo`, `validate`).

## Tools

Helper scripts for use as `external-command` data sources live under
[`tools/scripts/`](tools/scripts/README.md). Copy them into your data directory's
`scripts/` folder to use them in `repo.toml`.

- **`fetch_json.py`** — fetches JSON and extracts a value by dot-separated path.
  Supports `--method`, `--data`, `-H`/`--headers`.
  For the same functionality without Python, use the built-in [`json`](#source-types) source.

## How It Works

See [doc/commands.md](doc/commands.md#how-it-works) for the workflow overview.

## Project Layout

The Rust code is a workspace of four crates. `instckr-core` is the library: it
owns every shared behaviour and never writes to the terminal. The frontends are
thin shells that parse input, call the core API, and render the results.

The library's entry point is `instckr_core::instance::Instance` — an open
repository. It owns the data directory, `repo.lock`, the parsed configuration and
the databases; `Software`, `Channel` and `Source` are thin handles onto it, and
its `list` / `show` / `check` / `refresh` / `validate` / `add-*` / `set-*` /
`remove-*` / `move-*` methods are the API the CLI and the GUI both use.

| Crate                  | Role                                                                              |
| ---------------------- | --------------------------------------------------------------------------------- |
| `src/crates/core`      | Library: config, sources, check/refresh pipelines, databases, `repo.toml` editing |
| `src/crates/cli`       | `instckr` CLI: argument parsing and terminal output                               |
| `src/crates/tauri-gui` | Tauri desktop GUI: Tauri commands and dialogs over the core API                   |
| `src/crates/macros`    | `#[derive(Param)]` support for source parameter metadata                          |
