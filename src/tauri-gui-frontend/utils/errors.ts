/**
 * Error helpers for Tauri command failures.
 *
 * Commands that need the frontend to react differently report a stable,
 * app-owned token rather than leaving it to guess from OS text. The token is
 * defined once on the Rust side as `MISSING_REPO_BRAND`
 * (`src/crates/tauri-gui/src/commands.rs`) and mirrored here — keep them in
 * sync.
 *
 * Why this replaced substring matching: the old checks looked for `"No such
 * file"`, `"os error 2"` or `"NotFound"`, which depend on the platform, the
 * locale and the Rust version, and which treated *any* unrelated error
 * containing those words as "no config yet" instead of showing it to the user.
 */

/** Mirrors `commands::MISSING_REPO_BRAND` in the Rust crate. */
export const MISSING_REPO_BRAND = "instckr:missing-repo";

/** Mirrors the prefix `validate_config` puts on validation failures. */
export const VALIDATION_PREFIX = "Validation issues:";

/** Mirrors the word `repo.lock` uses in the lock-conflict message. */
export const LOCK_MARKER = "repo.lock";

/** Best-effort text for any thrown value (commands reject with strings). */
function asText(err: unknown): string {
    if (typeof err === "string") return err;
    if (typeof err === "object" && err !== null) {
        const maybe = err as { message?: unknown; kind?: unknown };
        if (typeof maybe.message === "string") return maybe.message;
        if (typeof maybe.kind === "string") return maybe.kind;
    }
    return String(err);
}

/** True when another process holds `repo.lock` for this data directory. */
export function isLocked(err: unknown): boolean {
    return asText(err).includes(LOCK_MARKER);
}

/** True when the document parsed but failed semantic validation. */
export function isValidationError(err: unknown): boolean {
    return asText(err).includes(VALIDATION_PREFIX);
}

/** True when the command failed because no `repo.toml` is open (yet). */
export function isMissingRepo(err: unknown): boolean {
    return asText(err).includes(MISSING_REPO_BRAND);
}

/** A human-readable message for any thrown value. */
export function errorMessage(err: unknown): string {
    return asText(err);
}
