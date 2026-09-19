import React, { useState, useCallback, useEffect, useRef, useId } from "react";
import { useTranslation } from "react-i18next";
import ScrollableTable from "./ScrollableTable";
import { useMenuBlocker } from "../hooks/useMenuBlocker";
import { useDialogA11y } from "../hooks/useDialogA11y";

interface SingleCheckResult {
    sw_id: string;
    sw_name: string;
    channel_name: string;
    source_kind: string;
    version: string | null;
    error: string | null;
}

interface CheckResult {
    success: number;
    failed: number;
    results: SingleCheckResult[];
}

interface PendingItem {
    sw_name: string;
    sw_id: string;
    channel_name: string;
    source_kind: string;
}

function enumerateItems(repo: Record<string, unknown>): PendingItem[] {
    const items: PendingItem[] = [];
    const softwares = (repo as any).softwares || [];
    for (const sw of softwares) {
        const channels = sw.channels || [];
        // Skip software with no channels (same as `list` behaviour)
        if (channels.length === 0) continue;
        // Skip software where every channel has no sources
        const hasAnySource = channels.some(
            (ch: any) =>
                Object.keys(ch.sources || {}).length > 0 ||
                Object.keys(sw.sources || {}).length > 0,
        );
        if (!hasAnySource) continue;
        for (const ch of channels) {
            const chSources = ch.sources || {};
            const swSources = sw.sources || {};
            // Skip channel with no sources of its own (sw-level handled below)
            if (Object.keys(chSources).length === 0 && Object.keys(swSources).length === 0)
                continue;
            const seen = new Set<string>();
            for (const kind of Object.keys(chSources)) {
                seen.add(kind);
                items.push({
                    sw_name: sw.name,
                    sw_id: sw.id,
                    channel_name: ch.name,
                    source_kind: kind,
                });
            }
            for (const kind of Object.keys(swSources)) {
                if (!seen.has(kind)) {
                    items.push({
                        sw_name: sw.name,
                        sw_id: sw.id,
                        channel_name: ch.name,
                        source_kind: kind,
                    });
                }
            }
        }
    }
    return items;
}

function itemKey(item: PendingItem): string {
    return `${item.sw_id}\x00${item.channel_name}\x00${item.source_kind}`;
}

function SummaryCard({
    label,
    value,
    color,
    onClick,
}: {
    label: string;
    value: number;
    color: string;
    onClick?: () => void;
}) {
    return (
        <div
            onClick={onClick}
            style={{
                flex: 1,
                background: "var(--surface)",
                borderRadius: 8,
                padding: "16px 20px",
                cursor: onClick ? "pointer" : undefined,
                transition: "opacity 0.15s",
            }}
            onMouseEnter={(e) => {
                if (onClick) (e.currentTarget as HTMLElement).style.opacity = "0.8";
            }}
            onMouseLeave={(e) => {
                if (onClick) (e.currentTarget as HTMLElement).style.opacity = "1";
            }}
        >
            <p style={{ color: "var(--text-dim)", fontSize: 12, marginBottom: 4 }}>{label}</p>
            <p style={{ color, fontSize: 28, fontWeight: 700 }}>{value}</p>
        </div>
    );
}

interface Props {
    open: boolean;
    onClose: () => void;
}

