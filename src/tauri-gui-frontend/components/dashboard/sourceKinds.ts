// ── Effective source kinds per channel ──────────────────────────────────────

/**
 * One source kind as it applies to a channel instance.
 *
 * A channel has its own configured sources plus every software-level source it
 * does not declare itself: the instance is *inherited*, not copied into the
 * channel. `params` is therefore the definition that provides the instance, so
 * a channel-level definition shadows the software-level one of the same kind.
 */
export interface ChannelSourceKind {
    /** The configured source kind (the custom-source name for `[[sources]]`). */
    kind: string;
    /** True when this channel does not declare `kind` itself. */
    inherited: boolean;
    /** The definition that provides the instance (channel, else software level). */
    params: Record<string, unknown>;
}

/**
 * The source kinds one channel instance resolves to, grouped the way the
 * backend resolves them: channel-declared kinds first, then the software-level
 * kinds the channel inherits.
 *
 * This mirrors the backend so the details modal renders the instances a check
 * actually runs: `instckr_core::show::collect_show_entries` chains
 * `ch.sources.keys()` with `sw.source_configs.keys()` and deduplicates with the
 * channel definition winning, and a source's `description` labels the
 * definition it is written on rather than being inherited (see
 * `doc/config-file.md`, "Source Instance Descriptions").
 *
 * The repository payload is JSON, so within each group the order is the
 * serialized key order rather than the order written in `repo.toml`; only the
 * grouping is part of this contract.
 */
export function channelSourceKinds(
    channelSources: Record<string, Record<string, unknown>> | undefined,
    softwareSources: Record<string, Record<string, unknown>> | undefined,
): ChannelSourceKind[] {
    const own = channelSources ?? {};
    const software = softwareSources ?? {};
    const kinds: ChannelSourceKind[] = Object.entries(own).map(([kind, params]) => ({
        kind,
        inherited: false,
        params,
    }));
    for (const [kind, params] of Object.entries(software)) {
        // `in` would also see Object.prototype members, silently dropping a
        // software-level source whose custom name happens to be e.g.
        // "constructor"; only a kind the channel itself declares shadows.
        if (!Object.prototype.hasOwnProperty.call(own, kind)) {
            kinds.push({ kind, inherited: true, params });
        }
    }
    return kinds;
}
