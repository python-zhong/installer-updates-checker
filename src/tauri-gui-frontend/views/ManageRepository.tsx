import { useState, useCallback, useEffect } from "react";
import { useTranslation } from "react-i18next";
import Editor from "@monaco-editor/react";
import { useTheme } from "../hooks/useTheme";
import { useMonacoSetup } from "../hooks/useMonaco";
import PageHeader from "../components/PageHeader";
import EmptyState from "../components/EmptyState";
import { useSourceKinds } from "../hooks/useSourceKinds";
import { useMenuBlocker } from "../hooks/useMenuBlocker";

const CURRENT_DIR_KEY = "instckr_current_dir";

interface CostomSourceData {
  name: string;
  base: string;
  args?: { name: string; required: boolean }[];
  params?: Record<string, unknown>;
}

interface SourceMap {
  [kind: string]: Record<string, unknown>;
}

interface ChannelData {
  name: string;
  sources?: SourceMap;
}

interface SoftwareData {
  id: string;
  name: string;
  channels?: ChannelData[];
  sources?: SourceMap;
}

interface RepoData {
  softwares?: SoftwareData[];
  costom_sources?: CostomSourceData[];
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
  const [showAddSrc, setShowAddSrc] = useState<{ swId: string; channelName: string } | null>(null);
  const [showAddCostom, setShowAddCostom] = useState(false);
  const [showEditCostom, setShowEditCostom] = useState<CostomSourceData | null>(null);
  const [showEditSw, setShowEditSw] = useState<{ swId: string; name: string } | null>(null);
  const [showEditChan, setShowEditChan] = useState<{ swId: string; channelName: string } | null>(null);
  const [showEditSrc, setShowEditSrc] = useState<{ swId: string; channelName: string; kind: string; params: Record<string, unknown> } | null>(null);
  const [showAddConfig, setShowAddConfig] = useState(false);
  const [showEditConfig, setShowEditConfig] = useState<string | null>(null);
  const [showRawConfig, setShowRawConfig] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");

  const anyDialogOpen = !!(showAddSw || showAddChan || showAddSrc || showAddCostom ||
    showEditCostom || showEditSw || showEditChan || showEditSrc ||
    showAddConfig || showEditConfig || showRawConfig);
  useMenuBlocker(anyDialogOpen);

