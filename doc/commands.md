# Commands Reference

## Global Flags

These flags must be placed **before** the subcommand:

| Flag                | Description                                             |
| ------------------- | ------------------------------------------------------- |
| `--color <MODE>`    | Color mode: `auto`, `always`, `never` (default: `auto`) |
| `--data-dir <PATH>` | Override the instance data directory                    |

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
instckr check --exclude-ids "vim.vim:nightly,firefox:beta"   # exclude specific channels
instckr check --include-ids "firefox:stable:beta,chrome"     # mix channel and software-level
instckr check --retry 3
```

| Flag                  | Description                                                                                                                                                                                                                                                                                 |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `-q`, `--quiet`       | Suppress per-source output                                                                                                                                                                                                                                                                  |
| `--include-ids <IDS>` | Comma-separated list of items to check. Use `id:channel` to select a specific channel. Channels can be split further with `:` (e.g. `vim.vim:stable:beta` selects both channels). Plain ids select all channels of that software (exact match, case-insensitive)                            |
| `--exclude-ids <IDS>` | Comma-separated list of items to skip. Use `id:channel` to exclude a specific channel. Channels can be split further with `:` (e.g. `vim.vim:stable:beta` excludes both channels). Plain ids skip all channels of that software — overrides `--include-ids` (exact match, case-insensitive) |
| `--retry <N>`         | Retry failed checks up to N times (default: 3)                                                                                                                                                                                                                                              |

> See [ID Filter Syntax](#id-filter-syntax) for the token format specification.

## `list` — List Configured Software

Lists all configured software, showing update status by comparing `current.db` against `local.db`.

```bash
instckr list
instckr list --format json
instckr list --include-id "7zip.7zip"
instckr list --include-name "7-Zip"
```

| Flag                    | Description                                                 |
| ----------------------- | ----------------------------------------------------------- |
| `--format <FORMAT>`     | Output format: `table` (default) or `json`                  |
| `--include-id <ID>`     | Filter by software id (substring match, case-insensitive)   |
| `--include-name <NAME>` | Filter by software name (substring match, case-insensitive) |
| `-o`, `--only-outdated` | Only show softwares with updates available                  |
| `--with-check-time`     | Include last check time in the output                       |

> `--include-id` and `--include-name` are mutually exclusive. Both use substring matching — e.g. `--include-id "7zip"` matches `7zip.7zip`.

## `show` — Show Software Details

Displays detailed per-source info for a single software by its id, including
version info, check time, and any download URLs with their descriptions.

```bash
instckr show 7zip.7zip
instckr show 7zip.7zip --format json
```

| Flag                | Description                               |
| ------------------- | ----------------------------------------- |
| `--format <FORMAT>` | Output format: `text` (default) or `json` |

## `refresh` — Acknowledge Current Versions

Copies entries from `current.db` into `local.db`, acknowledging checked versions as the new baseline.

```bash
instckr refresh
instckr refresh -q
instckr refresh --include-ids "7zip.7zip,vlc.vlc"
instckr refresh --exclude-ids "7zip.7zip"
```

| Flag                  | Description                                                                              |
| --------------------- | ---------------------------------------------------------------------------------------- |
| `-q`, `--quiet`       | Suppress per-source output                                                               |
| `--include-ids <IDS>` | Comma-separated list of items to refresh. Use `id:channel` to select a specific channel. |
| `--exclude-ids <IDS>` | Comma-separated list of items to skip. Use `id:channel` to skip a specific channel.      |

> See [ID Filter Syntax](#id-filter-syntax) for the token format specification.

## `repo` — Manage Configuration File

Provides a CLI interface for modifying `repo.toml` without editing it by hand. Changes are written using `toml_edit` which preserves comments and formatting of untouched entries.

### `repo source-config` — Repo-level Defaults

Manages the `[config]` section which defines default parameters applied to all sources of a given type. Each source type becomes a sub-table key under `[config]`:

```toml
[config.json]
method = "POST"
```

```bash
# Add a default config for the json source type
instckr repo source-config add json

# Remove it
instckr repo source-config remove json

# Set a parameter (value type: auto)
instckr repo source-config set json method=POST --value-type string

