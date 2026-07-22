// ── Shared Types ───────────────────────────────────────────────────────────

export interface CustomSourceData {
    name: string;
    base: string;
    description?: string;
    args?: { name: string; required: boolean; description?: string }[];
    params?: Record<string, unknown>;
}

export interface SourceMap {
    [kind: string]: Record<string, unknown>;
}

export interface ChannelData {
    name: string;
    description?: string;
    sources?: SourceMap;
}

export interface SoftwareData {
    id: string;
    name: string;
    description?: string;
    channels?: ChannelData[];
    sources?: SourceMap;
}

// ── Source Params Table ────────────────────────────────────────────────────

function SourceParamsTable({
    kind,
    params,
    onEdit,
    onDelete,
    t,
    compact,
}: {
    kind: string;
    params: Record<string, unknown>;
    onEdit: () => void;
    onDelete: () => void;
    t: (key: string, vars?: Record<string, string | number>) => string;
    compact?: boolean;
}) {
    const entries = Object.entries(params).filter(
        ([k]) => k !== "description" && k !== "download-url" && k !== "download",
    );
    const sourceDescription = params.description as string | undefined;
    return (
        <div style={{ marginTop: compact ? 2 : 4 }}>
            <div
                style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 6,
                    marginBottom: entries.length > 0 ? 4 : 0,
                }}
            >
                <span style={{ color: "var(--accent)", fontWeight: 600, fontSize: 13 }}>
                    {kind}
                </span>
                <button
                    onClick={onEdit}
                    style={{
                        fontSize: 10,
                        padding: "1px 6px",
                        background: "transparent",
                        color: "var(--yellow)",
                    }}
                >
                    {t("common.edit")}
                </button>
                <button
                    onClick={onDelete}
                    style={{
                        fontSize: 10,
                        padding: "1px 6px",
                        background: "transparent",
                        color: "var(--red)",
                    }}
                >
                    ×
                </button>
            </div>
            {sourceDescription && (
                <div
                    style={{
                        fontSize: 12,
                        color: "var(--text-dim)",
                        fontStyle: "italic",
                        marginLeft: compact ? 32 : 56,
                        marginBottom: 4,
                        lineHeight: 1.3,
                    }}
                >
                    {sourceDescription}
                </div>
            )}
            {entries.length > 0 && (
                <table
                    style={{
                        width: "auto",
                        fontSize: 12,
                        marginLeft: compact ? 32 : 56,
                        border: "1px solid var(--surface)",
                        borderCollapse: "collapse",
                    }}
                >
                    <thead>
                        <tr>
                            <th
                                style={{
                                    padding: "2px 8px",
                                    textAlign: "left",
                                    borderBottom: "1px solid var(--surface)",
                                    color: "var(--text-dim)",
                                    fontWeight: 600,
                                    fontSize: 11,
                                    textTransform: "none",
                                    letterSpacing: 0,
                                }}
                            >
                                {t("manage.paramKeyShort")}
                            </th>
                            <th
                                style={{
                                    padding: "2px 8px",
                                    textAlign: "left",
                                    borderBottom: "1px solid var(--surface)",
                                    color: "var(--text-dim)",
                                    fontWeight: 600,
                                    fontSize: 11,
                                    textTransform: "none",
                                    letterSpacing: 0,
                                }}
                            >
                                {t("manage.paramValueShort")}
                            </th>
                        </tr>
                    </thead>
                    <tbody>
                        {entries.map(([k, v]) => (
                            <tr key={k}>
                                <td
                                    style={{
                                        padding: "2px 8px",
                                        color: "var(--text-dim)",
                                        fontSize: 12,
                                        fontFamily: "var(--font-mono)",
                                        borderBottom: "1px solid var(--surface)",
                                        verticalAlign: "top",
                                    }}
                                >
                                    {k}
                                </td>
                                <td
                                    style={{
                                        padding: "2px 8px",
                                        fontSize: 12,
                                        fontFamily: "var(--font-mono)",
                                        borderBottom: "1px solid var(--surface)",
                                    }}
                                >
                                    {typeof v === "object" && v !== null && !Array.isArray(v) ? (
                                        <table
                                            style={{
                                                width: "100%",
                                                fontSize: 11,
                                                borderCollapse: "collapse",
                                            }}
                                        >
                                            <tbody>
                                                {Object.entries(v).map(([sk, sv]) => (
                                                    <tr key={sk}>
                                                        <td
                                                            style={{
                                                                padding: "1px 4px",
                                                                color: "var(--text-dim)",
                                                                fontFamily: "var(--font-mono)",
                                                                borderBottom:
                                                                    "1px solid var(--surface)",
                                                                verticalAlign: "top",
                                                            }}
                                                        >
                                                            {sk}
                                                        </td>
                                                        <td
                                                            style={{
                                                                padding: "1px 4px",
                                                                fontFamily: "var(--font-mono)",
                                                                borderBottom:
                                                                    "1px solid var(--surface)",
                                                            }}
                                                        >
                                                            {String(sv)}
                                                        </td>
                                                    </tr>
                                                ))}
                                            </tbody>
                                        </table>
                                    ) : (
                                        String(v)
                                    )}
                                </td>
                            </tr>
                        ))}
                    </tbody>
                </table>
            )}
        </div>
    );
}

export default SourceParamsTable;
