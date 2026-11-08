import { useEffect, useState, useCallback, useRef } from "react";
import { useTranslation } from "react-i18next";
import { errorMessage, isLocked } from "../utils/errors";
import { useMenuBlocker } from "../hooks/useMenuBlocker";
import PageHeader from "../components/PageHeader";
import EmptyState from "../components/EmptyState";
import CheckUpdatesModal from "../components/CheckUpdatesModal";
import RefreshStatusModal from "../components/RefreshStatusModal";
import SoftwareDetailsModal from "../components/dashboard/SoftwareDetailsModal";
import ScrollableTable from "../components/ScrollableTable";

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

export default function Dashboard() {
    const { t } = useTranslation();
    const [entries, setEntries] = useState<ListEntry[]>([]);
    const [loading, setLoading] = useState(true);
    const [error, setError] = useState<string | null>(null);
    const [noConfig, setNoConfig] = useState(false);
    const [currentDir, setCurrentDir] = useState("");
    const [filterOutdated, setFilterOutdated] = useState(false);
    const [showCheckTime, setShowCheckTime] = useState(
        () => localStorage.getItem("instckr_show_check_time") === "true",
    );

    useEffect(() => {
        localStorage.setItem("instckr_show_check_time", String(showCheckTime));
    }, [showCheckTime]);
    const [searchQuery, setSearchQuery] = useState("");
    const [checkModalOpen, setCheckModalOpen] = useState(false);
    const [refreshModalOpen, setRefreshModalOpen] = useState(false);
    // The row a details modal was opened from. The table has one row per
    // (channel, version type) item, so the channel is part of the row's
    // identity: without it the modal could not tell which item the user
    // clicked.
    const [detailsTarget, setDetailsTarget] = useState<{
        swId: string;
        channelName: string;
    } | null>(null);
    const [detailKey, setDetailKey] = useState(0);
    const errorShown = useRef(false);

    useMenuBlocker(!!detailsTarget);

    const load = useCallback(async () => {
        errorShown.current = false;
        setLoading(true);
        setError(null);
        setNoConfig(false);
        try {
            const { invoke } = await import("@tauri-apps/api/core");

            const dir = await invoke<string>("get_data_dir");
            if (!dir) {
                setEntries([]);
                setCurrentDir("");
                setLoading(false);
                setNoConfig(true);
                return;
            }

            setCurrentDir(dir);
            // The raw list keeps one row per checked source instance instead of
            // merging a channel's sources into one row. Sources of one channel
            // can report different versions (and version types), so the
            // dashboard shows each source's own result.
            const data = await invoke<ListEntry[]>("list_software_raw");
            setEntries(data);
        } catch (err) {
            const msg = String(err);
            setEntries([]);
            setCurrentDir("");
            setNoConfig(true);
            import("@tauri-apps/api/core").then(({ invoke }) => {
                invoke("close_repo").catch(() => {});
            });
            if (!errorShown.current) {
                errorShown.current = true;
                import("@tauri-apps/plugin-dialog").then(({ message }) => {
                    message(msg, { title: t("common.error"), kind: "error" }).catch(() => {});
                });
            }
        } finally {
            setLoading(false);
        }
    }, []);

    const selectDataDir = useCallback(async () => {
        try {
            const { open, message } = await import("@tauri-apps/plugin-dialog");
            const selected = await open({ directory: true, multiple: false });
            if (selected) {
                const path = selected as string;
                const { invoke } = await import("@tauri-apps/api/core");

                // Check repo.toml exists before creating anything
                const hasRepo = await invoke<boolean>("check_repo_exists", { path });
                if (!hasRepo) {
                    await message(t("dashboard.invalidDirMsg"), {
                        title: t("dashboard.invalidDirTitle"),
                        kind: "error",
                    });
                    return;
                }

                await invoke("set_data_dir", { path });
                invoke("set_menu_item_enabled", { id: "close_dir", enabled: true }).catch(() => {});
                load();
            }
        } catch (err) {
            // A held lock is explained in a native dialog (it names the PID and
            // the recovery step); everything else belongs inline.
            if (isLocked(err)) {
                const { message } = await import("@tauri-apps/plugin-dialog");
                await message(errorMessage(err), { title: t("common.error"), kind: "error" });
            } else {
                setError(errorMessage(err));
            }
        }
    }, [load]);

    const createRepoDir = useCallback(async () => {
        try {
            const { open } = await import("@tauri-apps/plugin-dialog");
            const selected = await open({ directory: true, multiple: false });
            if (selected) {
                const path = selected as string;
                const { invoke } = await import("@tauri-apps/api/core");
                await invoke("create_repo_dir", { path });
                await invoke("set_data_dir", { path }).catch(() => {});
                invoke("set_menu_item_enabled", { id: "close_dir", enabled: true }).catch(() => {});
                load();
            }
        } catch (err) {
            const { message } = await import("@tauri-apps/plugin-dialog");
            await message(t("dashboard.repoExists"), { title: t("common.error"), kind: "error" });
        }
    }, [load, t]);

    useEffect(() => {
        load();
    }, [load]);

    useEffect(() => {
        const handler = () => load();
        window.addEventListener("instckr-dir-changed", handler);
        return () => window.removeEventListener("instckr-dir-changed", handler);
    }, [load]);

    const displayed = entries.filter((e) => {
        if (filterOutdated && !e.update_available) return false;
        if (searchQuery) {
            const q = searchQuery.trim().toLowerCase();
            if (!e.sw_name.toLowerCase().includes(q) && !e.sw_id.toLowerCase().includes(q)) {
                return false;
            }
        }
        return true;
    });

    const statusLabel = (e: ListEntry): string => {
        if (e.update_available) return t("dashboard.updateAvailable");
        if (e.version_info) return t("dashboard.upToDate");
        return t("dashboard.unknownVersion");
    };

    const statusColor = (e: ListEntry): string => {
        if (e.update_available) return "var(--red)";
        if (e.version_info) return "var(--green)";
        return "var(--text-dim)";
    };

    return (
        <div
            style={{
                display: "flex",
                flexDirection: "column",
                flex: 1,
                minHeight: 0,
                overflow: "hidden",
            }}
        >
            <PageHeader title={t("dashboard.title")} subtitle={t("dashboard.subtitle")}>
                {!noConfig && (
                    <>
                        <button
                            className="primary"
                            onClick={() => setCheckModalOpen(true)}
                            style={{ fontSize: 13, padding: "6px 12px" }}
                        >
                            {t("dashboard.checkUpdates")}
                        </button>
                        <button
                            onClick={() => setRefreshModalOpen(true)}
                            style={{ fontSize: 13, padding: "6px 12px" }}
                        >
                            {t("dashboard.refreshVersionStatus")}
                        </button>
                        <input
                            type="search"
                            value={searchQuery}
                            onChange={(e) => setSearchQuery(e.target.value)}
                            placeholder={t("dashboard.searchPlaceholder")}
                            className="input-sans"
                            style={{ fontSize: 13, padding: "6px 10px", width: 180 }}
                        />
                        <button
                            className={!filterOutdated ? "primary" : ""}
                            onClick={() => setFilterOutdated(false)}
                            style={{ fontSize: 13, padding: "6px 12px" }}
                        >
                            {t("dashboard.showAll")}
                        </button>
                        <button
                            className={filterOutdated ? "primary" : ""}
                            onClick={() => setFilterOutdated(true)}
                            style={{ fontSize: 13, padding: "6px 12px" }}
                        >
                            {t("dashboard.showOutdated")}
                        </button>
                        <button
                            className={showCheckTime ? "primary" : ""}
                            onClick={() => setShowCheckTime((v) => !v)}
                            style={{ fontSize: 13, padding: "6px 12px" }}
                        >
                            {t("dashboard.showCheckTime")}
                        </button>
                        <button onClick={load} style={{ fontSize: 13, padding: "6px 12px" }}>
                            {t("common.refresh")}
                        </button>
                    </>
                )}
            </PageHeader>

            {!noConfig && currentDir && (
                <p style={{ fontSize: 12, color: "var(--text-dim)", marginBottom: 12 }}>
                    {t("dashboard.currentDataDir")}:{" "}
                    <span style={{ fontFamily: "var(--font-mono)" }}>{currentDir}</span>
                </p>
            )}

            {loading && <p style={{ color: "var(--text-dim)" }}>{t("common.loading")}</p>}

            {error && (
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

            {!loading && noConfig && (
                <EmptyState
                    title={t("dashboard.noConfigTitle")}
                    description={t("dashboard.noConfigDesc")}
                >
                    <button
                        className="primary"
                        onClick={selectDataDir}
                        style={{ padding: "10px 24px", fontSize: 14 }}
                    >
                        {t("dashboard.selectDataDir")}
                    </button>
                    <button onClick={createRepoDir} style={{ padding: "10px 24px", fontSize: 14 }}>
                        {t("dashboard.createRepoDir")}
                    </button>
                </EmptyState>
            )}

            {!loading && !error && !noConfig && entries.length === 0 && (
                <EmptyState
                    title={t("dashboard.noSoftware")}
                    description={t("dashboard.noSoftwareDesc")}
                />
            )}

            {!loading && !error && !noConfig && entries.length > 0 && (
                <ScrollableTable<ListEntry>
                    columns={[
                        {
                            key: "name",
                            label: t("dashboard.name"),
                            render: (e) => <span style={{ fontWeight: 600 }}>{e.sw_name}</span>,
                        },
                        {
                            key: "id",
                            label: t("manage.softwareId"),
                            render: (e) => (
                                <span
                                    style={{
                                        color: "var(--accent)",
                                        fontSize: 13,
                                        fontFamily: "var(--font-mono)",
                                    }}
                                >
                                    {e.sw_id}
                                </span>
                            ),
                        },
                        {
                            key: "channel",
                            label: `${t("dashboard.channel")} / ${t("dashboard.source")}`,
                            render: (e) => (
                                <div style={{ display: "flex", flexDirection: "column", gap: 1 }}>
                                    <span style={{ color: "var(--text-dim)", fontSize: 13 }}>
                                        {e.channel_name}
                                    </span>
                                    <span
                                        title={e.source_label}
                                        style={{
                                            color: "var(--text-dim)",
                                            fontSize: 11,
                                            fontFamily: "var(--font-mono)",
                                        }}
                                    >
                                        {e.source_label}
                                    </span>
                                </div>
                            ),
                        },
                        {
                            key: "version",
                            // Current version on top, latest below; the header
                            // names the two lines in the same order.
                            label: `${t("dashboard.currentVersion")} / ${t("dashboard.latestVersion")}`,
                            render: (e) => (
                                <div style={{ display: "flex", flexDirection: "column", gap: 1 }}>
                                    <span style={{ fontSize: 13 }}>{e.local_version || "—"}</span>
                                    <span style={{ color: "var(--text-dim)", fontSize: 12 }}>
                                        {e.version_info || "—"}
                                    </span>
                                </div>
                            ),
                        },
                        ...(showCheckTime
                            ? [
                                  {
                                      key: "checked" as const,
                                      label: t("dashboard.checked"),
                                      render: (e: ListEntry) => (
                                          <span style={{ color: "var(--text-dim)", fontSize: 13 }}>
                                              {e.last_check || "—"}
                                          </span>
                                      ),
                                  },
                              ]
                            : []),
                        {
                            key: "status",
                            label: t("dashboard.status"),
                            render: (e) => (
                                <span
                                    style={{ color: statusColor(e), fontSize: 13, fontWeight: 600 }}
                                >
                                    {statusLabel(e)}
                                </span>
                            ),
                        },
                    ]}
                    data={displayed}
                    rowKey={(e) => `${e.sw_id}-${e.channel_name}-${e.source_label}`}
                    onRowClick={(e) => {
                        setDetailsTarget({ swId: e.sw_id, channelName: e.channel_name });
                        setDetailKey((k) => k + 1);
                    }}
                />
            )}

            <CheckUpdatesModal
                open={checkModalOpen}
                onClose={() => {
                    setCheckModalOpen(false);
                    load();
                }}
            />
            <RefreshStatusModal
                open={refreshModalOpen}
                onClose={() => {
                    setRefreshModalOpen(false);
                    load();
                }}
            />
            <SoftwareDetailsModal
                key={detailKey}
                swId={detailsTarget?.swId ?? ""}
                channelName={detailsTarget?.channelName ?? ""}
                open={!!detailsTarget}
                onClose={() => setDetailsTarget(null)}
                t={t}
            />
        </div>
    );
}