# Unset a parameter
instckr repo source-config unset json method
```

| Flag                  | Description                                                                             |
| --------------------- | --------------------------------------------------------------------------------------- |
| `source_type`         | Source type key (e.g. `json`, `github-release`)                                         |
| `kv`                  | Key=value parameters to set                                                             |
| `--value-type <TYPE>` | Value interpretation mode: `auto`, `string`, `bool`, `json`, `number` (default: `auto`) |

> **Value types:**
>
> - `auto` — infer type from value (`true`/`false` → bool, numbers → number, others → string)
> - `string` — always treat as string
> - `bool` — parse as boolean (`true`/`false`)
> - `json` — parse as JSON value
> - `number` — parse as integer or float

### `repo software` — Software Entries

Manages the `[[softwares]]` section: add, modify, or remove software entries.

```bash
# Add a new software (creates a stable channel automatically)
instckr repo software add some.id "Some App"
instckr repo software add some.id "Some App" --description "File archiver"

# Modify id, display name, and/or description
instckr repo software modify some.id --new-id other.id --new-name "Other App"
instckr repo software modify some.id --description "Updated description"
instckr repo software modify some.id --description ""  # clear description

# Remove a software
instckr repo software remove other.id
instckr repo software remove other.id -y    # skip confirmation
```

#### `repo software source-config` — Software Sources

Manage the `[softwares.sources]` sub-table for a specific software. Each source type is a key in the table:

```toml
[softwares.sources.json]
url = "https://example.com/api.json"
```

```bash
# Add a source to a software
instckr repo software source-config add some.id json

# Set a parameter on that source (value type: auto)
instckr repo software source-config set some.id json url=https://example.com/api.json

# Unset a parameter
instckr repo software source-config unset some.id json url

# Remove the entire source
instckr repo software source-config remove some.id json
```

| Flag                  | Description                                                                             |
| --------------------- | --------------------------------------------------------------------------------------- |
| `id`                  | Software id                                                                             |
| `source_type`         | Source type key (e.g. `json`, `github-release`)                                         |
| `kv`                  | Key=value parameters to set                                                             |
| `--value-type <TYPE>` | Value interpretation mode: `auto`, `string`, `bool`, `json`, `number` (default: `auto`) |

> **Value types:**
>
> - `auto` — infer type from value (`true`/`false` → bool, numbers → number, others → string)
> - `string` — always treat as string
> - `bool` — parse as boolean (`true`/`false`)
> - `json` — parse as JSON value
> - `number` — parse as integer or float

#### `repo software channel` — Software Channels

Manage the `[[softwares.channels]]` array.

```bash
# Add a channel
instckr repo software channel add some.id beta
instckr repo software channel add some.id beta --description "Beta releases"

# Rename a channel and/or update description
instckr repo software channel modify some.id beta --new-name preview
instckr repo software channel modify some.id beta --description "Updated desc"
instckr repo software channel modify some.id beta --description ""  # clear description

# Remove a channel
instckr repo software channel remove some.id preview
instckr repo software channel remove some.id preview -y
```

##### `repo software channel source` — Channel Sources

Manage the `[softwares.channels.sources]` sub-table within a channel. Same operations as software source-config, but scoped to a specific channel.

```bash
instckr repo software channel source add some.id stable json
instckr repo software channel source set some.id stable json url=https://example.com/api.json
instckr repo software channel source unset some.id stable json url
instckr repo software channel source remove some.id stable json
```

| Flag                  | Description                                                                             |
| --------------------- | --------------------------------------------------------------------------------------- |
| `id`                  | Software id                                                                             |
| `channel`             | Channel name                                                                            |
| `source_type`         | Source type key (e.g. `json`, `github-release`)                                         |
| `kv`                  | Key=value parameters to set                                                             |
| `--value-type <TYPE>` | Value interpretation mode: `auto`, `string`, `bool`, `json`, `number` (default: `auto`) |

> **Value types:**
>
> - `auto` — infer type from value (`true`/`false` → bool, numbers → number, others → string)
> - `string` — always treat as string
> - `bool` — parse as boolean (`true`/`false`)
> - `json` — parse as JSON value
> - `number` — parse as integer or float

### `repo costom-source` — Custom Source Templates

Manages the `[[sources]]` section where reusable source templates are defined.

```bash
# Define a new custom source based on github-release
instckr repo costom-source add my-rel --base github-release
instckr repo costom-source add my-rel --base github-release --description "My custom source"

# Modify name, base type, and/or description
instckr repo costom-source modify my-rel --new-name my-rel2 --new-base json
instckr repo costom-source modify my-rel --description "Updated description"
instckr repo costom-source modify my-rel --description ""  # clear description

