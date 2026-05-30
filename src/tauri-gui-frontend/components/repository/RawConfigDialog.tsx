import { useState, useEffect } from "react";
import Editor from "@monaco-editor/react";
import { useTheme } from "../../hooks/useTheme";
import { useMonacoSetup } from "../../hooks/useMonaco";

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
        <div
            style={{
                position: "fixed",
                inset: 0,
                background: "rgba(0,0,0,0.6)",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                zIndex: 1000,
            }}
        >
            <div
                style={{
                    background: "var(--bg)",
                    borderRadius: 12,
                    width: "90vw",
                    height: "90vh",
                    display: "flex",
                    flexDirection: "column",
                    overflow: "hidden",
                }}
            >
                {/* Header */}
                <div
                    style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        padding: "12px 16px",
                        borderBottom: "1px solid var(--surface)",
                    }}
                >
                    <h3 style={{ fontSize: 16, fontWeight: 700 }}>{t("manage.editRawConfig")}</h3>
                    <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                        <button
                            onClick={handleValidate}
                            disabled={loading}
                            style={{ fontSize: 12, padding: "5px 12px" }}
                        >
                            {t("config.validate")}
                        </button>
                        <button
                            className="primary"
                            onClick={handleSave}
                            disabled={loading || saving}
                            style={{
                                fontSize: 12,
                                padding: "5px 12px",
                                opacity: loading || saving ? 0.6 : 1,
                            }}
                        >
                            {saving ? t("config.saving") : t("config.save")}
                        </button>
                        <button
                            onClick={onClose}
                            style={{
                                fontSize: 12,
                                padding: "5px 12px",
                                background: "transparent",
                                color: "var(--text-dim)",
                            }}
                        >
                            {t("common.close")}
                        </button>
                    </div>
                </div>

                {/* Validation banner */}
                {validationMsg && (
                    <div
                        style={{
                            padding: "8px 16px",
                            fontSize: 13,
                            background: "var(--surface)",
                            color: validationMsg.ok ? "var(--green)" : "var(--red)",
                            borderBottom: `1px solid ${validationMsg.ok ? "var(--green)" : "var(--red)"}`,
                        }}
                    >
                        {validationMsg.msg}
                    </div>
                )}

                {/* Editor */}
                <div style={{ flex: 1, overflow: "hidden" }}>
                    {loading || !monacoReady ? (
                        <div style={{ padding: 24, color: "var(--text-dim)" }}>
                            {t("common.loading")}
                        </div>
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

export default RawConfigDialog;
