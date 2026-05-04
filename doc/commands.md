# Commands Reference

## Global Flags

These flags must be placed **before** the subcommand:

| Flag | Description |
|------|-------------|
| `--color <MODE>` | Color mode: `auto`, `always`, `never` (default: `auto`) |
| `--data-dir <PATH>` | Override the instance data directory |

## `init` — Initialize an Instance

Creates a template `repo.toml` in the instance directory (the current directory by default).

```bash
# Create repo.toml in the current directory
instckr init

# Create repo.toml in a custom directory
instckr --data-dir /path/to/instance init
```

The generated file contains a commented-out example to help you get started.

> **Note:** Most commands (`check`, `list`, `show`, `refresh`) will report an error if `repo.toml` does not exist. Use `init` to create one before running those commands.

## `check` — Check for Updates

Queries all configured sources and writes the results to `current.db`.

```bash
instckr check
instckr check -q
instckr check --include-ids "7zip.7zip,vlc.vlc"
instckr check --exclude-ids "7zip.7zip"
instckr check --retry 3
```

| Flag | Description |
|------|-------------|
| `-q`, `--quiet` | Suppress per-source output |
| `--include-ids <IDS>` | Comma-separated list of full software IDs to check (exact match, case-insensitive) |
| `--exclude-ids <IDS>` | Comma-separated list of full software IDs to skip — overrides `--include-ids` (exact match, case-insensitive) |
| `--retry <N>` | Retry failed checks up to N times |

## `list` — List Configured Software

Lists all configured software, showing update status by comparing `current.db` against `local.db`.

```bash
instckr list
instckr list --format json
instckr list --include-id "7zip.7zip"
instckr list --include-name "7-Zip"
```

| Flag | Description |
|------|-------------|
| `--format <FORMAT>` | Output format: `table` (default) or `json` |
| `--include-id <ID>` | Filter by software id (substring match, case-insensitive) |
| `--include-name <NAME>` | Filter by software name (substring match, case-insensitive) |

> `--include-id` and `--include-name` are mutually exclusive. Both use substring matching — e.g. `--include-id "7zip"` matches `7zip.7zip`.

## `show` — Show Software Details

Displays detailed per-source info for a single software by its id.

```bash
instckr show 7zip.7zip
instckr show 7zip.7zip --format json
```

| Flag | Description |
|------|-------------|
| `--format <FORMAT>` | Output format: `text` (default) or `json` |

## `refresh` — Acknowledge Current Versions

Copies entries from `current.db` into `local.db`, acknowledging checked versions as the new baseline.

```bash
instckr refresh
```

## How It Works

1. `check` queries all configured sources and writes results to `current.db`
2. `refresh` copies entries from `current.db` to `local.db` (acknowledging them as the new baseline)
3. `list` shows which softwares have updates available by comparing `current.db` against `local.db`
4. `show` displays detailed per-source info for a single software

Configurations can define multiple **channels** per software (e.g. `stable`, `beta`) and merge source definitions across software-level and channel-level for flexibility.
