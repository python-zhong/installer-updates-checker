import SourceParamsTable, { ChannelData, SoftwareData } from "./SourceParamsTable";

// ── Channel Row ────────────────────────────────────────────────────────────

export function ChannelRow({
    ch,
    index,
    total,
    onMoveUp,
    onMoveDown,
    onEdit,
    onAddSource,
    onEditSource,
    onDeleteSource,
    t,
}: {
    ch: ChannelData;
    index: number;
    total: number;
    onMoveUp: () => void;
    onMoveDown: () => void;
    onEdit: () => void;
    onAddSource: () => void;
    onEditSource: (kind: string, params: Record<string, unknown>) => void;
    onDeleteSource: (kind: string) => void;
    t: (key: string, vars?: Record<string, string | number>) => string;
}) {
    return (
        <div style={{ padding: "4px 0" }}>
            <div style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 14 }}>
                <button
                    onClick={onMoveUp}
                    disabled={index === 0}
                    style={{
                        fontSize: 10,
                        padding: "0 4px",
                        background: "transparent",
                        color: "var(--text-dim)",
                        opacity: index === 0 ? 0.6 : 1,
                    }}
                >
                    ↑
                </button>
                <button
                    onClick={onMoveDown}
                    disabled={index === total - 1}
                    style={{
                        fontSize: 10,
                        padding: "0 4px",
                        background: "transparent",
                        color: "var(--text-dim)",
                        opacity: index === total - 1 ? 0.6 : 1,
                    }}
                >
                    ↓
                </button>
                <span style={{ fontWeight: 500 }}>{ch.name}</span>
                {ch.description && (
                    <span style={{ color: "var(--text-dim)", fontSize: 12, fontStyle: "italic" }}>
                        {ch.description}
                    </span>
                )}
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
                <button onClick={onAddSource} style={{ fontSize: 11, padding: "2px 8px" }}>
                    {t("manage.addSource")}
                </button>
            </div>
            {ch.sources && Object.keys(ch.sources).length > 0 && (
                <div style={{ marginTop: 2, paddingLeft: 52 }}>
                    {Object.entries(ch.sources).map(([kind, params]) => (
                        <SourceParamsTable
                            key={kind}
                            kind={kind}
                            params={params as Record<string, unknown>}
                            onEdit={() => onEditSource(kind, params as Record<string, unknown>)}
                            onDelete={() => onDeleteSource(kind)}
                            t={t}
                            compact
                        />
                    ))}
                </div>
            )}
        </div>
    );
}

// ── Software Card ──────────────────────────────────────────────────────────