# Remove a custom source
instckr repo costom-source remove my-rel
instckr repo costom-source remove my-rel -y
```

#### `repo costom-source args` — Argument Definitions

Manage the `[[sources.args]]` array that declares required and optional arguments for the template.

```bash
# Add a required argument
instckr repo costom-source args add my-rel repo --required
instckr repo costom-source args add my-rel repo --required --description "Repository name"

# Add an optional argument
instckr repo costom-source args add my-rel token --required false

# Modify an existing argument's required flag or description
instckr repo costom-source args modify my-rel token --description "API token"
instckr repo costom-source args modify my-rel token --required true

# Remove an argument definition
instckr repo costom-source args remove my-rel repo
```

#### `repo costom-source params` — Parameter Templates

Manage the `[sources.params]` table and conditional parameters (`[[sources.params.if]]`).

```bash
# Set template parameters (uses {arg_name} substitution)
instckr repo costom-source params set my-rel repo={repo} token={api-key} --value-type string

# Or only when the arg does not exist
instckr repo costom-source params set my-rel use-default=true \
  --condition token not-exist

# Remove a plain parameter
```

| Flag                     | Description                                                                             |
| ------------------------ | --------------------------------------------------------------------------------------- |
| `name`                   | Custom source name                                                                      |
| `kv`                     | Key=value parameters to set                                                             |
| `--condition <ARG> <OP>` | Conditional injection: `exists` or `not-exist`                                          |
| `--value-type <TYPE>`    | Value interpretation mode: `auto`, `string`, `bool`, `json`, `number` (default: `auto`) |

> **Value types:**
>
> - `auto` — infer type from value (`true`/`false` → bool, numbers → number, others → string)
> - `string` — always treat as string
> - `bool` — parse as boolean (`true`/`false`)
> - `json` — parse as JSON value
> - `number` — parse as integer or float

### How It Works

1. All `repo` commands parse `repo.toml`, modify the in-memory document, and write it back
2. Entries not touched by the operation keep their original comments and formatting (via `toml_edit`)
3. The `-y` / `--yes` flag skips the confirmation prompt on destructive operations
4. Source types are stored as sub-table keys (`[config.json]`, `[softwares.sources.json]`) rather than array entries — this prevents duplicate source types at the same level by construction

## `validate` — Validate Configuration

Validates the correctness of `repo.toml` without connecting to any sources or databases.
Reports issues such as:

- Duplicate software IDs
- References to undefined custom sources
- Missing required parameters, type mismatches, and unknown parameters (with "did you mean?" suggestions)
- Container tables with no source parameters (potential typos)

```bash
instckr validate
instckr validate --format json
instckr --data-dir /path/to/instance validate
```

| Option              | Description                               |
| ------------------- | ----------------------------------------- |
| `--format <FORMAT>` | Output format: `text` (default) or `json` |

> **Note:** Validation respects the parameter inheritance model (config → software → channel merge). Software-level required parameters are only checked when the software has no channels (since channels fill in the gaps). Custom source template parameters skip required checks (they are filled at resolve time).

## ID Filter Syntax

The `--include-ids` and `--exclude-ids` flags (used by `check`, `refresh`)
accept a comma-separated list of tokens. Each token has the following syntax:

| Token pattern    | Meaning                                                   |
| ---------------- | --------------------------------------------------------- |
| `id`             | Select all channels of the software matching `id` (exact) |
| `id:channel`     | Select a specific channel                                 |
| `id:ch1:ch2`     | Select multiple channels of the same software             |
| `id:ch1:ch2:ch3` | Any number of channels can be listed after the first `:`  |

**Token validation rules:**

- Empty entries from consecutive commas (e.g. `vim.vim,,other`) are silently ignored.
- A bare `:` (no id, no channel) emits a warning and is skipped.
- Tokens starting with `:` (e.g. `:stable`) emit a warning and are skipped.
- Tokens with an empty channel name (trailing `:` like `vim.vim:stable:beta:`,
  or double `::` like `vim.vim::stable`) emit a warning and are skipped.

Comparison is **case-insensitive** and **exact-match** (no substring or wildcard).

## How It Works

1. `check` queries all configured sources and writes results to `current.db`
2. `refresh` copies entries from `current.db` to `local.db` (acknowledging them as the new baseline)
3. `list` shows which softwares have updates available by comparing `current.db` against `local.db`
4. `show` displays detailed per-source info for a single software

Configurations can define multiple **channels** per software (e.g. `stable`, `beta`) and merge source definitions across software-level and channel-level for flexibility.
