import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Modal } from "../repository/BasicDialogs";
import { SoftwareData } from "../repository/SourceParamsTable";

interface DownloadEntry {
    url: string;
    description?: string;
}

interface EntryInfo {
    sw_id: string;
    channel_name: string;
    source_label: string;
    version_type: string;
    version_info: string | null;
    last_check: string | null;
    local_version: string | null;
    download_urls: string | null;
    update_available: boolean;
}

/**
 * Open a fetched download URL in the user's browser.
 *
 * A plain `<a target="_blank">` does not reach the system browser from inside a
 * Tauri webview, so the URL is handed to the opener plugin. The capability
 * grants `opener:allow-open-url` scoped to http/https only, so a non-web scheme
 * in a scraped URL is refused by the backend rather than launched by the OS.
 */
async function openDownloadUrl(url: string) {
    // Static import, unlike the `await import(...)` used for the other Tauri
    // APIs: this one is a hard dependency of the feature (not an optional
    // path), so a missing package should fail the bundle rather than only the
    // click. Requires `npm install` after pulling a change that adds it.
    await openUrl(url);
}

export default function SoftwareDetailsModal({
    swId,
    open,
    onClose,
    t,
}: {
    swId: string;
    open: boolean;
    onClose: () => void;
    t: (key: string, vars?: Record<string, string | number>) => string;
}) {
    const [sw, setSw] = useState<SoftwareData | null>(null);
    const [entries, setEntries] = useState<EntryInfo[]>([]);
    const [loading, setLoading] = useState(false);
    const [visible, setVisible] = useState(true);

    // Notify parent when modal is actually closed (for menu unblock etc.)
    const close = () => setVisible(false);
    useEffect(() => {
        if (!visible) onClose();
    }, [visible]);

    useEffect(() => {
        if (!open || !swId || !visible) return;
        setLoading(true);
        import("@tauri-apps/api/core").then(async ({ invoke }) => {
            try {
                const [json, rawEntries] = await Promise.all([
                    invoke<string>("get_repository_json"),
                    invoke<EntryInfo[]>("list_software_raw"),
                ]);
                const repo = JSON.parse(json);
                const found = (repo.softwares || []).find((s: SoftwareData) => s.id === swId);
                setSw(found ?? null);
                setEntries(rawEntries);
            } catch {
                setSw(null);
                setEntries([]);
            } finally {
                setLoading(false);
            }
        });
    }, [open, swId]);

    if (!open || !visible) return null;

    // Group runtime entries by channel
    const channelEntries = new Map<string, EntryInfo[]>();
    for (const e of entries) {
        if (e.sw_id !== swId) continue;
        let list = channelEntries.get(e.channel_name);
        if (!list) {
            list = [];
            channelEntries.set(e.channel_name, list);
        }
        list.push(e);
    }

    return (
        <Modal title={`${t("dashboard.detailsTitle")} — ${sw?.name ?? swId}`} onClose={close}>
            {loading ? (
                <p style={{ color: "var(--text-dim)" }}>{t("common.loading")}</p>
            ) : !sw ? (
                <p style={{ color: "var(--text-dim)" }}>{t("common.error")}</p>
            ) : (
                <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                    {/* Software description */}
                    <div>
                        <span style={{ fontSize: 12, color: "var(--text-dim)", fontWeight: 600 }}>
                            {t("manage.description")}
                        </span>
                        <p
                            style={{
                                fontSize: 13,
                                color: sw.description ? "var(--text)" : "var(--text-dim)",
                                fontStyle: sw.description ? "normal" : "italic",
                                marginTop: 2,
                                lineHeight: 1.4,
                            }}
                        >
                            {sw.description || t("dashboard.noDescription")}
                        </p>
                    </div>

                    {/* Channels — iterate config sources, match runtime data */}
                    {(sw.channels ?? []).map((ch) => {
                        const chEnts = channelEntries.get(ch.name) ?? [];
                        const srcKinds = ch.sources ? Object.keys(ch.sources) : [];
                        return (
                            <div
                                key={ch.name}
                                style={{
                                    borderTop: "1px solid var(--surface)",
                                    paddingTop: 10,
                                }}
                            >
                                <div style={{ fontWeight: 600, fontSize: 14 }}>{ch.name}</div>
                                <div
                                    style={{
                                        fontSize: 12,
                                        color: "var(--text-dim)",
                                        marginTop: 2,
                                        marginLeft: 8,
                                    }}
                                >
                                    {t("manage.description")}:{" "}
                                    {ch.description ? (
                                        <span style={{ color: "var(--text)", fontStyle: "italic" }}>
                                            {ch.description}
                                        </span>
                                    ) : (
                                        <span style={{ fontStyle: "italic" }}>
                                            {t("dashboard.noDescription")}
                                        </span>
                                    )}
                                </div>

                                {/* One block per configured source kind */}
                                {srcKinds.map((kind) => {
                                    const params = (ch.sources?.[kind] ?? {}) as Record<
                                        string,
                                        unknown
                                    >;
                                    const desc =
                                        typeof params.description === "string"
                                            ? params.description
                                            : undefined;
                                    const ent = chEnts.find((e) => e.source_label === kind);
                                    return (
                                        <div
                                            key={kind}
                                            style={{
                                                marginLeft: 8,
                                                marginTop: 6,
                                                fontSize: 13,
                                            }}
                                        >
                                            <div
                                                style={{ color: "var(--accent)", fontWeight: 600 }}
                                            >
                                                {kind}
                                            </div>
                                            <div style={{ paddingLeft: 12 }}>
                                                <div
                                                    style={{
                                                        fontSize: 12,
                                                        color: "var(--text-dim)",
                                                        marginTop: 1,
                                                    }}
                                                >
                                                    {t("manage.description")}:{" "}
                                                    {desc ? (
                                                        <span
                                                            style={{
                                                                color: "var(--text)",
                                                                fontStyle: "italic",
                                                            }}
                                                        >
                                                            {desc}
                                                        </span>
                                                    ) : (
                                                        <span style={{ fontStyle: "italic" }}>
                                                            {t("dashboard.noDescription")}
                                                        </span>
                                                    )}
                                                </div>
                                                {ent ? (
                                                    <>
                                                        {ent.version_info ? (
                                                            <div
                                                                style={{
                                                                    fontSize: 12,
                                                                    color: "var(--text-dim)",
                                                                }}
                                                            >
                                                                {t("dashboard.detailsLatest")}{" "}
                                                                <span
                                                                    style={{ color: "var(--text)" }}
                                                                >
                                                                    {ent.version_info}
                                                                </span>
                                                            </div>
                                                        ) : (
                                                            <div
                                                                style={{
                                                                    color: "var(--text-dim)",
                                                                    fontStyle: "italic",
                                                                    fontSize: 12,
                                                                }}
                                                            >
                                                                —
                                                            </div>
                                                        )}
                                                        {ent.local_version && (
                                                            <div
                                                                style={{
                                                                    color: "var(--text-dim)",
                                                                    fontSize: 12,
                                                                }}
                                                            >
                                                                {t("dashboard.localVersion")}{" "}
                                                                {ent.local_version}
                                                            </div>
                                                        )}
                                                        {ent.last_check && (
                                                            <div
                                                                style={{
                                                                    color: "var(--text-dim)",
                                                                    fontSize: 12,
                                                                }}
                                                            >
                                                                {t("dashboard.checked")}{" "}
                                                                {ent.last_check}
                                                            </div>
                                                        )}
                                                        {ent.download_urls &&
                                                            (() => {
                                                                try {
                                                                    const dlEntries: DownloadEntry[] =
                                                                        JSON.parse(
                                                                            ent.download_urls,
                                                                        );
                                                                    return dlEntries.map(
                                                                        (dl, idx) => (
                                                                            <div
                                                                                key={idx}
                                                                                style={{
                                                                                    color: "var(--text-dim)",
                                                                                    fontSize: 12,
                                                                                    wordBreak:
                                                                                        "break-all",
                                                                                }}
                                                                            >
                                                                                {t(
                                                                                    "dashboard.downloadUrl",
                                                                                )}{" "}
                                                                                <a
                                                                                    href={dl.url}
                                                                                    onClick={(
                                                                                        e,
                                                                                    ) => {
                                                                                        // Let modified clicks fall through to the webview
                                                                                        // (e.g. middle-click), but send plain clicks to the
                                                                                        // system browser.
                                                                                        if (
                                                                                            e.defaultPrevented ||
                                                                                            e.button !==
                                                                                                0 ||
                                                                                            e.metaKey ||
                                                                                            e.ctrlKey ||
                                                                                            e.shiftKey ||
                                                                                            e.altKey
                                                                                        ) {
                                                                                            return;
                                                                                        }
                                                                                        e.preventDefault();
                                                                                        openDownloadUrl(
                                                                                            dl.url,
                                                                                        ).catch(
                                                                                            () => {},
                                                                                        );
                                                                                    }}
                                                                                    title={dl.url}
                                                                                    style={{
                                                                                        color: "var(--accent)",
                                                                                        cursor: "pointer",
                                                                                    }}
                                                                                >
                                                                                    {dl.url}
                                                                                </a>
                                                                                {dl.description && (
                                                                                    <span
                                                                                        style={{
                                                                                            color: "var(--text-dim)",
                                                                                        }}
                                                                                    >
                                                                                        {" "}
                                                                                        -{" "}
                                                                                        {
                                                                                            dl.description
                                                                                        }
                                                                                    </span>
                                                                                )}
                                                                            </div>
                                                                        ),
                                                                    );
                                                                } catch {
                                                                    return null;
                                                                }
                                                            })()}
                                                        {ent.update_available && (
                                                            <div
                                                                style={{
                                                                    color: "var(--red)",
                                                                    fontWeight: 600,
                                                                    fontSize: 12,
                                                                }}
                                                            >
                                                                {t("dashboard.updateAvailable")}
                                                            </div>
                                                        )}
                                                        {!ent.update_available &&
                                                            ent.version_info && (
                                                                <div
                                                                    style={{
                                                                        color: "var(--green)",
                                                                        fontSize: 12,
                                                                    }}
                                                                >
                                                                    {t("dashboard.upToDate")}
                                                                </div>
                                                            )}
                                                    </>
                                                ) : (
                                                    <div
                                                        style={{
                                                            color: "var(--text-dim)",
                                                            fontStyle: "italic",
                                                            fontSize: 12,
                                                        }}
                                                    >
                                                        —
                                                    </div>
                                                )}
                                            </div>
                                        </div>
                                    );
                                })}
                            </div>
                        );
                    })}

                    {/* Software-level sources */}
                    {sw.sources && Object.keys(sw.sources).length > 0 && (
                        <div style={{ borderTop: "1px solid var(--surface)", paddingTop: 10 }}>
                            <div
                                style={{
                                    fontSize: 12,
                                    color: "var(--text-dim)",
                                    fontWeight: 600,
                                    marginBottom: 4,
                                }}
                            >
                                {t("manage.softwareLevelSources")}
                            </div>
                            {Object.entries(sw.sources).map(([kind, params]) => {
                                const p = params as Record<string, unknown>;
                                const desc =
                                    typeof p.description === "string" ? p.description : undefined;
                                return (
                                    <div
                                        key={kind}
                                        style={{
                                            marginBottom: 4,
                                            padding: "4px 8px",
                                            background: "var(--bg)",
                                            borderRadius: 4,
                                            marginLeft: 8,
                                        }}
                                    >
                                        <span
                                            style={{
                                                fontWeight: 600,
                                                fontSize: 12,
                                                color: "var(--accent)",
                                            }}
                                        >
                                            {kind}
                                        </span>
                                        {desc && (
                                            <span
                                                style={{
                                                    fontSize: 12,
                                                    color: "var(--text)",
                                                    fontStyle: "italic",
                                                    marginLeft: 8,
                                                }}
                                            >
                                                — {desc}
                                            </span>
                                        )}
                                    </div>
                                );
                            })}
                        </div>
                    )}
                </div>
            )}
            <div style={{ display: "flex", justifyContent: "flex-end", marginTop: 16 }}>
                <button onClick={close} style={{ fontSize: 13 }}>
                    {t("common.close")}
                </button>
            </div>
        </Modal>
    );
}
