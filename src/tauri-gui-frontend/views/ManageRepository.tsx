import { useState, useCallback, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import PageHeader from "../components/PageHeader";
import EmptyState from "../components/EmptyState";
import { useMenuBlocker } from "../hooks/useMenuBlocker";
import { SoftwareData, CustomSourceData } from "../components/repository/SourceParamsTable";
import SoftwareCard from "../components/repository/SoftwareCard";
import CustomCard from "../components/repository/CustomCard";
import RawConfigDialog from "../components/repository/RawConfigDialog";
import { AddSourceDialog, EditSourceDialog } from "../components/repository/SourceDialogs";
import AddCustomDialog from "../components/repository/AddCustomDialog";
import { AddConfigDialog, EditConfigDialog } from "../components/repository/ConfigDialogs";
import {
    AddSoftwareDialog,
    AddChannelDialog,
    EditSoftwareDialog,
    EditChannelDialog,
} from "../components/repository/BasicDialogs";

interface RepoData {
    softwares?: SoftwareData[];
    custom_sources?: CustomSourceData[];
    config?: Record<string, Record<string, unknown>>;
}

export default function ManageRepository() {
    const { t } = useTranslation();
    const [repoData, setRepoData] = useState<RepoData | null>(null);
    const [loading, setLoading] = useState(true);
    const [error, setError] = useState<string | null>(null);
    const [noConfig, setNoConfig] = useState(false);
    // Dialog states
    const [showAddSw, setShowAddSw] = useState(false);
    const [showAddChan, setShowAddChan] = useState<{ swId: string } | null>(null);
    const [showAddSrc, setShowAddSrc] = useState<{ swId: string; channelName: string } | null>(
        null,
    );
    const [showAddCustom, setShowAddCustom] = useState(false);
    const [showEditCustom, setShowEditCustom] = useState<CustomSourceData | null>(null);
    const [showEditSw, setShowEditSw] = useState<{
        swId: string;
        name: string;
        description?: string;
    } | null>(null);
    const [showEditChan, setShowEditChan] = useState<{
        swId: string;
        channelName: string;
        description?: string;
    } | null>(null);
    const [showEditSrc, setShowEditSrc] = useState<{
        swId: string;
        channelName: string;
        kind: string;
        params: Record<string, unknown>;
        swSources?: Record<string, Record<string, unknown>>;
    } | null>(null);
    const [showAddConfig, setShowAddConfig] = useState(false);
    const [showEditConfig, setShowEditConfig] = useState<string | null>(null);
    const [showRawConfig, setShowRawConfig] = useState(false);
    const [searchQuery, setSearchQuery] = useState("");

    const anyDialogOpen = !!(
        showAddSw ||
        showAddChan ||
        showAddSrc ||
        showAddCustom ||
        showEditCustom ||
        showEditSw ||
        showEditChan ||
        showEditSrc ||
        showAddConfig ||
        showEditConfig ||
        showRawConfig
    );
    useMenuBlocker(anyDialogOpen);

    const errorShown = useRef(false);

    const loadRepo = useCallback(async () => {
        errorShown.current = false;
        setLoading(true);
        setError(null);
        setNoConfig(false);
        try {
            const { invoke } = await import("@tauri-apps/api/core");
            const dir = await invoke<string>("get_data_dir");
            if (!dir) {
                setNoConfig(true);
                setLoading(false);
                return;
            }
            await invoke("set_data_dir", { path: dir }).catch(() => {});
            const json = await invoke<string>("get_repository_json");
            setRepoData(JSON.parse(json));
        } catch (err) {
            const msg = String(err);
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

    useEffect(() => {
        loadRepo();
    }, [loadRepo]);

    // Reload when directory changes
    useEffect(() => {
        const handler = () => loadRepo();
        window.addEventListener("instckr-dir-changed", handler);
        return () => window.removeEventListener("instckr-dir-changed", handler);
    }, [loadRepo]);

    const callCmd = useCallback(
        async (cmd: string, args: Record<string, unknown>) => {
            const { invoke } = await import("@tauri-apps/api/core");
            await invoke(cmd, args);
            await loadRepo();
        },
        [loadRepo],
    );

    const confirmDelete = useCallback((msg: string) => window.confirm(msg), []);

    // ── No Config UI (dir selector only on Dashboard) ──
    if (noConfig) {
        return (
            <div>
                <PageHeader title={t("manage.title")} subtitle={t("manage.subtitle")} />
                <EmptyState
                    title={t("dashboard.noConfigTitle")}
                    description={t("dashboard.needsConfig")}
                />
            </div>
        );
    }

    if (loading && !repoData) {
        return <p style={{ color: "var(--text-dim)" }}>{t("common.loading")}</p>;
    }

    if (error) {
        return (
            <div
                style={{
                    background: "var(--surface)",
                    border: "1px solid var(--red)",
                    borderRadius: 8,
                    padding: 12,
                    color: "var(--red)",
                    fontSize: 14,
                }}
            >
                {t("common.error")}: {error}
            </div>
        );
    }

    return (
        <div style={{ display: "flex", flexDirection: "column", flex: 1, minHeight: 0 }}>
            <PageHeader title={t("manage.title")} subtitle={t("manage.subtitle")}>
                <input
                    type="search"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    placeholder={t("manage.searchPlaceholder")}
                    className="input-sans"
                    style={{ fontSize: 13, padding: "6px 10px", width: 180 }}
                />
                <button
                    onClick={() => setShowRawConfig(true)}
                    style={{
                        fontSize: 13,
                        padding: "8px 14px",
                        background: "var(--surface)",
                        color: "var(--accent)",
                    }}
                >
                    {t("manage.editRawConfig")}
                </button>
                <button className="primary" onClick={() => setShowAddSw(true)}>
                    {t("manage.addSoftware")}
                </button>
                <button className="primary" onClick={() => setShowAddCustom(true)}>
                    {t("manage.addCustomSource")}
                </button>
                <button className="primary" onClick={() => setShowAddConfig(true)}>
                    {t("manage.addConfig")}
                </button>
            </PageHeader>

            <div style={{ flex: 1, minHeight: 0, overflow: "auto" }}>
                {/* ── Softwares Section ── */}
                <h3
                    style={{
                        fontSize: 16,
                        fontWeight: 600,
                        marginBottom: 12,
                        color: "var(--text-dim)",
                    }}
                >
                    {t("manage.softwares")}
                </h3>
                {!repoData?.softwares || repoData.softwares.length === 0 ? (
                    <EmptyState title={t("manage.noSoftwares")} />
                ) : (
                    <div
                        style={{
                            display: "flex",
                            flexDirection: "column",
                            gap: 12,
                            marginBottom: 32,
                        }}
                    >
                        {repoData!
                            .softwares!.filter((sw) => {
                                if (!searchQuery.trim()) return true;
                                const q = searchQuery.trim().toLowerCase();
                                return (
                                    sw.name.toLowerCase().includes(q) ||
                                    sw.id.toLowerCase().includes(q)
                                );
                            })
                            .map((sw, idx, arr) => (
                                <SoftwareCard
                                    key={sw.id}
                                    sw={sw}
                                    index={idx}
                                    total={arr.length}
                                    onMoveUp={() =>
                                        callCmd("move_software", { swId: sw.id, direction: "up" })
                                    }
                                    onMoveDown={() =>
                                        callCmd("move_software", { swId: sw.id, direction: "down" })
                                    }
                                    onMoveChannelUp={(chName) =>
                                        callCmd("move_channel", {
                                            swId: sw.id,
                                            channelName: chName,
                                            direction: "up",
                                        })
                                    }
                                    onMoveChannelDown={(chName) =>
                                        callCmd("move_channel", {
                                            swId: sw.id,
                                            channelName: chName,
                                            direction: "down",
                                        })
                                    }
                                    onEdit={() =>
                                        setShowEditSw({
                                            swId: sw.id,
                                            name: sw.name,
                                            description: sw.description,
                                        })
                                    }
                                    onDelete={() => {
                                        if (
                                            confirmDelete(
                                                t("manage.confirmDeleteSoftware", { id: sw.id }),
                                            )
                                        ) {
                                            callCmd("remove_software", { swId: sw.id });
                                        }
                                    }}
                                    onAddChannel={() => setShowAddChan({ swId: sw.id })}
                                    onAddSource={(channelName) =>
                                        setShowAddSrc({ swId: sw.id, channelName })
                                    }
                                    onEditSource={(channelName, kind, params) =>
                                        setShowEditSrc({
                                            swId: sw.id,
                                            channelName,
                                            kind,
                                            params,
                                            swSources: sw.sources as
                                                Record<string, Record<string, unknown>> | undefined,
                                        })
                                    }
                                    onDeleteSource={(channelName, kind) => {
                                        if (
                                            confirmDelete(
                                                channelName
                                                    ? t("manage.confirmDeleteSourceInChannel", {
                                                          kind,
                                                          channelName,
                                                      })
                                                    : t("manage.confirmDeleteSource", { kind }),
                                            )
                                        ) {
                                            callCmd("remove_source", {
                                                swId: sw.id,
                                                channelName,
                                                kind,
                                            });
                                        }
                                    }}
                                    onEditChannel={(channelName) => {
                                        const ch = sw.channels?.find((c) => c.name === channelName);
                                        setShowEditChan({
                                            swId: sw.id,
                                            channelName,
                                            description: ch?.description,
                                        });
                                    }}
                                    t={t}
                                />
                            ))}
                    </div>
                )}

                {/* ── Custom Sources Section ── */}
                <h3
                    style={{
                        fontSize: 16,
                        fontWeight: 600,
                        marginBottom: 12,
                        color: "var(--text-dim)",
                    }}
                >
                    {t("manage.customSources")}
                </h3>
                {!repoData?.custom_sources || repoData.custom_sources.length === 0 ? (
                    <EmptyState title={t("manage.noCustomSources")} />
                ) : (
                    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                        {repoData!.custom_sources!.map((cs, idx, arr) => (
                            <CustomCard
                                key={cs.name}
                                cs={cs}
                                index={idx}
                                total={arr.length}
                                onMoveUp={() =>
                                    callCmd("move_custom_source", {
                                        name: cs.name,
                                        direction: "up",
                                    })
                                }
                                onMoveDown={() =>
                                    callCmd("move_custom_source", {
                                        name: cs.name,
                                        direction: "down",
                                    })
                                }
                                callCmd={callCmd}
                                onEdit={() => setShowEditCustom(cs)}
                                onDelete={() => {
                                    if (
                                        !window.confirm(
                                            t("manage.confirmDeleteCustomSource", {
                                                name: cs.name,
                                            }),
                                        )
                                    )
                                        return;
                                    (async () => {
                                        try {
                                            await callCmd("remove_custom_source", {
                                                name: cs.name,
                                            });
                                        } catch (err) {
                                            alert(String(err));
                                        }
                                    })();
                                }}
                                t={t}
                            />
                        ))}
                    </div>
                )}

                {/* ── Config Section ── */}
                <h3
                    style={{
                        fontSize: 16,
                        fontWeight: 600,
                        marginBottom: 12,
                        color: "var(--text-dim)",
                    }}
                >
                    {t("manage.configDefaults")}
                </h3>
                {!repoData?.config || Object.keys(repoData.config).length === 0 ? (
                    <EmptyState title={t("manage.noConfigDefaults")} />
                ) : (
                    <div
                        style={{
                            display: "flex",
                            flexDirection: "column",
                            gap: 8,
                            marginBottom: 32,
                        }}
                    >
                        {Object.entries(repoData!.config!).map(([sourceType, params]) => (
                            <div
                                key={sourceType}
                                style={{
                                    background: "var(--surface)",
                                    borderRadius: 8,
                                    padding: "10px 14px",
                                    display: "flex",
                                    justifyContent: "space-between",
                                    alignItems: "center",
                                }}
                            >
                                <div>
                                    <span
                                        style={{
                                            fontWeight: 600,
                                            fontSize: 14,
                                            color: "var(--accent)",
                                        }}
                                    >
                                        {sourceType}
                                    </span>
                                    {Object.keys(params).length > 0 && (
                                        <div
                                            style={{
                                                color: "var(--text-dim)",
                                                fontSize: 12,
                                                marginLeft: 8,
                                                display: "inline-flex",
                                                flexWrap: "wrap",
                                                gap: "2px 8px",
                                            }}
                                        >
                                            {Object.entries(params)
                                                .map(([k, v]) => {
                                                    if (
                                                        typeof v === "object" &&
                                                        v !== null &&
                                                        !Array.isArray(v)
                                                    ) {
                                                        return `${k}={${Object.entries(v)
                                                            .map(
                                                                ([sk, sv]) => `${sk}=${String(sv)}`,
                                                            )
                                                            .join(", ")}}`;
                                                    }
                                                    return `${k}=${String(v)}`;
                                                })
                                                .join("  ")}
                                        </div>
                                    )}
                                </div>
                                <div style={{ display: "flex", gap: 6 }}>
                                    <button
                                        onClick={() => setShowEditConfig(sourceType)}
                                        style={{ fontSize: 12, padding: "4px 10px" }}
                                    >
                                        {t("common.edit")}
                                    </button>
                                    <button
                                        onClick={() => {
                                            if (
                                                confirmDelete(
                                                    t("manage.confirmDeleteConfig", {
                                                        type: sourceType,
                                                    }),
                                                )
                                            ) {
                                                callCmd("remove_config", { sourceType });
                                            }
                                        }}
                                        style={{
                                            fontSize: 12,
                                            padding: "4px 10px",
                                            color: "var(--red)",
                                        }}
                                    >
                                        {t("manage.deleteConfig")}
                                    </button>
                                </div>
                            </div>
                        ))}
                    </div>
                )}
            </div>

            {/* ── Dialogs ── */}
            {showRawConfig && <RawConfigDialog onClose={() => setShowRawConfig(false)} t={t} />}
            {showAddConfig && (
                <AddConfigDialog
                    onSave={async (sourceType, params) => {
                        await callCmd("add_config", { sourceType });
                        await callCmd("set_config", {
                            sourceType,
                            paramsJson: JSON.stringify(params),
                        });
                    }}
                    onClose={() => setShowAddConfig(false)}
                    t={t}
                />
            )}
            {showEditConfig && (
                <EditConfigDialog
                    sourceType={showEditConfig}
                    initialParams={repoData?.config?.[showEditConfig] ?? {}}
                    onSave={async (params) => {
                        await callCmd("set_config", {
                            sourceType: showEditConfig,
                            paramsJson: JSON.stringify(params),
                        });
                        setShowEditConfig(null);
                    }}
                    onClose={() => setShowEditConfig(null)}
                    t={t}
                />
            )}
            {showAddSw && (
                <AddSoftwareDialog
                    onSave={(id, name, description) =>
                        callCmd("add_software", { swId: id, swName: name, description })
                    }
                    onClose={() => setShowAddSw(false)}
                    t={t}
                />
            )}
            {showAddChan && (
                <AddChannelDialog
                    swId={showAddChan.swId}
                    onSave={(name, description) =>
                        callCmd("add_channel", {
                            swId: showAddChan.swId,
                            channelName: name,
                            description,
                        })
                    }
                    onClose={() => setShowAddChan(null)}
                    t={t}
                />
            )}
            {showAddSrc && (
                <AddSourceDialog
                    swId={showAddSrc.swId}
                    channelName={showAddSrc.channelName}
                    configDefaults={repoData?.config}
                    onSave={(kind, params) =>
                        callCmd("add_source", {
                            swId: showAddSrc.swId,
                            channelName: showAddSrc.channelName,
                            kind,
                            paramsJson: JSON.stringify(params),
                        })
                    }
                    onClose={() => setShowAddSrc(null)}
                    t={t}
                />
            )}
            {showAddCustom && (
                <AddCustomDialog
                    onSave={(name, base, description, args, params) =>
                        callCmd("add_custom_source", {
                            name,
                            base,
                            description,
                            argsJson: JSON.stringify(args),
                            paramsJson: JSON.stringify(params),
                        })
                    }
                    onClose={() => setShowAddCustom(false)}
                    t={t}
                />
            )}
            {showEditCustom && (
                <AddCustomDialog
                    initial={showEditCustom}
                    onSave={(name, base, description, args, params, newName) => {
                        const cmdArgs: Record<string, unknown> = {
                            name,
                            base,
                            description,
                            argsJson: JSON.stringify(args),
                            paramsJson: JSON.stringify(params),
                        };
                        if (newName !== undefined) cmdArgs.newName = newName;
                        return callCmd("update_custom_source", cmdArgs);
                    }}
                    onClose={() => setShowEditCustom(null)}
                    t={t}
                />
            )}
            {showEditSw && (
                <EditSoftwareDialog
                    swId={showEditSw.swId}
                    initialName={showEditSw.name}
                    initialDescription={showEditSw.description}
                    onSave={(name, description) =>
                        callCmd("update_software", {
                            swId: showEditSw.swId,
                            swName: name,
                            description,
                        })
                    }
                    onClose={() => setShowEditSw(null)}
                    t={t}
                />
            )}
            {showEditChan && (
                <EditChannelDialog
                    swId={showEditChan.swId}
                    initialName={showEditChan.channelName}
                    initialDescription={showEditChan.description}
                    onSave={(newName, description) =>
                        callCmd("update_channel", {
                            swId: showEditChan.swId,
                            channelName: showEditChan.channelName,
                            newName,
                            description,
                        })
                    }
                    onClose={() => setShowEditChan(null)}
                    t={t}
                />
            )}
            {showEditSrc && (
                <EditSourceDialog
                    swId={showEditSrc.swId}
                    channelName={showEditSrc.channelName}
                    kind={showEditSrc.kind}
                    params={showEditSrc.params}
                    swSources={showEditSrc.swSources}
                    configDefaults={repoData?.config}
                    onSave={async (kind, params, downloadEntries) => {
                        const { invoke } = await import("@tauri-apps/api/core");
                        const base = {
                            swId: showEditSrc.swId,
                            channelName: showEditSrc.channelName,
                            kind,
                        };
                        // Save download entries first (channel only)
                        if (showEditSrc.channelName) {
                            await invoke("set_download_entries", {
                                ...base,
                                entriesJson: JSON.stringify(
                                    (downloadEntries || []).map((e) => ({
                                        url: e.url || null,
                                        url_raw: e.url_raw || null,
                                        glob: e.glob || null,
                                        prefix_type: e.prefix_type || null,
                                        description: e.description || null,
                                    })),
                                ),
                            });
                        }
                        // Then update regular params
                        await invoke("update_source", {
                            ...base,
                            paramsJson: JSON.stringify(params),
                        });
                        await loadRepo();
                    }}
                    onClose={() => setShowEditSrc(null)}
                    t={t}
                />
            )}
        </div>
    );
}