function SoftwareCard({
    sw,
    index,
    total,
    onMoveUp,
    onMoveDown,
    onMoveChannelUp,
    onMoveChannelDown,
    onEdit,
    onDelete,
    onAddChannel,
    onAddSource,
    onEditSource,
    onDeleteSource,
    onEditChannel,
    t,
}: {
    sw: SoftwareData;
    index: number;
    total: number;
    onMoveUp: () => void;
    onMoveDown: () => void;
    onMoveChannelUp: (chName: string) => void;
    onMoveChannelDown: (chName: string) => void;
    onEdit: () => void;
    onDelete: () => void;
    onAddChannel: () => void;
    onAddSource: (channelName: string) => void;
    onEditSource: (channelName: string, kind: string, params: Record<string, unknown>) => void;
    onDeleteSource: (channelName: string, kind: string) => void;
    onEditChannel: (channelName: string) => void;
    t: (key: string, vars?: Record<string, string | number>) => string;
}) {
    return (
        <div style={{ background: "var(--surface)", borderRadius: 8, padding: 16 }}>
            <div
                style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    marginBottom: 12,
                }}
            >
                <div>
                    <span style={{ fontWeight: 600, fontSize: 15 }}>{sw.name}</span>
                    <span style={{ color: "var(--text-dim)", fontSize: 13, marginLeft: 8 }}>
                        ({t("manage.softwareId")}: {sw.id})
                    </span>
                    {sw.description && (
                        <div
                            style={{
                                fontSize: 12,
                                color: "var(--text-dim)",
                                fontStyle: "italic",
                                marginTop: 4,
                            }}
                        >
                            {sw.description}
                        </div>
                    )}
                </div>
                <div style={{ display: "flex", gap: 6 }}>
                    <button
                        onClick={onMoveUp}
                        disabled={index === 0}
                        style={{ fontSize: 12, padding: "2px 8px", opacity: index === 0 ? 0.6 : 1 }}
                        title={t("manage.moveUp")}
                    >
                        ↑
                    </button>
                    <button
                        onClick={onMoveDown}
                        disabled={index === total - 1}
                        style={{
                            fontSize: 12,
                            padding: "2px 8px",
                            opacity: index === total - 1 ? 0.6 : 1,
                        }}
                        title={t("manage.moveDown")}
                    >
                        ↓
                    </button>
                    <button onClick={onEdit} style={{ fontSize: 12, padding: "4px 10px" }}>
                        {t("common.edit")}
                    </button>
                    <button
                        onClick={onDelete}
                        style={{ fontSize: 12, padding: "4px 10px", color: "var(--red)" }}
                    >
                        {t("manage.deleteSoftware")}
                    </button>
                </div>
            </div>

            {/* ── Software-Level Config ── */}
            <div style={{ fontSize: 12, color: "var(--yellow)", fontWeight: 600, marginBottom: 6 }}>
                {t("manage.softwareLevelSources")}
            </div>
            <div style={{ paddingLeft: 36, marginBottom: 16 }}>
                {sw.sources && Object.keys(sw.sources).length > 0 ? (
                    <div style={{ marginBottom: 6 }}>
                        {Object.entries(sw.sources).map(([kind, params]) => (
                            <SourceParamsTable
                                key={kind}
                                kind={kind}
                                params={params as Record<string, unknown>}
                                onEdit={() =>
                                    onEditSource("", kind, params as Record<string, unknown>)
                                }
                                onDelete={() => onDeleteSource("", kind)}
                                t={t}
                                compact
                            />
                        ))}
                    </div>
                ) : (
                    <p style={{ fontSize: 13, color: "var(--text-dim)", marginBottom: 6 }}>
                        {t("manage.noItems")}
                    </p>
                )}
                <button
                    onClick={() => onAddSource("")}
                    style={{ fontSize: 11, padding: "2px 8px" }}
                >
                    {t("manage.addSource")}
                </button>
            </div>

            {/* ── Channels ── */}
            <div
                style={{
                    fontSize: 12,
                    color: "var(--text-dim)",
                    fontWeight: 600,
                    textTransform: "uppercase",
                    letterSpacing: "0.03em",
                    marginBottom: 8,
                }}
            >
                {t("manage.channels")}
            </div>
            {!sw.channels || sw.channels.length === 0 ? (
                <p style={{ fontSize: 13, color: "var(--text-dim)", padding: "4px 8px" }}>
                    {t("manage.noItems")}
                </p>
            ) : (
                <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                    {sw.channels.map((ch, chIdx, chArr) => (
                        <ChannelRow
                            key={ch.name}
                            ch={ch}
                            index={chIdx}
                            total={chArr.length}
                            onMoveUp={() => onMoveChannelUp(ch.name)}
                            onMoveDown={() => onMoveChannelDown(ch.name)}
                            onEdit={() => onEditChannel(ch.name)}
                            onAddSource={() => onAddSource(ch.name)}
                            onEditSource={(kind, params) => onEditSource(ch.name, kind, params)}
                            onDeleteSource={(kind) => onDeleteSource(ch.name, kind)}
                            t={t}
                        />
                    ))}
                </div>
            )}

            <button
                onClick={onAddChannel}
                style={{ fontSize: 12, padding: "4px 10px", marginTop: 8 }}
            >
                {t("manage.addChannel")}
            </button>
        </div>
    );
}

export default SoftwareCard;
