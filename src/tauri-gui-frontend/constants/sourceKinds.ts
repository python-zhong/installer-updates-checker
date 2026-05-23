// ── Source schema types (matching Rust backend) ──────────────────────────────

export interface ParamHint {
  name: string;
  param_type: string;
  required: boolean;
}

export interface SourceSchema {
  kind: string;
  params: ParamHint[];
}

// ── Async schema loader (calls backend #[derive(Param)] metadata) ────────────
// This is the single source of truth — adding a field to a `#[derive(Param)]`
// struct in Rust automatically updates the returned schemas everywhere.

let _schemas: SourceSchema[] | null = null;
let _loading: Promise<SourceSchema[]> | null = null;

export async function loadSchemas(): Promise<SourceSchema[]> {
  if (_schemas) return _schemas;
  if (_loading) return _loading;
  _loading = (async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    _schemas = await invoke<SourceSchema[]>("get_source_schemas");
    return _schemas;
  })();
  return _loading;
}

// ── Sync fallback constants (kept in sync with Rust sources.rs) ─────────────
// These are used for SSR-safe initial render and as fallback when invoke()
// is unavailable (dev mode without Tauri). They MUST match the Rust definitions.

export const SOURCE_KINDS = [
  "github-release",
  "github-tag",
  "github-repo",
  "winget",
  "webpage-tag",
  "webpage-text",
  "fixed-link",
  "external-command",
  "json",
  "sourceforge-release",
];

export const SOURCE_PARAMS: Record<string, string[]> = {
  "github-release": ["repo", "type", "include-prerelease", "version-regex", "version-type", "api-key", "base-url", "timeout"],
  "github-tag": ["repo", "version-regex", "version-type", "api-key", "base-url", "timeout"],
  "github-repo": ["repo", "branch", "sha-length", "api-key", "base-url", "timeout"],
  winget: ["winget-id", "version-regex", "version-type", "source-url", "timeout"],
  "webpage-tag": ["url", "selector", "version-regex", "version-type", "entire-tag", "headers", "no-browser-ua", "timeout"],
  "webpage-text": ["url", "version-regex", "version-type", "headers", "no-browser-ua", "timeout"],
  "fixed-link": ["url", "version-in-filename", "version-in-url", "headers", "version-type", "no-browser-ua", "timeout"],
  "external-command": ["arg0", "version-regex", "version-type", "env", "cwd", "timeout"],
  json: ["url", "json-path", "version-regex", "version-type", "method", "data", "headers", "no-browser-ua", "timeout"],
  "sourceforge-release": ["project", "version-regex", "version-type", "platform", "timeout"],
};

export const REQUIRED_PARAMS: Record<string, string[]> = {
  "github-release": ["repo", "type", "version-regex"],
  "github-tag": ["repo", "version-regex"],
  "github-repo": ["repo"],
  winget: ["winget-id"],
  "webpage-tag": ["url", "selector", "version-regex"],
  "webpage-text": ["url", "version-regex"],
  "fixed-link": ["url"],
  "external-command": ["arg0", "version-regex"],
  json: ["url", "json-path", "version-regex"],
  "sourceforge-release": ["project", "version-regex"],
};

export const BOOLEAN_PARAMS = new Set([
  "include-prerelease",
  "no-browser-ua",
]);

export const OBJECT_PARAMS = new Set([
  "headers",
]);

export const NUMBER_PARAMS = new Set([
  "timeout",
]);

// ── Schema-backed helpers (preferred over hardcoded constants) ───────────────
// These query the backend-loaded schemas and fall back to the hardcoded constants.

export function getCachedSchemas(): SourceSchema[] | null {
  return _schemas;
}