export default function CheckUpdatesModal({ open, onClose }: Props) {
    const titleId = useId();
    // Dialog semantics, Escape and a focus trap for this bespoke overlay.
    const dialogRef = useDialogA11y({ onClose, active: open });
    const { t } = useTranslation();
    useMenuBlocker(open);
    const [result, setResult] = useState<CheckResult | null>(null);
    const [running, setRunning] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [noConfig, setNoConfig] = useState(false);
    const [pendingItems, setPendingItems] = useState<PendingItem[]>([]);
    const [checkedSet, setCheckedSet] = useState<Set<string>>(new Set());
    const [retry, setRetry] = useState(3);
    const [loaded, setLoaded] = useState(false);
    const [showFailedOnly, setShowFailedOnly] = useState(false);
    const [itemStatus, setItemStatus] = useState<Record<string, string>>({});
    const [progressCount, setProgressCount] = useState(0);
    const [wingetFetching, setWingetFetching] = useState(false);
    const [wasCancelled, setWasCancelled] = useState(false);
    const [showFailedModal, setShowFailedModal] = useState(false);
    const [collapsedSw, setCollapsedSw] = useState<Set<string>>(new Set());
    const cancelledRef = useRef(false);
    const checkedRef = useRef<Set<string>>(new Set());
    const unlistenRef = useRef<(() => void) | null>(null);

    useEffect(() => {
        checkedRef.current = checkedSet;
    }, [checkedSet]);

    // Listen for live progress events during check
    useEffect(() => {
        if (!running) {
            unlistenRef.current?.();
            unlistenRef.current = null;
            return;
        }

        setItemStatus({});
        setProgressCount(0);

        let cancelled = false;
        (async () => {
            const { listen } = await import("@tauri-apps/api/event");
            const unlisten = await listen<Record<string, unknown>>("check-progress", (event) => {
                if (cancelled) return;
                const payload = event.payload;
                const status = payload.status as string;
                const sw_id = payload.sw_id as string;
                const ch_name = payload.channel_name as string;
                const sk = payload.source_kind as string;

                if (status === "checking" || status === "retrying") {
                    const key = `${sw_id}\x00${ch_name}\x00${sk}`;
                    setItemStatus((prev) => ({ ...prev, [key]: "checking" }));
                    setWingetFetching(false);
                } else if (status === "success" || status === "failed") {
                    const key = `${sw_id}\x00${ch_name}\x00${sk}`;
                    setItemStatus((prev) => ({ ...prev, [key]: status }));
                    setProgressCount((c) => c + 1);
                } else if (status === "winget") {
                    setWingetFetching(true);
                } else if (status === "begin") {
                    setWingetFetching(false);
                }
            });
            unlistenRef.current = unlisten;
        })();

        return () => {
            cancelled = true;
            unlistenRef.current?.();
            unlistenRef.current = null;
        };
    }, [running]);

    const reset = useCallback(() => {
        cancelledRef.current = false;
        setResult(null);
        setRunning(false);
        setError(null);
        setNoConfig(false);
        setLoaded(false);
        setItemStatus({});
        setProgressCount(0);
        setWingetFetching(false);
        setWasCancelled(false);
        setShowFailedOnly(false);
    }, []);

    // Load repo data when modal opens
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

                const json = await invoke<string>("get_repository_json");
                const repo = JSON.parse(json);
                const items = enumerateItems(repo);
                setPendingItems(items);
                setCheckedSet(new Set(items.map(itemKey)));
            } catch {
                setNoConfig(true);
            } finally {
                setLoaded(true);
            }
        })();
    }, [open, reset]);

    const toggleAll = useCallback(() => {
        setCheckedSet((prev) =>
            prev.size === pendingItems.length ? new Set() : new Set(pendingItems.map(itemKey)),
        );
    }, [pendingItems]);

    const stopCheck = useCallback(async () => {
        cancelledRef.current = true;
        setRunning(false);
        try {
            const { invoke } = await import("@tauri-apps/api/core");
            await invoke("cancel_check");
        } catch {
            /* ignore */
        }
    }, []);

    const handleClose = useCallback(() => {
        if (running) {
            stopCheck().then(() => onClose());
        } else {
            onClose();
        }
    }, [running, stopCheck, onClose]);

    const runCheck = useCallback(async () => {
        if (pendingItems.length === 0) return;
        setRunning(true);
        setError(null);
        setResult(null);
        cancelledRef.current = false;
        setWasCancelled(false);

        try {
            const { invoke } = await import("@tauri-apps/api/core");

            const checked = checkedRef.current;
            const excluded = new Set<string>();
            for (const item of pendingItems) {
                if (!checked.has(itemKey(item))) {
                    excluded.add(
                        item.channel_name ? `${item.sw_id}:${item.channel_name}` : item.sw_id,
                    );
                }
            }
            const excludeStr = [...excluded].join(",");

            const data = await invoke<CheckResult>("run_check_filtered", {
                excludeIds: excludeStr || null,
                includeIds: null,
                retry: retry || null,
            });

            if (cancelledRef.current) setWasCancelled(true);
            setResult(data);
        } catch (err) {
            if (cancelledRef.current) return;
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
            if (!cancelledRef.current) setRunning(false);
        }
    }, [pendingItems, retry]);

    if (!open) return null;

    const checkedCount = checkedSet.size;
    const displayedResults =
        result && showFailedOnly ? result.results.filter((r) => r.error) : (result?.results ?? []);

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
                            {t("check.title")}
                        </h3>
                        <p style={{ color: "var(--text-dim)", fontSize: 14, marginTop: 4 }}>
                            {t("check.subtitle")}
                        </p>
                    </div>
                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexShrink: 0 }}>
                        {running ? (
                            <button
                                onClick={stopCheck}
                                style={{
                                    fontSize: 13,
                                    padding: "8px 16px",
                                    color: "var(--red)",
                                    border: "1px solid var(--red)",
                                }}
                            >
                                {t("check.stop")}
                            </button>
                        ) : !result ? (
                            <>
                                <label
                                    style={{
                                        fontSize: 13,
                                        display: "flex",
                                        alignItems: "center",
                                        gap: 4,
                                        color: "var(--text-dim)",
                                    }}
                                >
                                    {t("check.retry")}
                                    <input
                                        type="number"
                                        min={0}
                                        max={10}
                                        value={retry}
                                        onChange={(e) =>
                                            setRetry(
                                                Math.max(
                                                    0,
                                                    Math.min(10, Number(e.target.value) || 0),
                                                ),
                                            )
                                        }
                                        style={{ width: 48, fontSize: 13, padding: "4px 6px" }}
                                    />
                                </label>
                                <button
                                    className="primary"
                                    onClick={runCheck}
                                    disabled={checkedSet.size === 0}
                                    style={{ fontSize: 13, padding: "8px 16px" }}
                                >
                                    {t("check.runCheck")}
                                </button>
                            </>
                        ) : null}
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

                    {/* Progress bar */}
                    {running && (
                        <div style={{ marginBottom: 16 }}>
                            <div
                                style={{
                                    height: 6,
                                    background: "var(--surface)",
                                    borderRadius: 3,
                                    overflow: "hidden",
                                    marginBottom: 8,
                                }}
                            >
                                <div
                                    style={{
                                        height: "100%",
                                        width:
                                            checkedCount > 0
                                                ? `${Math.max(2, (progressCount / checkedCount) * 100)}%`
                                                : "2%",
                                        background:
                                            "linear-gradient(90deg, var(--accent), var(--green))",
                                        borderRadius: 3,
                                        transition: "width 0.3s ease",
                                    }}
                                />
                            </div>
                            <p
                                style={{
                                    color: "var(--text-dim)",
                                    fontSize: 14,
                                    textAlign: "center",
                                }}
                            >
                                {t("check.progress", {
                                    current: progressCount,
                                    total: checkedCount,
                                })}
                            </p>
                            {wingetFetching && (
                                <p
                                    style={{
                                        color: "var(--text-dim)",
                                        fontSize: 13,
                                        textAlign: "center",
                                        fontStyle: "italic",
                                        marginTop: 4,
                                    }}
                                >
                                    {t("check.fetchingWinget")}
                                </p>
                            )}
                        </div>
                    )}

                    {/* Pending items — grouped by software -> channel */}
                    {!result &&
                        loaded &&
                        !noConfig &&
                        pendingItems.length > 0 &&
                        (() => {
                            // Group by software -> channel (channel is the selection granularity)
                            type GroupChannel = { name: string; items: PendingItem[] };
                            type GroupSw = { id: string; name: string; channels: GroupChannel[] };
                            const swMap = new Map<string, GroupSw>();
                            for (const item of pendingItems) {
                                let sw = swMap.get(item.sw_id);
                                if (!sw) {
                                    sw = { id: item.sw_id, name: item.sw_name, channels: [] };
                                    swMap.set(item.sw_id, sw);
                                }
                                let ch = sw.channels.find((c) => c.name === item.channel_name);
                                if (!ch) {
                                    ch = { name: item.channel_name, items: [] };
                                    sw.channels.push(ch);
                                }
                                ch.items.push(item);
                            }
                            const swList = [...swMap.values()];

                            // Check state helpers (channel is the atomic unit)
                            const chChecked = (ch: GroupChannel) =>
                                ch.items.every((i) => checkedSet.has(itemKey(i)));
                            const swChecked = (sw: GroupSw) => sw.channels.every(chChecked);
                            const swPartial = (sw: GroupSw) =>
                                sw.channels.some((ch) =>
                                    ch.items.some((i) => checkedSet.has(itemKey(i))),
                                ) && !swChecked(sw);

                            const toggleCh = (ch: GroupChannel) => {
                                const all = chChecked(ch);
                                const next = new Set(checkedSet);
                                for (const i of ch.items) {
                                    if (all) next.delete(itemKey(i));
                                    else next.add(itemKey(i));
                                }
                                setCheckedSet(next);
                            };
                            const toggleSw = (sw: GroupSw) => {
                                const all = swChecked(sw);
                                const next = new Set(checkedSet);
                                for (const ch of sw.channels)
                                    for (const i of ch.items) {
                                        if (all) next.delete(itemKey(i));
                                        else next.add(itemKey(i));
                                    }
                                setCheckedSet(next);
                            };

                            return (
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
                                                ref={(el) => {
                                                    if (el)
                                                        el.indeterminate =
                                                            checkedSet.size > 0 &&
                                                            checkedSet.size < pendingItems.length;
                                                }}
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
                                            {checkedSet.size} / {pendingItems.length}{" "}
                                            {t("check.selected")}
                                        </span>
                                    </div>
                                    <div style={{ flex: 1, overflowY: "auto", minHeight: 0 }}>
                                        <table
                                            style={{
                                                width: "100%",
                                                borderCollapse: "separate",
                                                borderSpacing: 0,
                                            }}
                                        >
                                            <thead>
                                                <tr>
                                                    <th
                                                        style={{
                                                            position: "sticky",
                                                            top: 0,
                                                            zIndex: 1,
                                                            background: "var(--bg)",
                                                            padding: "4px 8px",
                                                            textAlign: "left",
                                                            fontSize: 13,
                                                            width: "40%",
                                                        }}
                                                    >
                                                        {t("check.software")}
                                                    </th>
                                                    <th
                                                        style={{
                                                            position: "sticky",
                                                            top: 0,
                                                            zIndex: 1,
                                                            background: "var(--bg)",
                                                            padding: "4px 8px",
                                                            textAlign: "left",
                                                            fontSize: 13,
                                                            width: "20%",
                                                        }}
                                                    >
                                                        {t("manage.softwareId")}
                                                    </th>
                                                    <th
                                                        style={{
                                                            position: "sticky",
                                                            top: 0,
                                                            zIndex: 1,
                                                            background: "var(--bg)",
                                                            padding: "4px 8px",
                                                            textAlign: "left",
                                                            fontSize: 13,
                                                            width: "25%",
                                                        }}
                                                    >
                                                        {t("dashboard.channel")}
                                                    </th>
                                                    {running && (
                                                        <th
                                                            style={{
                                                                position: "sticky",
                                                                top: 0,
                                                                zIndex: 1,
                                                                background: "var(--bg)",
                                                                padding: "4px 8px",
                                                                textAlign: "left",
                                                                fontSize: 13,
                                                                width: "15%",
                                                            }}
                                                        >
                                                            {t("check.status")}
                                                        </th>
                                                    )}
                                                </tr>
                                            </thead>
                                            <tbody>
                                                {swList.map((sw) => {
                                                    const swKey = sw.id;
                                                    const multiCh = sw.channels.length > 1;
                                                    const swCol = multiCh && collapsedSw.has(swKey);
                                                    return (
                                                        <React.Fragment key={swKey}>
                                                            {multiCh ? (
                                                                <tr
                                                                    onClick={() => {
                                                                        if (!running)
                                                                            setCollapsedSw(
                                                                                (prev) => {
                                                                                    const n =
                                                                                        new Set(
                                                                                            prev,
                                                                                        );
                                                                                    if (
                                                                                        n.has(swKey)
                                                                                    )
                                                                                        n.delete(
                                                                                            swKey,
                                                                                        );
                                                                                    else
                                                                                        n.add(
                                                                                            swKey,
                                                                                        );
                                                                                    return n;
                                                                                },
                                                                            );
                                                                    }}
                                                                    style={{
                                                                        cursor: running
                                                                            ? "default"
                                                                            : "pointer",
                                                                    }}
                                                                >
                                                                    <td
                                                                        style={{
                                                                            padding: "4px 8px",
                                                                        }}
                                                                    >
                                                                        <input
                                                                            type="checkbox"
                                                                            checked={swChecked(sw)}
                                                                            ref={(el) => {
                                                                                if (el)
                                                                                    el.indeterminate =
                                                                                        swPartial(
                                                                                            sw,
                                                                                        );
                                                                            }}
                                                                            onChange={() =>
                                                                                toggleSw(sw)
                                                                            }
                                                                            onClick={(e) =>
                                                                                e.stopPropagation()
                                                                            }
                                                                            disabled={running}
                                                                            style={{
                                                                                width: 14,
                                                                                height: 14,
                                                                                cursor: running
                                                                                    ? "default"
                                                                                    : "pointer",
                                                                                marginRight: 6,
                                                                            }}
                                                                        />
                                                                        <span
                                                                            onClick={(e) => {
                                                                                e.stopPropagation();
                                                                                setCollapsedSw(
                                                                                    (prev) => {
                                                                                        const n =
                                                                                            new Set(
                                                                                                prev,
                                                                                            );
                                                                                        if (
                                                                                            n.has(
                                                                                                swKey,
                                                                                            )
                                                                                        )
                                                                                            n.delete(
                                                                                                swKey,
                                                                                            );
                                                                                        else
                                                                                            n.add(
                                                                                                swKey,
                                                                                            );
                                                                                        return n;
                                                                                    },
                                                                                );
                                                                            }}
                                                                            style={{
                                                                                cursor: "pointer",
                                                                                marginRight: 6,
                                                                            }}
                                                                        >
                                                                            {swCol ? "▸" : "▾"}
                                                                        </span>
                                                                        <span
                                                                            style={{
                                                                                fontWeight: 600,
                                                                                fontSize: 14,
                                                                            }}
                                                                        >
                                                                            {sw.name}
                                                                        </span>
                                                                    </td>
                                                                    <td
                                                                        style={{
                                                                            padding: "4px 8px",
                                                                        }}
                                                                    >
                                                                        <span
                                                                            style={{
                                                                                color: "var(--text-dim)",
                                                                                fontSize: 12,
                                                                                fontFamily:
                                                                                    "var(--font-mono)",
                                                                            }}
                                                                        >
                                                                            {sw.id}
                                                                        </span>
                                                                    </td>
                                                                    <td
                                                                        style={{
                                                                            padding: "4px 8px",
                                                                        }}
                                                                    ></td>
                                                                    {running && (
                                                                        <td
                                                                            style={{
                                                                                padding: "4px 8px",
                                                                            }}
                                                                        ></td>
                                                                    )}
                                                                </tr>
                                                            ) : null}
                                                            {(sw.channels.length === 1 || !swCol) &&
                                                                sw.channels.map((ch) => (
                                                                    <tr
                                                                        key={`${swKey}\x00${ch.name}`}
                                                                        onClick={() => {
                                                                            if (!running)
                                                                                toggleCh(ch);
                                                                        }}
                                                                        style={{
                                                                            cursor: running
                                                                                ? "default"
                                                                                : "pointer",
                                                                            opacity: chChecked(ch)
                                                                                ? 1
                                                                                : 0.5,
                                                                        }}
                                                                    >
                                                                        {multiCh ? (
                                                                            <>
                                                                                <td
                                                                                    style={{
                                                                                        padding:
                                                                                            "4px 8px",
                                                                                        paddingLeft: 26,
                                                                                    }}
                                                                                >
                                                                                    <input
                                                                                        type="checkbox"
                                                                                        checked={chChecked(
                                                                                            ch,
                                                                                        )}
                                                                                        onChange={() =>
                                                                                            toggleCh(
                                                                                                ch,
                                                                                            )
                                                                                        }
                                                                                        onClick={(
                                                                                            e,
                                                                                        ) =>
                                                                                            e.stopPropagation()
                                                                                        }
                                                                                        disabled={
                                                                                            running
                                                                                        }
                                                                                        style={{
                                                                                            width: 14,
                                                                                            height: 14,
                                                                                            cursor: running
                                                                                                ? "default"
                                                                                                : "pointer",
                                                                                            marginRight: 6,
                                                                                        }}
                                                                                    />
                                                                                    <span
                                                                                        style={{
                                                                                            fontWeight: 500,
                                                                                            fontSize: 13,
                                                                                            color: "var(--text-dim)",
                                                                                        }}
                                                                                    >
                                                                                        {sw.name}
                                                                                    </span>
                                                                                </td>
                                                                                <td
                                                                                    style={{
                                                                                        padding:
                                                                                            "4px 8px",
                                                                                    }}
                                                                                >
                                                                                    <span
                                                                                        style={{
                                                                                            color: "var(--text-dim)",
                                                                                            fontSize: 11,
                                                                                            fontFamily:
                                                                                                "var(--font-mono)",
                                                                                        }}
                                                                                    >
                                                                                        {sw.id}
                                                                                    </span>
                                                                                </td>
                                                                                <td
                                                                                    style={{
                                                                                        padding:
                                                                                            "4px 8px",
                                                                                    }}
                                                                                >
                                                                                    <span
                                                                                        style={{
                                                                                            color: "var(--text-dim)",
                                                                                            fontSize: 13,
                                                                                        }}
                                                                                    >
                                                                                        {ch.name ||
                                                                                            "—"}
                                                                                    </span>
                                                                                </td>
                                                                            </>
                                                                        ) : (
                                                                            <>
                                                                                <td
                                                                                    style={{
                                                                                        padding:
                                                                                            "4px 8px",
                                                                                    }}
                                                                                >
                                                                                    <input
                                                                                        type="checkbox"
                                                                                        checked={chChecked(
                                                                                            ch,
                                                                                        )}
                                                                                        onChange={() =>
                                                                                            toggleCh(
                                                                                                ch,
                                                                                            )
                                                                                        }
                                                                                        onClick={(
                                                                                            e,
                                                                                        ) =>
                                                                                            e.stopPropagation()
                                                                                        }
                                                                                        disabled={
                                                                                            running
                                                                                        }
                                                                                        style={{
                                                                                            width: 14,
                                                                                            height: 14,
                                                                                            cursor: running
                                                                                                ? "default"
                                                                                                : "pointer",
                                                                                            marginRight: 6,
                                                                                        }}
                                                                                    />
                                                                                    <span
                                                                                        style={{
                                                                                            fontWeight: 600,
                                                                                            fontSize: 14,
                                                                                        }}
                                                                                    >
                                                                                        {sw.name}
                                                                                    </span>
                                                                                </td>
                                                                                <td
                                                                                    style={{
                                                                                        padding:
                                                                                            "4px 8px",
                                                                                    }}
                                                                                >
                                                                                    <span
                                                                                        style={{
                                                                                            color: "var(--text-dim)",
                                                                                            fontSize: 12,
                                                                                            fontFamily:
                                                                                                "var(--font-mono)",
                                                                                        }}
                                                                                    >
                                                                                        {sw.id}
                                                                                    </span>
                                                                                </td>
                                                                                <td
                                                                                    style={{
                                                                                        padding:
                                                                                            "4px 8px",
                                                                                    }}
                                                                                >
                                                                                    <span
                                                                                        style={{
                                                                                            color: "var(--text-dim)",
                                                                                            fontSize: 13,
                                                                                        }}
                                                                                    >
                                                                                        {ch.name ||
                                                                                            "—"}
                                                                                    </span>
                                                                                </td>
                                                                            </>
                                                                        )}
                                                                        {running && (
                                                                            <td
                                                                                style={{
                                                                                    padding:
                                                                                        "4px 8px",
                                                                                }}
                                                                            >
                                                                                {(() => {
                                                                                    const statuses =
                                                                                        ch.items.map(
                                                                                            (i) =>
                                                                                                itemStatus[
                                                                                                    itemKey(
                                                                                                        i,
                                                                                                    )
                                                                                                ],
                                                                                        );
                                                                                    if (
                                                                                        statuses.every(
                                                                                            (s) =>
                                                                                                s ===
                                                                                                "success",
                                                                                        )
                                                                                    )
                                                                                        return (
                                                                                            <span
                                                                                                style={{
                                                                                                    color: "var(--green)",
                                                                                                    fontWeight: 600,
                                                                                                }}
                                                                                            >
                                                                                                {t(
                                                                                                    "check.success",
                                                                                                )}
                                                                                            </span>
                                                                                        );
                                                                                    if (
                                                                                        statuses.some(
                                                                                            (s) =>
                                                                                                s ===
                                                                                                "checking",
                                                                                        )
                                                                                    )
                                                                                        return (
                                                                                            <span
                                                                                                style={{
                                                                                                    color: "var(--accent)",
                                                                                                }}
                                                                                            >
                                                                                                ⟳
                                                                                            </span>
                                                                                        );
                                                                                    if (
                                                                                        statuses.some(
                                                                                            (s) =>
                                                                                                s ===
                                                                                                "failed",
                                                                                        )
                                                                                    )
                                                                                        return (
                                                                                            <span
                                                                                                style={{
                                                                                                    color: "var(--red)",
                                                                                                    fontWeight: 600,
                                                                                                }}
                                                                                            >
                                                                                                {t(
                                                                                                    "common.error",
                                                                                                )}
                                                                                            </span>
                                                                                        );
                                                                                    return (
                                                                                        <span
                                                                                            style={{
                                                                                                color: "var(--text-dim)",
                                                                                            }}
                                                                                        >
                                                                                            —
                                                                                        </span>
                                                                                    );
                                                                                })()}
                                                                            </td>
                                                                        )}
                                                                    </tr>
                                                                ))}
                                                        </React.Fragment>
                                                    );
                                                })}
                                            </tbody>
                                        </table>
                                    </div>
                                </div>
                            );
                        })()}

                    {/* Empty state */}
                    {loaded &&
                        !running &&
                        !result &&
                        !error &&
                        !noConfig &&
                        pendingItems.length === 0 && (
                            <p style={{ color: "var(--text-dim)", fontSize: 14 }}>
                                {t("check.subtitle")}
                            </p>
                        )}

                    {/* Results */}
                    {result && (
                        <div
                            style={{
                                display: "flex",
                                flexDirection: "column",
                                flex: 1,
                                minHeight: 0,
                            }}
                        >
                            {wasCancelled && (
                                <div
                                    style={{
                                        background: "var(--surface)",
                                        border: "1px solid var(--yellow)",
                                        borderRadius: 8,
                                        padding: "8px 12px",
                                        marginBottom: 16,
                                        fontSize: 13,
                                        color: "var(--yellow)",
                                    }}
                                >
                                    {t("check.cancelled")}
                                </div>
                            )}

                            <div
                                style={{
                                    display: "flex",
                                    gap: 16,
                                    marginBottom: 24,
                                    flexShrink: 0,
                                }}
                            >
                                <SummaryCard
                                    label={t("check.total")}
                                    value={result.results.length}
                                    color="var(--text)"
                                />
                                <SummaryCard
                                    label={t("check.success")}
                                    value={result.success}
                                    color="var(--green)"
                                />
                                <SummaryCard
                                    label={t("check.failed")}
                                    value={result.failed}
                                    color={result.failed > 0 ? "var(--red)" : "var(--text-dim)"}
                                    onClick={
                                        result.failed > 0
                                            ? () => setShowFailedModal(true)
                                            : undefined
                                    }
                                />
                            </div>

                            {result.failed > 0 && (
                                <div style={{ marginBottom: 12, flexShrink: 0 }}>
                                    <label
                                        style={{
                                            fontSize: 13,
                                            display: "flex",
                                            alignItems: "center",
                                            gap: 4,
                                            cursor: "pointer",
                                            color: "var(--text-dim)",
                                        }}
                                    >
                                        <input
                                            type="checkbox"
                                            checked={showFailedOnly}
                                            onChange={(e) => setShowFailedOnly(e.target.checked)}
                                        />
                                        {t("check.showFailedOnly")}
                                    </label>
                                </div>
                            )}

                            <ScrollableTable<SingleCheckResult>
                                columns={[
                                    {
                                        key: "name",
                                        label: t("check.software"),
                                        width: "35%",
                                        render: (r) => (
                                            <span style={{ fontWeight: 600 }}>{r.sw_name}</span>
                                        ),
                                    },
                                    {
                                        key: "channel",
                                        label: t("dashboard.channel"),
                                        width: "20%",
                                        render: (r) => (
                                            <span
                                                style={{ color: "var(--text-dim)", fontSize: 13 }}
                                            >
                                                {r.channel_name || "—"}
                                            </span>
                                        ),
                                    },
                                    {
                                        key: "source",
                                        label: t("manage.sourceKind"),
                                        width: "20%",
                                        render: (r) => (
                                            <span style={{ color: "var(--accent)", fontSize: 13 }}>
                                                {r.source_kind}
                                            </span>
                                        ),
                                    },
                                    {
                                        key: "latest",
                                        label: t("check.latest"),
                                        width: "15%",
                                        render: (r) => <>{r.version || "—"}</>,
                                    },
                                    {
                                        key: "result",
                                        label: t("check.result"),
                                        width: "10%",
                                        render: (r) =>
                                            r.error ? (
                                                <span
                                                    style={{ color: "var(--red)", fontSize: 13 }}
                                                    title={r.error}
                                                >
                                                    {t("common.error")}
                                                </span>
                                            ) : (
                                                <span
                                                    style={{ color: "var(--green)", fontSize: 13 }}
                                                >
                                                    {t("check.success")}
                                                </span>
                                            ),
                                    },
                                ]}
                                data={displayedResults}
                                rowKey={(r) => `${r.sw_id}-${r.channel_name}-${r.source_kind}`}
                            />
                        </div>
                    )}
                </div>
            </div>

            {/* ── Failure detail sub-modal ── */}
            {showFailedModal && result && (
                <div
                    onClick={() => setShowFailedModal(false)}
                    style={{
                        position: "fixed",
                        inset: 0,
                        background: "rgba(0,0,0,0.5)",
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "center",
                        zIndex: 1100,
                    }}
                >
                    <div
                        onClick={(e) => e.stopPropagation()}
                        style={{
                            background: "var(--bg)",
                            border: "1px solid var(--surface)",
                            borderRadius: 12,
                            width: "70vw",
                            maxHeight: "75vh",
                            display: "flex",
                            flexDirection: "column",
                            overflow: "hidden",
                        }}
                    >
                        <div
                            style={{
                                display: "flex",
                                justifyContent: "space-between",
                                alignItems: "center",
                                padding: "20px 24px 0 24px",
                                flexShrink: 0,
                            }}
                        >
                            <div>
                                <h4 style={{ fontSize: 18, fontWeight: 700 }}>
                                    {t("check.failureDetail")}
                                </h4>
                                <p style={{ color: "var(--text-dim)", fontSize: 13, marginTop: 4 }}>
                                    {t("check.failureDetailDesc")}
                                </p>
                            </div>
                            <button
                                onClick={() => setShowFailedModal(false)}
                                style={{ fontSize: 13, padding: "6px 16px" }}
                            >
                                {t("common.close")}
                            </button>
                        </div>
                        <div style={{ flex: 1, overflowY: "auto", padding: "16px 24px 24px 24px" }}>
                            {result.results.filter((r) => r.error).length === 0 ? (
                                <p style={{ color: "var(--text-dim)", fontSize: 14 }}>
                                    {t("check.noFailedItems")}
                                </p>
                            ) : (
                                <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                                    {result.results
                                        .filter((r) => r.error)
                                        .map((r) => (
                                            <div
                                                key={`${r.sw_id}-${r.channel_name}-${r.source_kind}`}
                                                style={{
                                                    background: "var(--surface)",
                                                    borderRadius: 8,
                                                    padding: "14px 16px",
                                                }}
                                            >
                                                <div
                                                    style={{
                                                        display: "flex",
                                                        alignItems: "baseline",
                                                        gap: 8,
                                                        marginBottom: 8,
                                                    }}
                                                >
                                                    <span style={{ fontWeight: 600, fontSize: 14 }}>
                                                        {r.sw_name}
                                                    </span>
                                                    {r.channel_name && (
                                                        <span
                                                            style={{
                                                                color: "var(--text-dim)",
                                                                fontSize: 12,
                                                            }}
                                                        >
                                                            {r.channel_name}
                                                        </span>
                                                    )}
                                                    <span
                                                        style={{
                                                            color: "var(--accent)",
                                                            fontSize: 12,
                                                            marginLeft: "auto",
                                                        }}
                                                    >
                                                        {r.source_kind}
                                                    </span>
                                                </div>
                                                <div
                                                    style={{
                                                        display: "flex",
                                                        gap: 8,
                                                        alignItems: "flex-start",
                                                    }}
                                                >
                                                    <span
                                                        style={{
                                                            color: "var(--red)",
                                                            fontSize: 12,
                                                            whiteSpace: "nowrap",
                                                            flexShrink: 0,
                                                        }}
                                                    >
                                                        {t("check.reason")}:
                                                    </span>
                                                    <pre
                                                        style={{
                                                            margin: 0,
                                                            color: "var(--text)",
                                                            fontSize: 13,
                                                            lineHeight: 1.5,
                                                            whiteSpace: "pre-wrap",
                                                            wordBreak: "break-word",
                                                            fontFamily: "var(--font-mono)",
                                                        }}
                                                    >
                                                        {r.error}
                                                    </pre>
                                                </div>
                                            </div>
                                        ))}
                                </div>
                            )}
                        </div>
                    </div>
                </div>
            )}
        </div>
    );
}
