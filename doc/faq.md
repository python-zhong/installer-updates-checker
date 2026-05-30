# FAQ

## Why am I getting 403 Forbidden from some websites (e.g., MySQL downloads)?

Some websites are protected by CDN bot detection (e.g., Akamai). These services
inspect the `User-Agent` header and the TLS fingerprint to decide whether to
block a request.

By default, `webpage-*` and `fixed-link` sources send a browser-like
User-Agent:

```
Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36
```

When the `no-browser-ua = true` option is set, they send:

```
instckr/0.0.1
```

If a site blocks both, try overriding the `User-Agent` via the `headers` option:

```toml
[softwares.sources.webpage-tag.headers]
User-Agent = "curl/8.19.0"
```

This works cross-platform because only the header value changes — the TLS stack
is platform-native (schannel on Windows, SecureTransport on macOS, OpenSSL on
Linux), which matches what tools like `curl` use on each platform.

**Why not always use a curl-like User-Agent?** Some sites block non-browser
User-Agents, so the default browser UA is the best compromise.

## What TLS library does instckr use?

`reqwest` with its default `native-tls` backend:

- **Windows**: schannel
- **macOS**: SecureTransport
- **Linux**: OpenSSL

This is generally preferred over `rustls` because:

- It reuses the system's certificate store (no CA bundle management)
- The TLS fingerprint varies by platform, which is harder for bot detection to
  flag
- rustls has a single, globally-identical fingerprint that is easily identified

## Should I set `no-browser-ua = true`?

Only if a site specifically rejects the browser User-Agent. In most cases the
default (browser UA) works better because:

- Many CDNs and WAFs expect a `Mozilla/5.0` prefix
- The `instckr/0.0.1` User-Agent is easily blocked

The option exists for sites that serve different content to browsers vs. other
clients.

## My CSS selector doesn't match anything — how do I debug?

The error message now identifies which sub-part of a compound selector (split
by `>`) failed. For example:

```
selector 'div > .version > span' did not match:
  part 1  'div'  — matched (3)
  part 2  '.version'  — no match
```

This tells you exactly where the chain broke. Use the
built-in **Selector Extractor** in the GUI to visually
explore the page's HTML structure and generate valid selectors.

## How do I check whether a selector works before putting it in repo.toml?

Use a temp software entry in `repo.toml` and run `instckr check --include-ids <id>`
to verify. The error message now identifies which sub-part of a compound selector
(if any) failed, helping you debug step by step.

## Can I add custom HTTP headers to a request?

Yes. All HTTP source types (`webpage-tag`, `webpage-text`, `fixed-link`, `json`)
support a `headers` table:

```toml
[softwares.sources.webpage-tag.headers]
Referer = "https://example.com"
Cookie = "session=abc123"
```

Custom headers override the defaults (including `Accept` and `User-Agent` if
you specify them).

## How do I find the right `version-regex`?

The regex must contain a named capture group `(?P<version>...)`. Examples:

| Source text          | Regex                          | Matches |
| -------------------- | ------------------------------ | ------- |
| `v1.2.3`             | `v(?P<version>.+)`             | `1.2.3` |
| `Version 4.5.6`      | `Version (?P<version>[0-9.]+)` | `4.5.6` |
| `file-1.2.3-x64.exe` | `file-(?P<version>[0-9.]+)`    | `1.2.3` |

Test your regex with any regex tester before adding it to the config.

## Why does `webpage-tag` see different content than my browser?

`webpage-tag` fetches **raw server-side HTML** — no
JavaScript is executed. If the page renders content dynamically with JS, that
content won't appear. Some SPAs (single-page applications) serve an empty
shell and populate everything via JS; these aren't suitable for `webpage-tag`.

## What's the difference between `current.db` and `local.db`?

- `current.db` — the latest versions fetched from sources
- `local.db` — the versions you've acknowledged as the baseline

The `list` command reports differences between them:

```bash
instckr list    # shows softwares where current != local
```

Run `instckr refresh` to copy `current.db` into `local.db` after reviewing
updates.

## How do I skip a specific software during check?

```bash
instckr check --exclude-ids "7zip.7zip,vlc.vlc"
```

Or check only specific ones:

```bash
instckr check --include-ids "firefox.firefox"
```

## Can I check multiple channels for the same software?

Yes. Each channel can have its own sources (or override the software-level
sources):

```toml
[[softwares]]
id = "example.app"
name = "Example App"

[softwares.sources.github-release]
repo = "owner/repo"

[[softwares.channels]]
name = "stable"
# inherits software-level sources

[[softwares.channels]]
name = "beta"
# channel-level sources override software-level sources
```

## How do I use `external-command`?

The source runs a command and matches its stdout against `version-regex`:

```toml
[softwares.sources.external-command]
arg0 = "python3"
arg1 = "fetch_json.py"
arg2 = "https://api.github.com/repos/owner/repo/releases/latest"
arg3 = "tag_name"
version-regex = 'v(?P<version>.+)'
```

Pre-built scripts are in `tools/scripts/`.

## GitHub API returns 401 / rate-limited

If the repository is private or you hit the unauthenticated rate limit, add an
API key to the source params:

```toml
[softwares.sources.github-release]
api-key = "ghp_xxxxxxxxxxxxxxxxxxxx"
```

The key is used as a Bearer token in the `Authorization` header.

## What is `repo.lock`?

When you run `instckr check` or other commands, the CLI creates a `repo.lock`
file in the data directory containing its process ID. The lock is automatically
deleted when the command finishes or is interrupted.

If you see an error like:

```
repo.lock found (PID 12345) — another instance may be using this directory.
If that PID no longer exists, delete repo.lock and try again.
```

It means another `instckr` process is already using this directory, or a
previous process left a stale lock file behind. Check if PID 12345 is still
alive; if not, delete `repo.lock` manually and retry.

Alternatively, you can set the `GH_TOKEN` environment variable. It will be used
as a fallback when `api-key` is not specified in the config:

```bash
export GH_TOKEN="ghp_xxxxxxxxxxxxxxxxxxxx"
instckr check
```
