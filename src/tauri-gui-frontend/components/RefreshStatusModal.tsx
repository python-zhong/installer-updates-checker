import { useState, useCallback, useEffect, useId } from "react";
import { useTranslation } from "react-i18next";
import ScrollableTable from "./ScrollableTable";
import { useMenuBlocker } from "../hooks/useMenuBlocker";
import { useDialogA11y } from "../hooks/useDialogA11y";

interface ListEntry {
    sw_name: string;
    sw_id: string;
    channel_name: string;
    source_label: string;
    version_type: string;
    version_info: string | null;
    last_check: string | null;
    local_version: string | null;
    update_available: boolean;
}

interface PendingItem {
    sw_name: string;
    sw_id: string;
    channel_name: string;
    source_kind: string;
}

function itemKey(item: PendingItem): string {
    return `${item.sw_id}\x00${item.channel_name}\x00${item.source_kind}`;
}

interface Props {
    open: boolean;
    onClose: () => void;
}

export default function RefreshStatusModal({ open, onClose }: Props) {
    const titleId = useId();
    // Dialog semantics, Escape and a focus trap for this bespoke overlay.
    const dialogRef = useDialogA11y({ onClose, active: open });
    const { t } = useTranslation();
    useMenuBlocker(open);
    const [running, setRunning] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [noConfig, setNoConfig] = useState(false);
    const [pendingItems, setPendingItems] = useState<PendingItem[]>([]);
    const [checkedSet, setCheckedSet] = useState<Set<string>>(new Set());
    const [loaded, setLoaded] = useState(false);

    const reset = useCallback(() => {
        setRunning(false);
        setError(null);
        setNoConfig(false);
        setLoaded(false);
    }, []);

    useEffect(() => {
        if (!open) return;
        reset();
        (async () => {
            try {
                const { invoke } = await import("@tauri-apps/api/core");
                const dir = await invoke<string>("get_data_dir");
                if (dir === ".") {
                    setNoConfig(true);
                    setLoaded(true);
                    return;
                }

                const data = await invoke<ListEntry[]>("list_software");
                const updatable = data.filter((e) => e.update_available);
                const items: PendingItem[] = updatable.map((e) => ({
                    sw_name: e.sw_name,
                    sw_id: e.sw_id,
                    channel_name: e.channel_name,
                    source_kind: e.source_label,
                }));
                setPendingItems(items);
                setCheckedSet(new Set(items.map(itemKey)));
            } catch {
                setNoConfig(true);
            } finally {
                setLoaded(true);
            }
        })();
    }, [open, reset]);

    const toggleChannel = useCallback(
        (sw_id: string, channel_name: string) => {
            setCheckedSet((prev) => {
                const itemsInChannel = pendingItems.filter(
                    (i) => i.sw_id === sw_id && i.channel_name === channel_name,
                );
                const allChecked = itemsInChannel.every((i) => prev.has(itemKey(i)));
                const next = new Set(prev);
                for (const item of itemsInChannel) {
                    if (allChecked) next.delete(itemKey(item));
                    else next.add(itemKey(item));
                }
                return next;
            });
        },
        [pendingItems],
    );

    const toggleAll = useCallback(() => {
        setCheckedSet((prev) =>
            prev.size === pendingItems.length ? new Set() : new Set(pendingItems.map(itemKey)),
        );
    }, [pendingItems]);

    const handleClose = useCallback(() => {
        onClose();
    }, [onClose]);

    const runRefresh = useCallback(async () => {
        if (pendingItems.length === 0) return;
        setRunning(true);
        setError(null);

        try {
            const { invoke } = await import("@tauri-apps/api/core");

            const checked = checkedSet;
            const excluded = new Set<string>();
            for (const item of pendingItems) {
                if (!checked.has(itemKey(item))) {
                    excluded.add(
                        item.channel_name ? `${item.sw_id}:${item.channel_name}` : item.sw_id,
                    );
                }
            }
            const excludeStr = [...excluded].join(",");

            await invoke("run_refresh", {
                excludeIds: excludeStr || null,
                includeIds: null,
            });

            onClose();
        } catch (err) {
            const msg = String(err);
            if (
                msg.includes("No such file") ||
                msg.includes("os error 2") ||
                msg.includes("NotFound")
            ) {
                setNoConfig(true);
            } else {
                setError(msg);
            }
        } finally {
            setRunning(false);
        }
    }, [pendingItems, checkedSet, onClose]);

    if (!open) return null;

    return (
        <div
            style={{
                position: "fixed",
                inset: 0,
                background: "rgba(0,0,0,0.5)",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                zIndex: 1000,
            }}
        >
            <div
                ref={dialogRef}
                role="dialog"
                aria-modal="true"
                aria-labelledby={titleId}
                tabIndex={-1}
                onClick={(e) => e.stopPropagation()}
                style={{
                    background: "var(--bg)",
                    border: "1px solid var(--surface)",
                    borderRadius: 12,
                    width: "90vw",
                    height: "85vh",
                    display: "flex",
                    flexDirection: "column",
                    overflow: "hidden",
                }}
            >
                {/* ── Header bar ── */}
                <div
                    style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "flex-start",
                        padding: "24px 28px 0 28px",
                        flexShrink: 0,
                    }}
                >
                    <div>
                        <h3 id={titleId} style={{ fontSize: 22, fontWeight: 700 }}>
                            {t("dashboard.refreshVersionStatus")}
                        </h3>
                        <p style={{ color: "var(--text-dim)", fontSize: 14, marginTop: 4 }}>
                            {t("dashboard.refreshVersionStatusDesc")}
                        </p>
                    </div>
                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexShrink: 0 }}>
                        <button
                            className="primary"
                            onClick={runRefresh}
                            disabled={checkedSet.size === 0 || running}
                            style={{ fontSize: 13, padding: "8px 16px" }}
                        >
                            {running ? t("common.running") : t("dashboard.refreshVersionStatus")}
                        </button>
                        <button onClick={handleClose} style={{ fontSize: 13, padding: "6px 16px" }}>
                            {t("common.close")}
                        </button>
                    </div>
                </div>

                {/* ── Content area ── */}
                <div
                    style={{
                        flex: 1,
                        display: "flex",
                        flexDirection: "column",
                        minHeight: 0,
                        padding: "16px 28px 28px 28px",
                    }}
                >
                    {/* Loading */}
                    {!loaded && <p style={{ color: "var(--text-dim)" }}>{t("common.loading")}</p>}

                    {/* No config */}
                    {loaded && noConfig && (
                        <p style={{ color: "var(--red)", fontSize: 14 }}>
                            {t("dashboard.needsConfig")}
                        </p>
                    )}

                    {/* Error */}
                    {error && !running && (
                        <div
                            style={{
                                background: "var(--surface)",
                                border: "1px solid var(--red)",
                                borderRadius: 8,
                                padding: 12,
                                color: "var(--red)",
                                fontSize: 14,
                                marginBottom: 16,
                            }}
                        >
                            {t("common.error")}: {error}
                        </div>
                    )}

                    {/* Running */}
                    {running && (
                        <p style={{ color: "var(--text-dim)", fontSize: 14 }}>
                            {t("common.running")}
                        </p>
                    )}

                    {/* Pending items */}
                    {loaded && !noConfig && pendingItems.length > 0 && (
                        <div
                            style={{
                                display: "flex",
                                flexDirection: "column",
                                flex: 1,
                                minHeight: 0,
                            }}
                        >
                            <div
                                style={{
                                    display: "flex",
                                    alignItems: "center",
                                    gap: 8,
                                    marginBottom: 8,
                                    flexShrink: 0,
                                }}
                            >
                                <label
                                    style={{
                                        fontSize: 13,
                                        display: "flex",
                                        alignItems: "center",
                                        gap: 8,
                                        cursor: running ? "default" : "pointer",
                                        padding: "4px 0",
                                    }}
                                >
                                    <input
                                        type="checkbox"
                                        checked={
                                            checkedSet.size === pendingItems.length &&
                                            pendingItems.length > 0
                                        }
                                        onChange={toggleAll}
                                        disabled={running}
                                        style={{
                                            width: 16,
                                            height: 16,
                                            cursor: running ? "default" : "pointer",
                                        }}
                                    />
                                    {t("check.selectAll")}
                                </label>
                                <span style={{ color: "var(--text-dim)", fontSize: 12 }}>
                                    {checkedSet.size} / {pendingItems.length} {t("check.selected")}
                                </span>
                            </div>

                            <ScrollableTable<PendingItem>
                                columns={[
                                    {
                                        key: "check",
                                        label: "",
                                        width: "3%",
                                        render: (item) => (
                                            <input
                                                type="checkbox"
                                                checked={checkedSet.has(itemKey(item))}
                                                onChange={() =>
                                                    toggleChannel(item.sw_id, item.channel_name)
                                                }
                                                disabled={running}
                                            />
                                        ),
                                    },
                                    {
                                        key: "name",
                                        label: t("check.software"),
                                        width: "40%",
                                        render: (item) => (
                                            <span style={{ fontWeight: 600 }}>{item.sw_name}</span>
                                        ),
                                    },
                                    {
                                        key: "channel",
                                        label: t("dashboard.channel"),
                                        width: "30%",
                                        render: (item) => (
                                            <span
                                                style={{ color: "var(--text-dim)", fontSize: 13 }}
                                            >
                                                {item.channel_name || "—"}
                                            </span>
                                        ),
                                    },
                                    {
                                        key: "source",
                                        label: t("manage.sourceKind"),
                                        width: "27%",
                                        render: (item) => (
                                            <span style={{ color: "var(--accent)", fontSize: 13 }}>
                                                {item.source_kind}
                                            </span>
                                        ),
                                    },
                                ]}
                                data={pendingItems}
                                rowKey={itemKey}
                                rowStyle={(item) =>
                                    !checkedSet.has(itemKey(item)) ? { opacity: 0.5 } : undefined
                                }
                            />
                        </div>
                    )}

                    {/* Empty — nothing to refresh */}
                    {loaded && !running && !error && !noConfig && pendingItems.length === 0 && (
                        <p style={{ color: "var(--text-dim)", fontSize: 14 }}>
                            {t("dashboard.noOutdatedToRefresh")}
                        </p>
                    )}
                </div>
            </div>
        </div>
    );
}