  const loadRepo = useCallback(async () => {
    setLoading(true);
    setError(null);
    setNoConfig(false);
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const dir = localStorage.getItem(CURRENT_DIR_KEY);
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
      if (
        msg.includes("No such file") ||
        msg.includes("os error 2") ||
        msg.includes("NotFound") ||
        msg.includes("repo.toml")
      ) {
        setNoConfig(true);
      } else {
        setError(msg);
      }
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { loadRepo(); }, [loadRepo]);

  const callCmd = useCallback(async (cmd: string, args: Record<string, unknown>) => {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke(cmd, args);
    await loadRepo();
  }, [loadRepo]);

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
      <div style={{ background: "var(--surface)", border: "1px solid var(--red)", borderRadius: 8, padding: 12, color: "var(--red)", fontSize: 14 }}>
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
          style={{ fontSize: 13, padding: "8px 14px", background: "var(--surface)", color: "var(--accent)" }}
        >
          {t("manage.editRawConfig")}
        </button>
        <button className="primary" onClick={() => setShowAddSw(true)}>
          {t("manage.addSoftware")}
        </button>
        <button className="primary" onClick={() => setShowAddCostom(true)}>
          {t("manage.addCostomSource")}
        </button>
      </PageHeader>

      <div style={{ flex: 1, minHeight: 0, overflow: "auto" }}>
      {/* ── Softwares Section ── */}
      <h3 style={{ fontSize: 16, fontWeight: 600, marginBottom: 12, color: "var(--text-dim)" }}>
        {t("manage.softwares")}
      </h3>
      {(!repoData?.softwares || repoData.softwares.length === 0) ? (
        <EmptyState title={t("manage.noSoftwares")} />
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 12, marginBottom: 32 }}>
          {repoData!.softwares!.filter((sw) => {
            if (!searchQuery.trim()) return true;
            const q = searchQuery.trim().toLowerCase();
            return sw.name.toLowerCase().includes(q) || sw.id.toLowerCase().includes(q);
          }).map((sw, idx, arr) => (
            <SoftwareCard
              key={sw.id}
              sw={sw}
              index={idx}
              total={arr.length}
              onMoveUp={() => callCmd("move_software", { swId: sw.id, direction: "up" })}
              onMoveDown={() => callCmd("move_software", { swId: sw.id, direction: "down" })}
              onMoveChannelUp={(chName) => callCmd("move_channel", { swId: sw.id, channelName: chName, direction: "up" })}
              onMoveChannelDown={(chName) => callCmd("move_channel", { swId: sw.id, channelName: chName, direction: "down" })}
              onEdit={() => setShowEditSw({ swId: sw.id, name: sw.name })}
              onDelete={() => {
                if (confirmDelete(t("manage.confirmDeleteSoftware", { id: sw.id }))) {
                  callCmd("remove_software", { swId: sw.id });
                }
              }}
              onAddChannel={() => setShowAddChan({ swId: sw.id })}
              onAddSource={(channelName) => setShowAddSrc({ swId: sw.id, channelName })}
              onEditSource={(channelName, kind, params) => setShowEditSrc({ swId: sw.id, channelName, kind, params })}
              onDeleteSource={(channelName, kind) => {
                if (confirmDelete(`Delete source '${kind}' ${channelName ? "in channel '" + channelName + "'" : ""}?`)) {
                  callCmd("remove_source", { swId: sw.id, channelName, kind });
                }
              }}
              onEditChannel={(channelName) => setShowEditChan({ swId: sw.id, channelName })}
              t={t}
            />
          ))}
        </div>
      )}

      {/* ── Costom Sources Section ── */}
      <h3 style={{ fontSize: 16, fontWeight: 600, marginBottom: 12, color: "var(--text-dim)" }}>
        {t("manage.costomSources")}
      </h3>
      {(!repoData?.costom_sources || repoData.costom_sources.length === 0) ? (
        <EmptyState title={t("manage.noCostomSources")} />
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {repoData!.costom_sources!.map((cs, idx, arr) => (
            <CostomCard
              key={cs.name}
              cs={cs}
              index={idx}
              total={arr.length}
              onMoveUp={() => callCmd("move_costom_source", { name: cs.name, direction: "up" })}
              onMoveDown={() => callCmd("move_costom_source", { name: cs.name, direction: "down" })}
              callCmd={callCmd}
              onEdit={() => setShowEditCostom(cs)}
              onDelete={() => {
                (async () => {
                  try {
                    await callCmd("remove_costom_source", { name: cs.name });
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
      <h3 style={{ fontSize: 16, fontWeight: 600, marginBottom: 12, color: "var(--text-dim)" }}>
        {t("manage.configDefaults")}
      </h3>
      {(!repoData?.config || Object.keys(repoData.config).length === 0) ? (
        <EmptyState title={t("manage.noConfigDefaults")} />
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 8, marginBottom: 32 }}>
          {Object.entries(repoData!.config!).map(([sourceType, params]) => (
            <div key={sourceType} style={{ background: "var(--surface)", borderRadius: 8, padding: "10px 14px", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <div>
                <span style={{ fontWeight: 600, fontSize: 14, color: "var(--accent)" }}>{sourceType}</span>
                {Object.keys(params).length > 0 && (
                  <div style={{ color: "var(--text-dim)", fontSize: 12, marginLeft: 8, display: "inline-flex", flexWrap: "wrap", gap: "2px 8px" }}>
                    {Object.entries(params).map(([k, v]) => {
                      if (typeof v === "object" && v !== null && !Array.isArray(v)) {
                        return `${k}={${Object.entries(v).map(([sk, sv]) => `${sk}=${String(sv)}`).join(", ")}}`;
                      }
                      return `${k}=${String(v)}`;
                    }).join("  ")}
                  </div>
                )}
              </div>
              <div style={{ display: "flex", gap: 6 }}>
                <button onClick={() => setShowEditConfig(sourceType)} style={{ fontSize: 12, padding: "4px 10px" }}>
                  {t("common.edit")}
                </button>
                <button onClick={() => {
                  if (confirmDelete(t("manage.confirmDeleteConfig", { type: sourceType }))) {
                    callCmd("remove_config", { sourceType });
                  }
                }} style={{ fontSize: 12, padding: "4px 10px", color: "var(--red)" }}>
                  {t("manage.deleteConfig")}
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
      <button className="primary" onClick={() => setShowAddConfig(true)} style={{ marginBottom: 32 }}>
        {t("manage.addConfig")}
      </button>
      </div>

      {/* ── Dialogs ── */}
      {showRawConfig && (
        <RawConfigDialog onClose={() => setShowRawConfig(false)} t={t} />
      )}
      {showAddConfig && (
        <AddConfigDialog
          onSave={async (sourceType, params) => {
            await callCmd("add_config", { sourceType });
            await callCmd("set_config", { sourceType, paramsJson: JSON.stringify(params) });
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
            await callCmd("set_config", { sourceType: showEditConfig, paramsJson: JSON.stringify(params) });
            setShowEditConfig(null);
          }}
          onClose={() => setShowEditConfig(null)}
          t={t}
        />
      )}
      {showAddSw && (
        <AddSoftwareDialog
          onSave={(id, name) => callCmd("add_software", { swId: id, swName: name })}
          onClose={() => setShowAddSw(false)}
          t={t}
        />
      )}
      {showAddChan && (
        <AddChannelDialog
          swId={showAddChan.swId}
          onSave={(name) => callCmd("add_channel", { swId: showAddChan.swId, channelName: name })}
          onClose={() => setShowAddChan(null)}
          t={t}
        />
      )}
      {showAddSrc && (
        <AddSourceDialog
          swId={showAddSrc.swId}
          channelName={showAddSrc.channelName}
          configDefaults={repoData?.config}
          onSave={(kind, params) => callCmd("add_source", { swId: showAddSrc.swId, channelName: showAddSrc.channelName, kind, paramsJson: JSON.stringify(params) })}
          onClose={() => setShowAddSrc(null)}
          t={t}
        />
      )}
      {showAddCostom && (
        <AddCostomDialog
          onSave={(name, base, args, params) => callCmd("add_costom_source", { name, base, argsJson: JSON.stringify(args), paramsJson: JSON.stringify(params) })}
          onClose={() => setShowAddCostom(false)}
          t={t}
        />
      )}
      {showEditCostom && (
        <AddCostomDialog
          initial={showEditCostom}
          onSave={(name, base, args, params, newName) => {
            const cmdArgs: Record<string, unknown> = { name, base, argsJson: JSON.stringify(args), paramsJson: JSON.stringify(params) };
            if (newName !== undefined) cmdArgs.newName = newName;
            return callCmd("update_costom_source", cmdArgs);
          }}
          onClose={() => setShowEditCostom(null)}
          t={t}
        />
      )}
      {showEditSw && (
        <EditSoftwareDialog
          swId={showEditSw.swId}
          initialName={showEditSw.name}
          onSave={(name) => callCmd("update_software", { swId: showEditSw.swId, swName: name })}
          onClose={() => setShowEditSw(null)}
          t={t}
        />
      )}
      {showEditChan && (
        <EditChannelDialog
          swId={showEditChan.swId}
          initialName={showEditChan.channelName}
          onSave={(newName) => callCmd("update_channel", { swId: showEditChan.swId, channelName: showEditChan.channelName, newName })}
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
          configDefaults={repoData?.config}
          onSave={(kind, params) => callCmd("update_source", { swId: showEditSrc.swId, channelName: showEditSrc.channelName, kind, paramsJson: JSON.stringify(params) })}
          onClose={() => setShowEditSrc(null)}
          t={t}
        />
      )}
    </div>
  );
}

// ── Raw Config Modal ────────────────────────────────────────────────────

function RawConfigDialog({ onClose, t }: { onClose: () => void; t: (key: string) => string }) {
  const { theme } = useTheme();
  const monacoReady = useMonacoSetup();
  const [content, setContent] = useState("");
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [validationMsg, setValidationMsg] = useState<{ ok: boolean; msg: string } | null>(null);

  useEffect(() => {
    (async () => {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        const data = await invoke<string>("read_config");
        setContent(data);
      } catch (err) {
        setContent(`# ${t("config.loadError")}: ${err}`);
      } finally {
        setLoading(false);
      }
    })();
  }, [t]);

  const handleSave = async () => {
    setSaving(true);
    setValidationMsg(null);
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("write_config", { content });
      setValidationMsg({ ok: true, msg: t("config.saved") });
    } catch (err) {
      setValidationMsg({ ok: false, msg: `${t("config.saveError")}: ${err}` });
    } finally {
      setSaving(false);
    }
  };

  const handleValidate = async () => {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("validate_config", { content });
      setValidationMsg({ ok: true, msg: t("config.validationPassed") });
    } catch (err) {
      setValidationMsg({ ok: false, msg: `${t("config.validationFailed")}: ${err}` });
    }
  };

  return (
    <div style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,0.6)", display: "flex", alignItems: "center", justifyContent: "center", zIndex: 1000 }}>
      <div style={{ background: "var(--bg)", borderRadius: 12, width: "90vw", height: "90vh", display: "flex", flexDirection: "column", overflow: "hidden" }}>
        {/* Header */}
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", padding: "12px 16px", borderBottom: "1px solid var(--surface)" }}>
          <h3 style={{ fontSize: 16, fontWeight: 700 }}>{t("manage.editRawConfig")}</h3>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <button onClick={handleValidate} disabled={loading} style={{ fontSize: 12, padding: "5px 12px" }}>
              {t("config.validate")}
            </button>
            <button className="primary" onClick={handleSave} disabled={loading || saving} style={{ fontSize: 12, padding: "5px 12px", opacity: loading || saving ? 0.6 : 1 }}>
              {saving ? t("config.saving") : t("config.save")}
            </button>
            <button onClick={onClose} style={{ fontSize: 12, padding: "5px 12px", background: "transparent", color: "var(--text-dim)" }}>
              {t("common.close")}
            </button>
          </div>
        </div>

        {/* Validation banner */}
        {validationMsg && (
          <div style={{
            padding: "8px 16px",
            fontSize: 13,
            background: "var(--surface)",
            color: validationMsg.ok ? "var(--green)" : "var(--red)",
            borderBottom: `1px solid ${validationMsg.ok ? "var(--green)" : "var(--red)"}`,
          }}>
            {validationMsg.msg}
          </div>
        )}

        {/* Editor */}
        <div style={{ flex: 1, overflow: "hidden" }}>
          {loading || !monacoReady ? (
            <div style={{ padding: 24, color: "var(--text-dim)" }}>{t("common.loading")}</div>
          ) : (
            <Editor
              height="100%"
              language="toml"
              value={content}
              theme={theme === "light" ? "vs-light" : "vs-dark"}
              onChange={(val) => {
                setContent(val ?? "");
                setValidationMsg(null);
              }}
              options={{
                minimap: { enabled: false },
                fontSize: 13,
                fontFamily: "var(--font-mono)",
                lineNumbers: "on",
                scrollBeyondLastLine: false,
                tabSize: 2,
                automaticLayout: true,
                wordWrap: "on",
              }}
            />
          )}
        </div>
      </div>
    </div>
  );
}

// ── Sub-components ──────────────────────────────────────────────────────

function SourceParamsTable({ kind, params, onEdit, onDelete, t, compact }: {
  kind: string;
  params: Record<string, unknown>;
  onEdit: () => void;
  onDelete: () => void;
  t: (key: string, vars?: Record<string, string | number>) => string;
  compact?: boolean;
}) {
  const entries = Object.entries(params);
  return (
    <div style={{ marginTop: compact ? 2 : 4 }}>
      <div style={{ display: "flex", alignItems: "center", gap: 6, marginBottom: entries.length > 0 ? 4 : 0 }}>
        <span style={{ color: "var(--accent)", fontWeight: 600, fontSize: 13 }}>{kind}</span>
        <button onClick={onEdit} style={{ fontSize: 10, padding: "1px 6px", background: "transparent", color: "var(--yellow)" }}>
          {t("common.edit")}
        </button>
        <button onClick={onDelete} style={{ fontSize: 10, padding: "1px 6px", background: "transparent", color: "var(--red)" }}>
          ×
        </button>
      </div>
      {entries.length > 0 && (
        <table style={{ width: "auto", fontSize: 12, marginLeft: compact ? 32 : 56, border: "1px solid var(--surface)", borderCollapse: "collapse" }}>
          <thead>
            <tr>
              <th style={{ padding: "2px 8px", textAlign: "left", borderBottom: "1px solid var(--surface)", color: "var(--text-dim)", fontWeight: 600, fontSize: 11, textTransform: "none", letterSpacing: 0 }}>{t("manage.paramKeyShort")}</th>
              <th style={{ padding: "2px 8px", textAlign: "left", borderBottom: "1px solid var(--surface)", color: "var(--text-dim)", fontWeight: 600, fontSize: 11, textTransform: "none", letterSpacing: 0 }}>{t("manage.paramValueShort")}</th>
            </tr>
          </thead>
          <tbody>
            {entries.map(([k, v]) => (
              <tr key={k}>
                <td style={{ padding: "2px 8px", color: "var(--text-dim)", fontSize: 12, fontFamily: "var(--font-mono)", borderBottom: "1px solid var(--surface)" }}>{k}</td>
                <td style={{ padding: "2px 8px", fontSize: 12, fontFamily: "var(--font-mono)", borderBottom: "1px solid var(--surface)" }}>
                  {typeof v === "object" && v !== null && !Array.isArray(v) ? (
                    <table style={{ width: "100%", fontSize: 11, borderCollapse: "collapse" }}>
                      <tbody>
                        {Object.entries(v).map(([sk, sv]) => (
                          <tr key={sk}>
                            <td style={{ padding: "1px 4px", color: "var(--text-dim)", fontFamily: "var(--font-mono)", borderBottom: "1px solid var(--surface)" }}>{sk}</td>
                            <td style={{ padding: "1px 4px", fontFamily: "var(--font-mono)", borderBottom: "1px solid var(--surface)" }}>{String(sv)}</td>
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

function SoftwareCard({ sw, index, total, onMoveUp, onMoveDown, onMoveChannelUp, onMoveChannelDown, onEdit, onDelete, onAddChannel, onAddSource, onEditSource, onDeleteSource, onEditChannel, t }: {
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
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
        <div>
          <span style={{ fontWeight: 600, fontSize: 15 }}>{sw.name}</span>
          <span style={{ color: "var(--text-dim)", fontSize: 13, marginLeft: 8 }}>
            ({t("manage.softwareId")}: {sw.id})
          </span>
        </div>
        <div style={{ display: "flex", gap: 6 }}>
          <button onClick={onMoveUp} disabled={index === 0} style={{ fontSize: 12, padding: "2px 8px", opacity: index === 0 ? 0.6 : 1 }} title={t("manage.moveUp")}>↑</button>
          <button onClick={onMoveDown} disabled={index === total - 1} style={{ fontSize: 12, padding: "2px 8px", opacity: index === total - 1 ? 0.6 : 1 }} title={t("manage.moveDown")}>↓</button>
          <button onClick={onEdit} style={{ fontSize: 12, padding: "4px 10px" }}>
            {t("common.edit")}
          </button>
          <button onClick={onDelete} style={{ fontSize: 12, padding: "4px 10px", color: "var(--red)" }}>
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
                onEdit={() => onEditSource("", kind, params as Record<string, unknown>)}
                onDelete={() => onDeleteSource("", kind)}
                t={t}
                compact
              />
            ))}
          </div>
        ) : (
          <p style={{ fontSize: 13, color: "var(--text-dim)", marginBottom: 6 }}>{t("manage.noItems")}</p>
        )}
        <button onClick={() => onAddSource("")} style={{ fontSize: 11, padding: "2px 8px" }}>
          {t("manage.addSource")}
        </button>
      </div>

      {/* ── Channels ── */}
      <div style={{ fontSize: 12, color: "var(--text-dim)", fontWeight: 600, textTransform: "uppercase", letterSpacing: "0.03em", marginBottom: 8 }}>
        {t("manage.channels")}
      </div>
      {(!sw.channels || sw.channels.length === 0) ? (
        <p style={{ fontSize: 13, color: "var(--text-dim)", padding: "4px 8px" }}>{t("manage.noItems")}</p>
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

      <button onClick={onAddChannel} style={{ fontSize: 12, padding: "4px 10px", marginTop: 8 }}>
        {t("manage.addChannel")}
      </button>
    </div>
  );
}

function ChannelRow({ ch, index, total, onMoveUp, onMoveDown, onEdit, onAddSource, onEditSource, onDeleteSource, t }: {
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
        <button onClick={onMoveUp} disabled={index === 0} style={{ fontSize: 10, padding: "0 4px", background: "transparent", color: "var(--text-dim)", opacity: index === 0 ? 0.6 : 1 }}>↑</button>
        <button onClick={onMoveDown} disabled={index === total - 1} style={{ fontSize: 10, padding: "0 4px", background: "transparent", color: "var(--text-dim)", opacity: index === total - 1 ? 0.6 : 1 }}>↓</button>
        <span style={{ fontWeight: 500 }}>{ch.name}</span>
        <button onClick={onEdit} style={{ fontSize: 10, padding: "1px 6px", background: "transparent", color: "var(--yellow)" }}>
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

function CostomCard({ cs, index, total, onMoveUp, onMoveDown, onEdit, onDelete, callCmd, t }: {
  cs: CostomSourceData;
  index: number;
  total: number;
  onMoveUp: () => void;
  onMoveDown: () => void;
  onEdit: () => void;
  onDelete: () => void;
  callCmd: (cmd: string, args: Record<string, unknown>) => Promise<void>;
  t: (key: string, vars?: Record<string, string | number>) => string;
}) {
  const [addingArg, setAddingArg] = useState(false);
  const [newArgName, setNewArgName] = useState("");
  const [newArgRequired, setNewArgRequired] = useState(false);
  const [showConditionDialog, setShowConditionDialog] = useState(false);
  const [editingCondition, setEditingCondition] = useState<{ arg: string; condition: string } | null>(null);

  const conditions = cs.params?.if ? (cs.params.if as { condition: string; arg: string; params?: Record<string, string> }[]) : null;

  return (
    <div style={{ background: "var(--surface)", borderRadius: 8, padding: 12 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: (cs.args && cs.args.length > 0) || (conditions && conditions.length > 0) ? 8 : 0 }}>
        <div>
          <span style={{ fontWeight: 600, fontSize: 14 }}>{cs.name}</span>
          <span style={{ color: "var(--text-dim)", fontSize: 13, marginLeft: 8 }}>
            ({t("manage.costomBase")}: {cs.base})
          </span>
        </div>
        <div style={{ display: "flex", gap: 6 }}>
          <button onClick={onMoveUp} disabled={index === 0} style={{ fontSize: 12, padding: "2px 8px", opacity: index === 0 ? 0.6 : 1 }}>↑</button>
          <button onClick={onMoveDown} disabled={index === total - 1} style={{ fontSize: 12, padding: "2px 8px", opacity: index === total - 1 ? 0.6 : 1 }}>↓</button>
          <button onClick={onEdit} style={{ fontSize: 12, padding: "4px 10px" }}>
            {t("common.edit")}
          </button>
          <button onClick={onDelete} style={{ fontSize: 12, padding: "4px 10px", color: "var(--red)" }}>
            {t("manage.deleteCostomSource")}
          </button>
        </div>
      </div>
      {cs.args && cs.args.length > 0 && (
        <div style={{ paddingLeft: 8, marginBottom: 6 }}>
          <span style={{ fontSize: 12, color: "var(--text-dim)", fontWeight: 600, textTransform: "uppercase", letterSpacing: "0.03em" }}>{t("manage.args")}:</span>
          <div style={{ marginTop: 4, display: "flex", flexDirection: "column", gap: 2 }}>
            {cs.args.map((a) => (
              <div key={a.name} style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 13 }}>
                <span style={{ fontFamily: "var(--font-mono)" }}>{a.name}</span>
                {a.required && <span style={{ color: "var(--text-dim)", fontSize: 11 }}>({t("manage.argRequired")})</span>}
                <button
                  onClick={async () => {
                    await callCmd("remove_costom_arg", { name: cs.name, argName: a.name });
                  }}
                  style={{ fontSize: 10, padding: "0 4px", color: "var(--red)", background: "transparent" }}
                >×</button>
              </div>
            ))}
          </div>
        </div>
      )}
      {addingArg ? (
        <div style={{ display: "flex", gap: 6, alignItems: "center", paddingLeft: 8, marginTop: 4 }}>
          <input value={newArgName} onChange={(e) => setNewArgName(e.target.value)} placeholder={t("manage.argName")} style={{ fontSize: 12, padding: "3px 6px", width: 150 }} />
          <label style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 4 }}>
            <input type="checkbox" checked={newArgRequired} onChange={(e) => setNewArgRequired(e.target.checked)} />
            {t("manage.argRequired")}
          </label>
          <button
            style={{ fontSize: 11, padding: "2px 8px" }}
            disabled={!newArgName.trim()}
            onClick={async () => {
              await callCmd("add_costom_arg", { name: cs.name, argName: newArgName.trim(), required: newArgRequired });
              setNewArgName("");
              setNewArgRequired(false);
              setAddingArg(false);
            }}
          >+</button>
          <button onClick={() => { setAddingArg(false); setNewArgName(""); }} style={{ fontSize: 11, padding: "2px 8px", background: "transparent", color: "var(--text-dim)" }}>{t("common.cancel")}</button>
        </div>
      ) : (
        <button onClick={() => setAddingArg(true)} style={{ fontSize: 11, padding: "2px 8px", marginLeft: 8 }}>
          + {t("manage.addArg")}
        </button>
      )}

      {/* ── Conditional params section ── */}
      <div style={{ marginTop: 8, paddingLeft: 8 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
          <span style={{ fontSize: 12, color: "var(--text-dim)", fontWeight: 600, textTransform: "uppercase", letterSpacing: "0.03em" }}>{t("manage.conditions")}:</span>
          <button onClick={() => { setEditingCondition(null); setShowConditionDialog(true); }} style={{ fontSize: 11, padding: "2px 8px" }}>
            + {t("manage.addCondition")}
          </button>
        </div>
        {conditions && conditions.length > 0 ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            {conditions.map((c, i) => (
              <div key={i} style={{ display: "flex", alignItems: "flex-start", gap: 6, fontSize: 13, padding: "4px 8px", background: "var(--bg)", borderRadius: 4 }}>
                <div style={{ flex: 1 }}>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}>{c.arg}</span>
                  <span style={{ color: "var(--text-dim)", margin: "0 4px" }}>→</span>
                  <span style={{ color: "var(--accent)", fontSize: 12 }}>{c.condition}</span>
                  {c.params && Object.keys(c.params).length > 0 && (
                    <span style={{ marginLeft: 8, fontSize: 12, color: "var(--text-dim)" }}>
                      ({Object.entries(c.params).map(([k, v]) => `${k}=${v}`).join(", ")})
                    </span>
                  )}
                </div>
                <div style={{ display: "flex", gap: 4 }}>
                  <button
                    onClick={() => { setEditingCondition({ arg: c.arg, condition: c.condition }); setShowConditionDialog(true); }}
                    style={{ fontSize: 10, padding: "0 6px", background: "transparent" }}
                  >{t("common.edit")}</button>
                  <button
                    onClick={async () => {
                      if (confirm(t("manage.confirmRemoveCondition", { arg: c.arg, cond: c.condition }))) {
                        await callCmd("remove_costom_condition", { name: cs.name, arg: c.arg, condition: c.condition });
                      }
                    }}
                    style={{ fontSize: 10, padding: "0 6px", color: "var(--red)", background: "transparent" }}
                  >×</button>
                </div>
              </div>
            ))}
          </div>
        ) : (
          <div style={{ fontSize: 12, color: "var(--text-dim)", fontStyle: "italic" }}>{t("manage.noConditions")}</div>
        )}
      </div>

      {showConditionDialog && (
        <ConditionDialog
          customSourceName={cs.name}
          initial={editingCondition ? conditions?.find(c => c.arg === editingCondition.arg && c.condition === editingCondition.condition) ?? undefined : undefined}
          onSave={async (arg, condition, params) => {
            await callCmd("add_costom_condition", {
              name: cs.name,
              arg,
              condition,
              paramsJson: JSON.stringify(params),
            });
            setShowConditionDialog(false);
            setEditingCondition(null);
          }}
          onClose={() => { setShowConditionDialog(false); setEditingCondition(null); }}
          t={t}
        />
      )}
    </div>
  );
}

// ── Dialogs ────────────────────────────────────────────────────────────

function Modal({ title, children }: {
  title: string; children: React.ReactNode;
}) {
  return (
    <div style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,0.6)", display: "flex", alignItems: "center", justifyContent: "center", zIndex: 999 }}>
      <div style={{ background: "var(--surface)", borderRadius: 12, padding: 24, minWidth: 400, maxWidth: 500, maxHeight: "80vh", overflow: "auto" }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
          <h3 style={{ fontSize: 16, fontWeight: 700 }}>{title}</h3>
        </div>
        {children}
      </div>
    </div>
  );
}

function AddSoftwareDialog({ onSave, onClose, t }: {
  onSave: (id: string, name: string) => void;
  onClose: () => void;
  t: (key: string) => string;
}) {
  const [id, setId] = useState("");
  const [name, setName] = useState("");
  const [saving, setSaving] = useState(false);

  return (
    <Modal title={t("manage.addSoftware")}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.softwareId")}</label>
          <input value={id} onChange={(e) => setId(e.target.value)} placeholder="e.g. my.app" />
        </div>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.softwareName")}</label>
          <input value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. My App" className="input-sans" />
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={!id.trim() || !name.trim() || saving}
            onClick={async () => {
              setSaving(true);
              await onSave(id.trim(), name.trim());
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function AddChannelDialog({ swId, onSave, onClose, t }: {
  swId: string;
  onSave: (name: string) => void;
  onClose: () => void;
  t: (key: string) => string;
}) {
  const [name, setName] = useState("");
  const [saving, setSaving] = useState(false);

  return (
    <Modal title={`${t("manage.addChannel")} — ${swId}`}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.channelName")}</label>
          <input value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. stable" />
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={!name.trim() || saving}
            onClick={async () => {
              setSaving(true);
              await onSave(name.trim());
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function AddSourceDialog({ swId, channelName, onSave, onClose, t, configDefaults }: {
  swId: string;
  channelName: string;
  onSave: (kind: string, params: Record<string, string>) => void;
  onClose: () => void;
  t: (key: string, vars?: Record<string, string>) => string;
  configDefaults?: Record<string, Record<string, unknown>>;
}) {
  const { kinds, sourceParams, requiredParams, booleanParams, objectParams, numberParams } = useSourceKinds();
  const [kind, setKind] = useState(kinds[0]);
  const [params, setParams] = useState<{ key: string; value: string; subEntries?: { key: string; value: string }[] }[]>(
    (sourceParams[kinds[0]] ?? []).map((k) =>
      objectParams.has(k) ? { key: k, value: "", subEntries: [] } : { key: k, value: "" }
    )
  );
  const [extraParams, setExtraParams] = useState<{ key: string; value: string; subEntries?: { key: string; value: string }[] }[]>([]);
  const [saving, setSaving] = useState(false);

  const kindDefaults = configDefaults?.[kind] ?? {};

  useEffect(() => {
    const known = sourceParams[kind] ?? [];
    setParams(known.map((k) =>
      objectParams.has(k) ? { key: k, value: "", subEntries: [] } : { key: k, value: "" }
    ));
    setExtraParams([]);
  }, [kind, sourceParams, objectParams]);

  const addExtra = () => setExtraParams([...extraParams, { key: "", value: "" }]);
  const updateExtra = (i: number, field: "key" | "value", val: string) => {
    const next = [...extraParams];
    next[i] = { ...next[i], [field]: val };
    setExtraParams(next);
  };
  const removeExtra = (i: number) => setExtraParams(extraParams.filter((_, idx) => idx !== i));

  const unfilled = params.filter((p) => requiredParams[kind]?.includes(p.key) && !p.value.trim()).map((p) => p.key);

  return (
    <Modal title={`${t("manage.addSource")} — ${channelName || swId}`}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.sourceKind")}</label>
          <select value={kind} onChange={(e) => setKind(e.target.value)}>
            {kinds.map((k) => <option key={k} value={k}>{k}</option>)}
          </select>
          {sourceParams[kind] && (
            <div style={{ fontSize: 11, color: "var(--text-dim)", marginTop: 2 }}>
              {t("manage.validParams")}: {sourceParams[kind].join(", ")}
            </div>
          )}
        </div>
        <div>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
            <span style={{ fontSize: 13, color: "var(--text-dim)" }}>{t("manage.sourceParams")}</span>
          </div>
          {params.length > 0 && (
            <div style={{ marginBottom: 8 }}>
              {params.map((p, i) => (
                <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
                  <span style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px", fontFamily: "var(--font-mono)", color: "var(--accent)", background: "var(--bg)", borderRadius: 4 }}>{p.key}</span>
                  {booleanParams.has(p.key) ? (
                    <label style={{ flex: 1, display: "flex", alignItems: "center", gap: 6, fontSize: 13, cursor: "pointer" }}>
                      <input type="checkbox" checked={p.value === "true"} onChange={(e) => {
                        const next = [...params];
                        next[i] = { ...next[i], value: e.target.checked ? "true" : "false" };
                        setParams(next);
                      }} />
                      {p.value === "true" ? "true" : "false"}
                      {kindDefaults[p.key] !== undefined && !p.value.trim() && (
                        <span style={{ fontSize: 10, color: "var(--text-dim)" }}>({t("manage.default")}: {String(kindDefaults[p.key])})</span>
                      )}
                    </label>
                  ) : numberParams.has(p.key) ? (
                    <input type="number" value={p.value} onChange={(e) => {
                      const next = [...params];
                      next[i] = { ...next[i], value: e.target.value };
                      setParams(next);
                    }} placeholder={kindDefaults[p.key] !== undefined ? `${t("manage.default")}: ${String(kindDefaults[p.key])}` : t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  ) : p.subEntries ? (
                    <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 3 }}>
                      {p.subEntries.map((se, si) => (
                        <div key={si} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                          <input value={se.key} onChange={(e) => {
                            const next = [...params];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub[si] = { ...sub[si], key: e.target.value };
                            next[i] = { ...next[i], subEntries: sub };
                            setParams(next);
                          }} placeholder={t("manage.paramKeyShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px", fontFamily: "var(--font-mono)" }} />
                          <input value={se.value} onChange={(e) => {
                            const next = [...params];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub[si] = { ...sub[si], value: e.target.value };
                            next[i] = { ...next[i], subEntries: sub };
                            setParams(next);
                          }} placeholder={t("manage.paramValueShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px" }} />
                          <button onClick={() => {
                            const next = [...params];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub.splice(si, 1);
                            next[i] = { ...next[i], subEntries: sub };
                            setParams(next);
                          }} style={{ fontSize: 11, padding: "0 6px", color: "var(--red)", background: "transparent", lineHeight: "18px" }}>×</button>
                        </div>
                      ))}
                      <button onClick={() => {
                        const next = [...params];
                        next[i] = { ...next[i], subEntries: [...(next[i].subEntries ?? []), { key: "", value: "" }] };
                        setParams(next);
                      }} style={{ fontSize: 10, padding: "1px 6px", alignSelf: "flex-start" }}>+</button>
                    </div>
                  ) : (
                    <input value={p.value} onChange={(e) => {
                      const next = [...params];
                      next[i] = { ...next[i], value: e.target.value };
                      setParams(next);
                    }} placeholder={kindDefaults[p.key] !== undefined ? `${t("manage.default")}: ${String(kindDefaults[p.key])}` : t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  )}
                </div>
              ))}
            </div>
          )}
          {channelName && unfilled.length > 0 && (
            <div style={{ fontSize: 11, color: "var(--red)", marginBottom: 6, paddingLeft: 2 }}>
              {t("manage.unfilledParams", { params: unfilled.join(", ") })}
            </div>
          )}
          {extraParams.length > 0 && (
            <div style={{ marginBottom: 4 }}>
              <span style={{ fontSize: 11, color: "var(--text-dim)", fontWeight: 600 }}>{t("manage.extraParams")}:</span>
              {extraParams.map((p, i) => (
                <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
                  <input value={p.key} onChange={(e) => updateExtra(i, "key", e.target.value)} placeholder={t("manage.paramKey")} style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px" }} />
                  {p.subEntries ? (
                    <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 3 }}>
                      {p.subEntries.map((se, si) => (
                        <div key={si} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                          <input value={se.key} onChange={(e) => {
                            const next = [...extraParams];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub[si] = { ...sub[si], key: e.target.value };
                            next[i] = { ...next[i], subEntries: sub };
                            setExtraParams(next);
                          }} placeholder={t("manage.paramKeyShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px", fontFamily: "var(--font-mono)" }} />
                          <input value={se.value} onChange={(e) => {
                            const next = [...extraParams];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub[si] = { ...sub[si], value: e.target.value };
                            next[i] = { ...next[i], subEntries: sub };
                            setExtraParams(next);
                          }} placeholder={t("manage.paramValueShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px" }} />
                          <button onClick={() => {
                            const next = [...extraParams];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub.splice(si, 1);
                            next[i] = { ...next[i], subEntries: sub };
                            setExtraParams(next);
                          }} style={{ fontSize: 11, padding: "0 6px", color: "var(--red)", background: "transparent", lineHeight: "18px" }}>×</button>
                        </div>
                      ))}
                      <button onClick={() => {
                        const next = [...extraParams];
                        next[i] = { ...next[i], subEntries: [...(next[i].subEntries ?? []), { key: "", value: "" }] };
                        setExtraParams(next);
                      }} style={{ fontSize: 10, padding: "1px 6px", alignSelf: "flex-start" }}>+</button>
                    </div>
                  ) : (
                    <input value={p.value} onChange={(e) => updateExtra(i, "value", e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  )}
                  <button onClick={() => removeExtra(i)} style={{ fontSize: 11, padding: "2px 8px", color: "var(--red)", background: "transparent" }}>×</button>
                </div>
              ))}
            </div>
          )}
          <button onClick={addExtra} style={{ fontSize: 11, padding: "2px 8px" }}>{t("manage.addParam")}</button>
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={saving}
            onClick={async () => {
              setSaving(true);
              const paramObj: Record<string, string | Record<string, string>> = {};
              params.forEach((p) => {
                if (p.key.trim()) {
                  if (p.subEntries) {
                    const obj: Record<string, string> = {};
                    p.subEntries.forEach((se) => { if (se.key.trim()) obj[se.key.trim()] = se.value.trim(); });
                    paramObj[p.key.trim()] = obj;
                  } else {
                    paramObj[p.key.trim()] = p.value.trim();
                  }
                }
              });
              extraParams.forEach((p) => {
                if (p.key.trim()) {
                  if (p.subEntries) {
                    const obj: Record<string, string> = {};
                    p.subEntries.forEach((se) => { if (se.key.trim()) obj[se.key.trim()] = se.value.trim(); });
                    paramObj[p.key.trim()] = obj;
                  } else {
                    paramObj[p.key.trim()] = p.value.trim();
                  }
                }
              });
              await onSave(kind, paramObj as any);
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function AddCostomDialog({ initial, onSave, onClose, t }: {
  initial?: CostomSourceData;
  onSave: (name: string, base: string, args: { name: string; required: boolean }[], params: Record<string, unknown>, newName?: string) => void;
  onClose: () => void;
  t: (key: string) => string;
}) {
  const { kinds, sourceParams, booleanParams, numberParams, objectParams } = useSourceKinds();
  const originalName = initial?.name ?? "";
  const [name, setName] = useState(originalName);
  const [base, setBase] = useState(initial?.base ?? kinds[0]);
  const [args, setArgs] = useState<{ name: string; required: boolean }[]>(initial?.args ?? []);
  const hasConditionalParams = initial?.params ? Array.isArray(initial.params.if) : false;

  const initKnown = (sourceParams[initial?.base ?? kinds[0]] ?? []).filter((k) => k !== "if");
  const initExtra = Object.entries(initial?.params ?? {}).filter(([k]) => k !== "if" && !initKnown.includes(k));
  const [params, setParams] = useState<{ key: string; value: string; subEntries?: { key: string; value: string }[] }[]>(
    initKnown.map((k) => {
      const v = initial?.params?.[k];
      if (typeof v === "object" && v !== null && !Array.isArray(v)) {
        return { key: k, value: "", subEntries: Object.entries(v).map(([sk, sv]) => ({ key: sk, value: String(sv) })) };
      }
      if (objectParams.has(k)) {
        return { key: k, value: "", subEntries: [] };
      }
      return { key: k, value: v !== undefined ? String(v) : "" };
    })
  );
  const [extraParams, setExtraParams] = useState<{ key: string; value: string; subEntries?: { key: string; value: string }[] }[]>(
    initExtra.map(([k, v]) => {
      if (typeof v === "object" && v !== null && !Array.isArray(v)) {
        return { key: k, value: "", subEntries: Object.entries(v).map(([sk, sv]) => ({ key: sk, value: String(sv) })) };
      }
      return { key: k, value: String(v) };
    })
  );
  const [saving, setSaving] = useState(false);

  const changeBase = (newBase: string) => {
    setBase(newBase);
    const known = sourceParams[newBase] ?? [];
    setParams(known.filter((k) => k !== "if").map((k) =>
      objectParams.has(k) ? { key: k, value: "", subEntries: [] } : { key: k, value: "" }
    ));
    setExtraParams([]);
  };

  const addArg = () => setArgs([...args, { name: "", required: false }]);
  const updateArg = (i: number, field: "name" | "required", val: string | boolean) => {
    const next = [...args];
    next[i] = { ...next[i], [field]: val as never };
    setArgs(next);
  };
  const removeArg = (i: number) => setArgs(args.filter((_, idx) => idx !== i));
  const updateParam = (i: number, field: "key" | "value", val: string) => {
    const next = [...params];
    next[i] = { ...next[i], [field]: val };
    setParams(next);
  };
  const addExtra = () => setExtraParams([...extraParams, { key: "", value: "" }]);
  const updateExtra = (i: number, field: "key" | "value", val: string) => {
    const next = [...extraParams];
    next[i] = { ...next[i], [field]: val };
    setExtraParams(next);
  };
  const removeExtra = (i: number) => setExtraParams(extraParams.filter((_, idx) => idx !== i));

  return (
    <Modal title={initial ? t("manage.editCostomSource") : t("manage.addCostomSource")}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        {hasConditionalParams && (
          <div style={{ background: "var(--surface)", border: "1px solid var(--yellow)", borderRadius: 6, padding: "8px 12px", fontSize: 12, color: "var(--yellow)" }}>
            This custom source has conditional parameters. Use the raw config editor for full control.
          </div>
        )}
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.costomName")}</label>
          <input value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. my-source" />
        </div>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.costomBase")}</label>
          <select value={base} onChange={(e) => changeBase(e.target.value)}>
            {kinds.map((k) => <option key={k} value={k}>{k}</option>)}
          </select>
          {sourceParams[base] && (
            <div style={{ fontSize: 11, color: "var(--text-dim)", marginTop: 2 }}>
              {t("manage.validParams")}: {sourceParams[base].join(", ")}
            </div>
          )}
        </div>
        <div>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
            <span style={{ fontSize: 13, color: "var(--text-dim)" }}>{t("manage.args")}</span>
            <button onClick={addArg} style={{ fontSize: 11, padding: "2px 8px" }}>{t("manage.addArg")}</button>
          </div>
          {args.map((a, i) => (
            <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
              <input value={a.name} onChange={(e) => updateArg(i, "name", e.target.value)} placeholder={t("manage.argName")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
              <label style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 4, whiteSpace: "nowrap" }}>
                <input type="checkbox" checked={a.required} onChange={(e) => updateArg(i, "required", e.target.checked)} />
                {t("manage.argRequired")}
              </label>
              <button onClick={() => removeArg(i)} style={{ fontSize: 11, padding: "2px 8px", color: "var(--red)", background: "transparent" }}>×</button>
            </div>
          ))}
        </div>
        <div>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
            <span style={{ fontSize: 13, color: "var(--text-dim)" }}>{t("manage.sourceParams")}</span>
            <button onClick={addExtra} style={{ fontSize: 11, padding: "2px 8px" }}>{t("manage.addParam")}</button>
          </div>
          {params.length > 0 && (
            <div style={{ marginBottom: 8 }}>
              {params.map((p, i) => (
                <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
                  <span style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px", fontFamily: "var(--font-mono)", color: "var(--accent)", background: "var(--bg)", borderRadius: 4 }}>{p.key}</span>
                  {p.subEntries ? (
                    <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 3 }}>
                      {p.subEntries.map((se, si) => (
                        <div key={si} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                          <input value={se.key} onChange={(e) => {
                            const next = [...params];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub[si] = { ...sub[si], key: e.target.value };
                            next[i] = { ...next[i], subEntries: sub };
                            setParams(next);
                          }} placeholder={t("manage.paramKeyShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px", fontFamily: "var(--font-mono)" }} />
                          <input value={se.value} onChange={(e) => {
                            const next = [...params];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub[si] = { ...sub[si], value: e.target.value };
                            next[i] = { ...next[i], subEntries: sub };
                            setParams(next);
                          }} placeholder={t("manage.paramValueShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px" }} />
                          <button onClick={() => {
                            const next = [...params];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub.splice(si, 1);
                            next[i] = { ...next[i], subEntries: sub.length > 0 ? sub : undefined };
                            setParams(next);
                          }} style={{ fontSize: 11, padding: "0 6px", color: "var(--red)", background: "transparent", lineHeight: "18px" }}>×</button>
                        </div>
                      ))}
                      <button onClick={() => {
                        const next = [...params];
                        next[i] = { ...next[i], subEntries: [...(next[i].subEntries ?? []), { key: "", value: "" }] };
                        setParams(next);
                      }} style={{ fontSize: 10, padding: "1px 6px", alignSelf: "flex-start" }}>+</button>
                    </div>
                  ) : booleanParams.has(p.key) ? (
                    <label style={{ flex: 1, display: "flex", alignItems: "center", gap: 6, fontSize: 13, cursor: "pointer" }}>
                      <input type="checkbox" checked={p.value === "true"} onChange={(e) => {
                        const next = [...params];
                        next[i] = { ...next[i], value: e.target.checked ? "true" : "false" };
                        setParams(next);
                      }} />
                      {p.value === "true" ? "true" : "false"}
                    </label>
                  ) : numberParams.has(p.key) ? (
                    <input type="number" value={p.value} onChange={(e) => updateParam(i, "value", e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  ) : (
                    <input value={p.value} onChange={(e) => updateParam(i, "value", e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  )}
                </div>
              ))}
            </div>
          )}
          {extraParams.length > 0 && (
            <div style={{ marginBottom: 4 }}>
              <span style={{ fontSize: 11, color: "var(--text-dim)", fontWeight: 600 }}>{t("manage.extraParams")}:</span>
              {extraParams.map((p, i) => (
                <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
                  <input value={p.key} onChange={(e) => updateExtra(i, "key", e.target.value)} placeholder={t("manage.paramKey")} style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px" }} />
                  {p.subEntries ? (
                    <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 3 }}>
                      {p.subEntries.map((se, si) => (
                        <div key={si} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                          <input value={se.key} onChange={(e) => {
                            const next = [...extraParams];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub[si] = { ...sub[si], key: e.target.value };
                            next[i] = { ...next[i], subEntries: sub };
                            setExtraParams(next);
                          }} placeholder={t("manage.paramKeyShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px", fontFamily: "var(--font-mono)" }} />
                          <input value={se.value} onChange={(e) => {
                            const next = [...extraParams];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub[si] = { ...sub[si], value: e.target.value };
                            next[i] = { ...next[i], subEntries: sub };
                            setExtraParams(next);
                          }} placeholder={t("manage.paramValueShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px" }} />
                          <button onClick={() => {
                            const next = [...extraParams];
                            const sub = [...(next[i].subEntries ?? [])];
                            sub.splice(si, 1);
                            next[i] = { ...next[i], subEntries: sub.length > 0 ? sub : undefined };
                            setExtraParams(next);
                          }} style={{ fontSize: 11, padding: "0 6px", color: "var(--red)", background: "transparent", lineHeight: "18px" }}>×</button>
                        </div>
                      ))}
                      <button onClick={() => {
                        const next = [...extraParams];
                        next[i] = { ...next[i], subEntries: [...(next[i].subEntries ?? []), { key: "", value: "" }] };
                        setExtraParams(next);
                      }} style={{ fontSize: 10, padding: "1px 6px", alignSelf: "flex-start" }}>+</button>
                    </div>
                  ) : booleanParams.has(p.key) ? (
                    <label style={{ flex: 1, display: "flex", alignItems: "center", gap: 6, fontSize: 13, cursor: "pointer" }}>
                      <input type="checkbox" checked={p.value === "true"} onChange={(e) => {
                        const next = [...extraParams];
                        next[i] = { ...next[i], value: e.target.checked ? "true" : "false" };
                        setExtraParams(next);
                      }} />
                      {p.value === "true" ? "true" : "false"}
                    </label>
                  ) : numberParams.has(p.key) ? (
                    <input type="number" value={p.value} onChange={(e) => updateExtra(i, "value", e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  ) : (
                    <input value={p.value} onChange={(e) => updateExtra(i, "value", e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  )}
                  <button onClick={() => removeExtra(i)} style={{ fontSize: 11, padding: "2px 8px", color: "var(--red)", background: "transparent" }}>×</button>
                </div>
              ))}
            </div>
          )}
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={!name.trim() || saving}
            onClick={async () => {
              setSaving(true);
              const paramObj: Record<string, unknown> = {};
              params.forEach((p) => {
                if (p.key.trim()) {
                  if (p.subEntries) {
                    const obj: Record<string, string> = {};
                    p.subEntries.forEach((se) => { if (se.key.trim()) obj[se.key.trim()] = se.value.trim(); });
                    paramObj[p.key.trim()] = obj;
                  } else {
                    paramObj[p.key.trim()] = p.value.trim();
                  }
                }
              });
              extraParams.forEach((p) => {
                if (p.key.trim()) {
                  if (p.subEntries) {
                    const obj: Record<string, string> = {};
                    p.subEntries.forEach((se) => { if (se.key.trim()) obj[se.key.trim()] = se.value.trim(); });
                    paramObj[p.key.trim()] = obj;
                  } else {
                    paramObj[p.key.trim()] = p.value.trim();
                  }
                }
              });
              if (hasConditionalParams) {
                paramObj.if = initial!.params!.if;
              }
              const argsData = args.filter((a) => a.name.trim());
              const newName = initial && name.trim() !== originalName ? name.trim() : undefined;
              await onSave(originalName || name.trim(), base, argsData, paramObj, newName);
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function ConditionDialog({ customSourceName, initial, onSave, onClose, t }: {
  customSourceName: string;
  initial?: { condition: string; arg: string; params?: Record<string, string> };
  onSave: (arg: string, condition: string, params: Record<string, string>) => Promise<void>;
  onClose: () => void;
  t: (key: string, vars?: Record<string, string | number>) => string;
}) {
  const [arg, setArg] = useState(initial?.arg ?? "");
  const [condition, setCondition] = useState(initial?.condition ?? "exists");
  const [params, setParams] = useState<{ key: string; value: string }[]>(
    Object.entries(initial?.params ?? {}).map(([k, v]) => ({ key: k, value: v }))
  );
  const [saving, setSaving] = useState(false);

  const addParam = () => setParams([...params, { key: "", value: "" }]);
  const updateParam = (i: number, field: "key" | "value", val: string) => {
    const next = [...params];
    next[i] = { ...next[i], [field]: val };
    setParams(next);
  };
  const removeParam = (i: number) => setParams(params.filter((_, idx) => idx !== i));

  const CONDITION_TYPES = ["exists", "not-empty", "equals", "regex"];

  return (
    <Modal title={`${initial ? t("manage.editCondition") : t("manage.addCondition")} — ${customSourceName}`}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.conditionArg")}</label>
          <input value={arg} onChange={(e) => setArg(e.target.value)} placeholder="e.g. my-arg" />
        </div>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.conditionType")}</label>
          <select value={condition} onChange={(e) => setCondition(e.target.value)}>
            {CONDITION_TYPES.map((ct) => <option key={ct} value={ct}>{ct}</option>)}
          </select>
        </div>
        <div>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
            <span style={{ fontSize: 13, color: "var(--text-dim)" }}>{t("manage.conditionParams")}</span>
            <button onClick={addParam} style={{ fontSize: 11, padding: "2px 8px" }}>+</button>
          </div>
          {params.map((p, i) => (
            <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
              <input value={p.key} onChange={(e) => updateParam(i, "key", e.target.value)} placeholder={t("manage.paramKey")} style={{ flex: 1, fontSize: 12, padding: "3px 6px", fontFamily: "var(--font-mono)" }} />
              <input value={p.value} onChange={(e) => updateParam(i, "value", e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 2, fontSize: 12, padding: "3px 6px" }} />
              <button onClick={() => removeParam(i)} style={{ fontSize: 11, padding: "0 6px", color: "var(--red)", background: "transparent" }}>×</button>
            </div>
          ))}
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={!arg.trim() || !condition.trim() || saving}
            onClick={async () => {
              setSaving(true);
              const paramObj: Record<string, string> = {};
              params.forEach((p) => { if (p.key.trim()) paramObj[p.key.trim()] = p.value.trim(); });
              await onSave(arg.trim(), condition.trim(), paramObj);
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}

// ── Config Dialogs ─────────────────────────────────────────────────────────

function AddConfigDialog({ onSave, onClose, t }: {
  onSave: (sourceType: string, params: Record<string, string | Record<string, string>>) => Promise<void>;
  onClose: () => void;
  t: (key: string) => string;
}) {
  const { kinds, sourceParams, booleanParams, objectParams, numberParams } = useSourceKinds();
  const [kind, setKind] = useState(kinds[0]);
  const [params, setParams] = useState<{ key: string; value: string; subEntries?: { key: string; value: string }[] }[]>(
    (sourceParams[kinds[0]] ?? []).map((k) =>
      objectParams.has(k) ? { key: k, value: "", subEntries: [] } : { key: k, value: "" }
    )
  );
  const [extraParams, setExtraParams] = useState<{ key: string; value: string; subEntries?: { key: string; value: string }[] }[]>([]);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    const known = sourceParams[kind] ?? [];
    setParams(known.map((k) =>
      objectParams.has(k) ? { key: k, value: "", subEntries: [] } : { key: k, value: "" }
    ));
    setExtraParams([]);
  }, [kind, sourceParams, objectParams]);

  const updateParam = (i: number, val: string) => {
    const next = [...params];
    next[i] = { ...next[i], value: val };
    setParams(next);
  };
  const updateSubEntry = (pi: number, si: number, field: "key" | "value", val: string) => {
    const next = [...params];
    const sub = [...(next[pi].subEntries ?? [])];
    sub[si] = { ...sub[si], [field]: val };
    next[pi] = { ...next[pi], subEntries: sub };
    setParams(next);
  };
  const addSubEntry = (pi: number) => {
    const next = [...params];
    next[pi] = { ...next[pi], subEntries: [...(next[pi].subEntries ?? []), { key: "", value: "" }] };
    setParams(next);
  };
  const removeSubEntry = (pi: number, si: number) => {
    const next = [...params];
    const sub = [...(next[pi].subEntries ?? [])];
    sub.splice(si, 1);
    next[pi] = { ...next[pi], subEntries: sub.length > 0 ? sub : undefined };
    setParams(next);
  };

  const addExtra = () => setExtraParams([...extraParams, { key: "", value: "" }]);
  const updateExtra = (i: number, field: "key" | "value", val: string) => {
    const next = [...extraParams];
    next[i] = { ...next[i], [field]: val };
    setExtraParams(next);
  };
  const removeExtra = (i: number) => setExtraParams(extraParams.filter((_, idx) => idx !== i));

  return (
    <Modal title={t("manage.addConfig")}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.configSourceType")}</label>
          <select value={kind} onChange={(e) => setKind(e.target.value)}>
            {kinds.map((k) => <option key={k} value={k}>{k}</option>)}
          </select>
          {sourceParams[kind] && (
            <div style={{ fontSize: 11, color: "var(--text-dim)", marginTop: 2 }}>
              {t("manage.validParams")}: {sourceParams[kind].join(", ")}
            </div>
          )}
        </div>
        <div>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
            <span style={{ fontSize: 13, color: "var(--text-dim)" }}>{t("manage.sourceParams")}</span>
          </div>
          {params.length > 0 && (
            <div style={{ marginBottom: 8 }}>
              {params.map((p, i) => (
                <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
                  <span style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px", fontFamily: "var(--font-mono)", color: "var(--accent)", background: "var(--bg)", borderRadius: 4 }}>{p.key}</span>
                  {booleanParams.has(p.key) ? (
                    <label style={{ flex: 1, display: "flex", alignItems: "center", gap: 6, fontSize: 13, cursor: "pointer" }}>
                      <input type="checkbox" checked={p.value === "true"} onChange={(e) => {
                        const next = [...params];
                        next[i] = { ...next[i], value: e.target.checked ? "true" : "false" };
                        setParams(next);
                      }} />
                      {p.value === "true" ? "true" : "false"}
                    </label>
                  ) : numberParams.has(p.key) ? (
                    <input type="number" value={p.value} onChange={(e) => updateParam(i, e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  ) : p.subEntries ? (
                    <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 3 }}>
                      {p.subEntries.map((se, si) => (
                        <div key={si} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                          <input value={se.key} onChange={(e) => updateSubEntry(i, si, "key", e.target.value)} placeholder={t("manage.paramKeyShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px", fontFamily: "var(--font-mono)" }} />
                          <input value={se.value} onChange={(e) => updateSubEntry(i, si, "value", e.target.value)} placeholder={t("manage.paramValueShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px" }} />
                          <button onClick={() => removeSubEntry(i, si)} style={{ fontSize: 11, padding: "0 6px", color: "var(--red)", background: "transparent", lineHeight: "18px" }}>×</button>
                        </div>
                      ))}
                      <button onClick={() => addSubEntry(i)} style={{ fontSize: 10, padding: "1px 6px", alignSelf: "flex-start" }}>+</button>
                    </div>
                  ) : (
                    <input value={p.value} onChange={(e) => updateParam(i, e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  )}
                </div>
              ))}
            </div>
          )}
          {extraParams.length > 0 && (
            <div>
              <span style={{ fontSize: 11, color: "var(--text-dim)", fontWeight: 600 }}>{t("manage.extraParams")}:</span>
              {extraParams.map((p, i) => (
                <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
                  <input value={p.key} onChange={(e) => updateExtra(i, "key", e.target.value)} placeholder={t("manage.paramKey")} style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px" }} />
                  <input value={p.value} onChange={(e) => updateExtra(i, "value", e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                  <button onClick={() => removeExtra(i)} style={{ fontSize: 11, padding: "2px 8px", color: "var(--red)", background: "transparent" }}>×</button>
                </div>
              ))}
            </div>
          )}
          <button onClick={addExtra} style={{ fontSize: 11, padding: "2px 8px", marginTop: 4 }}>{t("manage.addParam")}</button>
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={saving}
            onClick={async () => {
              setSaving(true);
              const paramObj: Record<string, string | Record<string, string>> = {};
              params.forEach((p) => {
                if (p.key.trim()) {
                  if (p.subEntries) {
                    const obj: Record<string, string> = {};
                    p.subEntries.forEach((se) => { if (se.key.trim()) obj[se.key.trim()] = se.value.trim(); });
                    paramObj[p.key.trim()] = obj;
                  } else {
                    paramObj[p.key.trim()] = p.value.trim();
                  }
                }
              });
              extraParams.forEach((p) => {
                if (p.key.trim()) paramObj[p.key.trim()] = p.value.trim();
              });
              await onSave(kind, paramObj);
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function EditConfigDialog({ sourceType, initialParams, onSave, onClose, t }: {
  sourceType: string;
  initialParams: Record<string, unknown>;
  onSave: (params: Record<string, string | Record<string, string>>) => Promise<void>;
  onClose: () => void;
  t: (key: string) => string;
}) {
  const { sourceParams, booleanParams, numberParams, objectParams } = useSourceKinds();
  const [paramList, setParamList] = useState<{ key: string; value: string; subEntries?: { key: string; value: string }[] }[]>(() => {
    const known = sourceParams[sourceType] ?? [];
    const entries: { key: string; value: string; subEntries?: { key: string; value: string }[] }[] = [];
    const seen = new Set<string>();
    for (const k of known) {
      const v = initialParams[k];
      if (objectParams.has(k)) {
        entries.push({
          key: k, value: "",
          subEntries: typeof v === "object" && v !== null && !Array.isArray(v)
            ? Object.entries(v).map(([sk, sv]) => ({ key: sk, value: String(sv) }))
            : [],
        });
      } else {
        entries.push({ key: k, value: k in initialParams ? String(initialParams[k]) : "" });
      }
      seen.add(k);
    }
    for (const [k, v] of Object.entries(initialParams)) {
      if (!seen.has(k)) {
        if (typeof v === "object" && v !== null && !Array.isArray(v)) {
          entries.push({ key: k, value: "", subEntries: Object.entries(v).map(([sk, sv]) => ({ key: sk, value: String(sv) })) });
        } else {
          entries.push({ key: k, value: String(v) });
        }
      }
    }
    return entries;
  });
  const [saving, setSaving] = useState(false);

  const addExtra = () => setParamList([...paramList, { key: "", value: "" }]);
  const updateParam = (i: number, field: "key" | "value", val: string) => {
    const next = [...paramList];
    next[i] = { ...next[i], [field]: val };
    setParamList(next);
  };
  const removeParam = (i: number) => setParamList(paramList.filter((_, idx) => idx !== i));

  const knownParams = sourceParams[sourceType] ?? [];

  return (
    <Modal title={`${t("manage.editConfigParams")} — ${sourceType}`}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <span style={{ fontSize: 13, color: "var(--text-dim)" }}>{t("manage.configSourceType")}: <strong style={{ color: "var(--accent)" }}>{sourceType}</strong></span>
          {sourceParams[sourceType] && (
            <div style={{ fontSize: 11, color: "var(--text-dim)", marginTop: 2 }}>
              {t("manage.validParams")}: {sourceParams[sourceType].join(", ")}
            </div>
          )}
        </div>
        <div>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
            <span style={{ fontSize: 13, color: "var(--text-dim)" }}>{t("manage.sourceParams")}</span>
            <button onClick={addExtra} style={{ fontSize: 11, padding: "2px 8px" }}>{t("manage.addParam")}</button>
          </div>
          {paramList.map((p, i) => {
            const isKnown = knownParams.includes(p.key);
            return (
              <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
                {isKnown ? (
                  <span style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px", fontFamily: "var(--font-mono)", color: "var(--accent)", background: "var(--bg)", borderRadius: 4 }}>{p.key}</span>
                ) : (
                  <input value={p.key} onChange={(e) => updateParam(i, "key", e.target.value)} placeholder={t("manage.paramKey")} style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px" }} />
                )}
                {p.subEntries ? (
                  <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 3 }}>
                    {p.subEntries.map((se, si) => (
                      <div key={si} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                        <input value={se.key} onChange={(e) => {
                          const next = [...paramList];
                          const sub = [...(next[i].subEntries ?? [])];
                          sub[si] = { ...sub[si], key: e.target.value };
                          next[i] = { ...next[i], subEntries: sub };
                          setParamList(next);
                        }} placeholder={t("manage.paramKeyShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px", fontFamily: "var(--font-mono)" }} />
                        <input value={se.value} onChange={(e) => {
                          const next = [...paramList];
                          const sub = [...(next[i].subEntries ?? [])];
                          sub[si] = { ...sub[si], value: e.target.value };
                          next[i] = { ...next[i], subEntries: sub };
                          setParamList(next);
                        }} placeholder={t("manage.paramValueShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px" }} />
                        <button onClick={() => {
                          const next = [...paramList];
                          const sub = [...(next[i].subEntries ?? [])];
                          sub.splice(si, 1);
                          next[i] = { ...next[i], subEntries: sub.length > 0 ? sub : undefined };
                          setParamList(next);
                        }} style={{ fontSize: 11, padding: "0 6px", color: "var(--red)", background: "transparent", lineHeight: "18px" }}>×</button>
                      </div>
                    ))}
                    <button onClick={() => {
                      const next = [...paramList];
                      next[i] = { ...next[i], subEntries: [...(next[i].subEntries ?? []), { key: "", value: "" }] };
                      setParamList(next);
                    }} style={{ fontSize: 10, padding: "1px 6px", alignSelf: "flex-start" }}>+</button>
                  </div>
                ) : booleanParams.has(p.key) ? (
                  <label style={{ flex: 1, display: "flex", alignItems: "center", gap: 6, fontSize: 13, cursor: "pointer" }}>
                    <input type="checkbox" checked={p.value === "true"} onChange={(e) => {
                      const next = [...paramList];
                      next[i] = { ...next[i], value: e.target.checked ? "true" : "false" };
                      setParamList(next);
                    }} />
                    {p.value === "true" ? "true" : "false"}
                  </label>
                ) : numberParams.has(p.key) ? (
                  <input type="number" value={p.value} onChange={(e) => updateParam(i, "value", e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                ) : (
                  <input value={p.value} onChange={(e) => updateParam(i, "value", e.target.value)} placeholder={t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                )}
                {!isKnown && (
                  <button onClick={() => removeParam(i)} style={{ fontSize: 11, padding: "2px 8px", color: "var(--red)", background: "transparent" }}>×</button>
                )}
              </div>
            );
          })}
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={saving}
            onClick={async () => {
              setSaving(true);
              const paramObj: Record<string, string | Record<string, string>> = {};
              paramList.forEach((p) => {
                if (p.key.trim()) {
                  if (p.subEntries) {
                    const obj: Record<string, string> = {};
                    p.subEntries.forEach((se) => { if (se.key.trim()) obj[se.key.trim()] = se.value.trim(); });
                    paramObj[p.key.trim()] = obj;
                  } else {
                    paramObj[p.key.trim()] = p.value.trim();
                  }
                }
              });
              await onSave(paramObj);
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}

// ── Edit Dialogs ─────────────────────────────────────────────────────────

function EditSoftwareDialog({ swId, initialName, onSave, onClose, t }: {
  swId: string;
  initialName: string;
  onSave: (name: string) => void;
  onClose: () => void;
  t: (key: string) => string;
}) {
  const [name, setName] = useState(initialName);
  const [saving, setSaving] = useState(false);

  return (
    <Modal title={t("manage.editSoftware") + " — " + swId}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.softwareName")}</label>
          <input value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. My App" className="input-sans" />
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={!name.trim() || saving}
            onClick={async () => {
              setSaving(true);
              await onSave(name.trim());
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function EditChannelDialog({ swId, initialName, onSave, onClose, t }: {
  swId: string;
  initialName: string;
  onSave: (newName: string) => void;
  onClose: () => void;
  t: (key: string) => string;
}) {
  const [name, setName] = useState(initialName);
  const [saving, setSaving] = useState(false);

  return (
    <Modal title={`${t("manage.editChannel")} — ${swId}`}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <label style={{ fontSize: 13, color: "var(--text-dim)", display: "block", marginBottom: 4 }}>{t("manage.channelName")}</label>
          <input value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. stable" />
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={!name.trim() || saving}
            onClick={async () => {
              setSaving(true);
              await onSave(name.trim());
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function EditSourceDialog({ channelName, kind, params, onSave, onClose, t, configDefaults }: {
  swId: string;
  channelName: string;
  kind: string;
  params: Record<string, unknown>;
  onSave: (kind: string, params: Record<string, string | Record<string, string>>) => void;
  onClose: () => void;
  t: (key: string, vars?: Record<string, string>) => string;
  configDefaults?: Record<string, Record<string, unknown>>;
}) {
  const { sourceParams, requiredParams, booleanParams, numberParams } = useSourceKinds();
  const [knownParams, setKnownParams] = useState<string[]>(sourceParams[kind] ?? []);
  const kindDefaults = configDefaults?.[kind] ?? {};
  // Initialize: known params (with existing values) + extra params not in known list
  const [paramList, setParamList] = useState<{ key: string; value: string; subEntries?: { key: string; value: string }[] }[]>(() => {
    const known = sourceParams[kind] ?? [];
    const entries: { key: string; value: string; subEntries?: { key: string; value: string }[] }[] = [];
    const seen = new Set<string>();
    for (const k of known) {
      const v = params[k];
      if (typeof v === "object" && v !== null && !Array.isArray(v)) {
        entries.push({ key: k, value: "", subEntries: Object.entries(v).map(([sk, sv]) => ({ key: sk, value: String(sv) })) });
      } else {
        entries.push({ key: k, value: k in params ? String(params[k]) : "" });
      }
      seen.add(k);
    }
    for (const [k, v] of Object.entries(params)) {
      if (!seen.has(k)) {
        if (typeof v === "object" && v !== null && !Array.isArray(v)) {
          entries.push({ key: k, value: "", subEntries: Object.entries(v).map(([sk, sv]) => ({ key: sk, value: String(sv) })) });
        } else {
          entries.push({ key: k, value: String(v) });
        }
      }
    }
    return entries;
  });
  const [saving, setSaving] = useState(false);

  // Fetch params info for custom sources (fallback when not in built-in params)
  useEffect(() => {
    if (sourceParams[kind]) {
      setKnownParams(sourceParams[kind]);
      return;
    }
    (async () => {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        const info = JSON.parse(await invoke<string>("get_source_params_info", { kind }));
        setKnownParams(info.params);
      } catch {}
    })();
  }, [kind, sourceParams]);

  const addParam = () => setParamList([...paramList, { key: "", value: "" }]);
  const updateParam = (i: number, field: "key" | "value", val: string) => {
    const next = [...paramList];
    next[i] = { ...next[i], [field]: val };
    setParamList(next);
  };
  const removeParam = (i: number) => setParamList(paramList.filter((_, idx) => idx !== i));

  const unfilled = paramList.filter((p) => (requiredParams[kind] ?? []).includes(p.key) && !p.value.trim()).map((p) => p.key);

  return (
    <Modal title={`${t("manage.editSource")} — ${kind}` + (channelName ? ` (${channelName})` : "")}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <span style={{ fontSize: 13, color: "var(--text-dim)" }}>{t("manage.sourceKind")}: <strong style={{ color: "var(--accent)" }}>{kind}</strong></span>
          {sourceParams[kind] && (
            <div style={{ fontSize: 11, color: "var(--text-dim)", marginTop: 2 }}>
              {t("manage.validParams")}: {sourceParams[kind].join(", ")}
            </div>
          )}
        </div>
        <div>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
            <span style={{ fontSize: 13, color: "var(--text-dim)" }}>{t("manage.sourceParams")}</span>
            <button onClick={addParam} style={{ fontSize: 11, padding: "2px 8px" }}>{t("manage.addParam")}</button>
          </div>
          {paramList.map((p, i) => {
            const isKnown = knownParams.includes(p.key);
            return (
              <div key={i} style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}>
                {isKnown ? (
                  <span style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px", fontFamily: "var(--font-mono)", color: "var(--accent)", background: "var(--bg)", borderRadius: 4 }}>{p.key}</span>
                ) : (
                  <input value={p.key} onChange={(e) => updateParam(i, "key", e.target.value)} placeholder={t("manage.paramKey")} style={{ width: 140, flexShrink: 0, minWidth: 0, fontSize: 13, padding: "4px 8px" }} />
                )}
                {p.subEntries ? (
                  <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 3 }}>
                    {p.subEntries.map((se, si) => (
                      <div key={si} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                        <input value={se.key} onChange={(e) => {
                          const next = [...paramList];
                          const sub = [...(next[i].subEntries ?? [])];
                          sub[si] = { ...sub[si], key: e.target.value };
                          next[i] = { ...next[i], subEntries: sub };
                          setParamList(next);
                        }} placeholder={t("manage.paramKeyShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px", fontFamily: "var(--font-mono)" }} />
                        <input value={se.value} onChange={(e) => {
                          const next = [...paramList];
                          const sub = [...(next[i].subEntries ?? [])];
                          sub[si] = { ...sub[si], value: e.target.value };
                          next[i] = { ...next[i], subEntries: sub };
                          setParamList(next);
                        }} placeholder={t("manage.paramValueShort")} style={{ flex: 1, fontSize: 12, padding: "2px 6px" }} />
                        <button onClick={() => {
                          const next = [...paramList];
                          const sub = [...(next[i].subEntries ?? [])];
                          sub.splice(si, 1);
                          next[i] = { ...next[i], subEntries: sub };
                          setParamList(next);
                        }} style={{ fontSize: 11, padding: "0 6px", color: "var(--red)", background: "transparent", lineHeight: "18px" }}>×</button>
                      </div>
                    ))}
                    <button onClick={() => {
                      const next = [...paramList];
                      next[i] = { ...next[i], subEntries: [...(next[i].subEntries ?? []), { key: "", value: "" }] };
                      setParamList(next);
                    }} style={{ fontSize: 10, padding: "1px 6px", alignSelf: "flex-start" }}>+</button>
                  </div>
                ) : booleanParams.has(p.key) ? (
                  <label style={{ flex: 1, display: "flex", alignItems: "center", gap: 6, fontSize: 13, cursor: "pointer" }}>
                    <input type="checkbox" checked={p.value === "true"} onChange={(e) => {
                      const next = [...paramList];
                      next[i] = { ...next[i], value: e.target.checked ? "true" : "false" };
                      setParamList(next);
                    }} />
                    {p.value === "true" ? "true" : "false"}
                    {kindDefaults[p.key] !== undefined && !p.value.trim() && (
                      <span style={{ fontSize: 10, color: "var(--text-dim)" }}>({t("manage.default")}: {String(kindDefaults[p.key])})</span>
                    )}
                  </label>
                ) : numberParams.has(p.key) ? (
                  <input type="number" value={p.value} onChange={(e) => updateParam(i, "value", e.target.value)} placeholder={kindDefaults[p.key] !== undefined && !p.value.trim() ? `${t("manage.default")}: ${String(kindDefaults[p.key])}` : t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                ) : (
                  <input value={p.value} onChange={(e) => updateParam(i, "value", e.target.value)} placeholder={kindDefaults[p.key] !== undefined && !p.value.trim() ? `${t("manage.default")}: ${String(kindDefaults[p.key])}` : t("manage.paramValue")} style={{ flex: 1, fontSize: 13, padding: "4px 8px" }} />
                )}
                {!isKnown && (
                  <button onClick={() => removeParam(i)} style={{ fontSize: 11, padding: "2px 8px", color: "var(--red)", background: "transparent" }}>×</button>
                )}
              </div>
            );
          })}
          {channelName && unfilled.length > 0 && (
            <div style={{ fontSize: 11, color: "var(--red)", marginTop: 4, marginBottom: 2, paddingLeft: 2 }}>
              {t("manage.unfilledParams", { params: unfilled.join(", ") })}
            </div>
          )}
        </div>
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button onClick={onClose} style={{ fontSize: 13 }}>{t("common.cancel")}</button>
          <button
            className="primary"
            disabled={saving}
            onClick={async () => {
              setSaving(true);
              const paramObj: Record<string, string | Record<string, string>> = {};
              paramList.forEach((p) => {
                if (p.key.trim()) {
                  if (p.subEntries) {
                    const obj: Record<string, string> = {};
                    p.subEntries.forEach((se) => { if (se.key.trim()) obj[se.key.trim()] = se.value.trim(); });
                    paramObj[p.key.trim()] = obj;
                  } else {
                    paramObj[p.key.trim()] = p.value.trim();
                  }
                }
              });
              await onSave(kind, paramObj);
              onClose();
            }}
          >
            {t("manage.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}
