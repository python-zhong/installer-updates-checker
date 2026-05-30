import { useEffect, useState, useCallback } from "react";
import { useTranslation } from "react-i18next";
import Editor from "@monaco-editor/react";
import { useMonacoSetup } from "../hooks/useMonaco";
import { useTheme } from "../hooks/useTheme";
import PageHeader from "../components/PageHeader";
import EmptyState from "../components/EmptyState";

export default function ConfigEditor() {
    const { t } = useTranslation();
    const { theme } = useTheme();
    const monacoReady = useMonacoSetup();
    const [content, setContent] = useState("");
    const [loading, setLoading] = useState(true);
    const [saving, setSaving] = useState(false);
    const [noConfig, setNoConfig] = useState(false);
    const [validationMsg, setValidationMsg] = useState<{
        ok: boolean;
        msg: string;
    } | null>(null);
    const handleEditorMount = useCallback(() => {
        // noop
    }, []);

    const load = useCallback(async () => {
        setLoading(true);
        setNoConfig(false);
        try {
            const { invoke } = await import("@tauri-apps/api/core");
            const data = await invoke<string>("read_config");
            setContent(data);
        } catch (err) {
            const msg = String(err);
            if (
                msg.includes("No such file") ||
                msg.includes("os error 2") ||
                msg.includes("NotFound")
            ) {
                setNoConfig(true);
            } else {
                setContent(`# ${t("config.loadError")}: ${err}`);
            }
        } finally {
            setLoading(false);
        }
    }, [t]);

    useEffect(() => {
        load();
    }, [load]);

    const handleSave = useCallback(async () => {
        setSaving(true);
        setValidationMsg(null);
        try {
            const { invoke } = await import("@tauri-apps/api/core");
            // Validate first
            await invoke("validate_config", { content });
            // Then save
            await invoke("write_config", { content });
            setValidationMsg({ ok: true, msg: t("config.saved") });
        } catch (err) {
            const msg = String(err);
            // Distinguish validation error vs save error
            if (msg.includes("Invalid config")) {
                setValidationMsg({ ok: false, msg: msg });
            } else {
                setValidationMsg({ ok: false, msg: `${t("config.saveError")}: ${msg}` });
            }
        } finally {
            setSaving(false);
        }
    }, [content, t]);

    const handleValidate = useCallback(async () => {
        try {
            const { invoke } = await import("@tauri-apps/api/core");
            await invoke("validate_config", { content });
            setValidationMsg({ ok: true, msg: t("config.validationPassed") });
        } catch (err) {
            setValidationMsg({
                ok: false,
                msg: `${t("config.validationFailed")}: ${err}`,
            });
        }
    }, [content, t]);

    if (noConfig) {
        return (
            <EmptyState
                title={t("dashboard.noConfigTitle")}
                description={t("dashboard.needsConfig")}
            />
        );
    }

    return (
        <div>
            <PageHeader title={t("config.title")} subtitle={t("config.subtitle")}>
                <button
                    onClick={handleValidate}
                    disabled={loading}
                    style={{ fontSize: 13, padding: "6px 12px" }}
                >
                    {t("config.validate")}
                </button>
                <button
                    className="primary"
                    onClick={handleSave}
                    disabled={loading || saving}
                    style={{ opacity: loading || saving ? 0.6 : 1 }}
                >
                    {saving ? t("config.saving") : t("config.save")}
                </button>
            </PageHeader>

            {validationMsg && (
                <div
                    style={{
                        background: "var(--surface)",
                        border: `1px solid ${validationMsg.ok ? "var(--green)" : "var(--red)"}`,
                        borderRadius: 8,
                        padding: "10px 14px",
                        color: validationMsg.ok ? "var(--green)" : "var(--red)",
                        fontSize: 14,
                        marginBottom: 16,
                    }}
                >
                    {validationMsg.msg}
                </div>
            )}

            {loading || !monacoReady ? (
                <p style={{ color: "var(--text-dim)" }}>{t("common.loading")}</p>
            ) : (
                <div
                    style={{
                        width: "100%",
                        minHeight: "calc(100vh - 200px)",
                        border: "1px solid var(--surface)",
                        borderRadius: 8,
                        overflow: "hidden",
                    }}
                >
                    <Editor
                        height="calc(100vh - 200px)"
                        language="toml"
                        value={content}
                        theme={theme === "light" ? "vs-light" : "vs-dark"}
                        onMount={handleEditorMount}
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
                            renderWhitespace: "selection",
                            tabSize: 2,
                            automaticLayout: true,
                            wordWrap: "on",
                            padding: { top: 8, bottom: 8 },
                        }}
                    />
                </div>
            )}
        </div>
    );
}
