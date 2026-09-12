import { useEffect, useState, useCallback } from "react";
import { useTranslation } from "react-i18next";
import Editor from "@monaco-editor/react";
import { useMonacoSetup } from "../hooks/useMonaco";
import { useTheme } from "../hooks/useTheme";
import PageHeader from "../components/PageHeader";
import EmptyState from "../components/EmptyState";
import { errorMessage, isMissingRepo, isValidationError } from "../utils/errors";

export default function ConfigEditor() {
    const { t } = useTranslation();
    const { theme } = useTheme();
    const monacoReady = useMonacoSetup();
    const [content, setContent] = useState("");
    const [loading, setLoading] = useState(true);
    const [saving, setSaving] = useState(false);
    const [noConfig, setNoConfig] = useState(false);
    // Whether the buffer differs from what is on disk. Drives the unsaved
    // indicator and the guard that stops a reload from discarding edits.
    const [dirty, setDirty] = useState(false);
    const [loadError, setLoadError] = useState<string | null>(null);
    const [validationMsg, setValidationMsg] = useState<{
        ok: boolean;
        msg: string;
    } | null>(null);
    const handleEditorMount = useCallback(() => {
        // noop
    }, []);

    // The file is read once per mount. `t` is deliberately NOT a dependency:
    // it used to be, so switching the UI language re-ran `load()` and silently
    // threw away everything the user had typed but not saved.
    const load = useCallback(async () => {
        setLoading(true);
        setNoConfig(false);
        setLoadError(null);
        try {
            const { invoke } = await import("@tauri-apps/api/core");
            const data = await invoke<string>("read_config");
            setContent(data);
            setDirty(false);
        } catch (err) {
            if (isMissingRepo(err)) {
                setNoConfig(true);
            } else {
                // Never write the error into the editor buffer: the editor is
                // the file's contents, and saving would persist the message.
                setLoadError(errorMessage(err));
            }
        } finally {
            setLoading(false);
        }
    }, []);

    useEffect(() => {
        load();
    }, [load]);

    // Warn before the window closes with unsaved edits.
    useEffect(() => {
        if (!dirty) return;
        const handler = (e: BeforeUnloadEvent) => {
            e.preventDefault();
            e.returnValue = "";
        };
        window.addEventListener("beforeunload", handler);
        return () => window.removeEventListener("beforeunload", handler);
    }, [dirty]);

    const handleSave = useCallback(async () => {
        setSaving(true);
        setValidationMsg(null);
        try {
            const { invoke } = await import("@tauri-apps/api/core");
            // `write_config` validates the document before writing it, so there
            // is no separate pre-validate call: it only doubled the work and
            // made the two failure modes hard to tell apart.
            await invoke("write_config", { content });
            setDirty(false);
            setValidationMsg({ ok: true, msg: t("config.saved") });
        } catch (err) {
            const msg = errorMessage(err);
            // A validation rejection means the document was understood but is
            // wrong; anything else (I/O, unwritable path) is a save failure.
            if (isValidationError(err)) {
                setValidationMsg({ ok: false, msg });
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
                {dirty && (
                    <span style={{ color: "var(--text-dim)", fontSize: 13, alignSelf: "center" }}>
                        {t("config.unsaved")}
                    </span>
                )}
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

            {loadError && (
                <div
                    role="alert"
                    style={{
                        background: "var(--surface)",
                        border: "1px solid var(--red)",
                        borderRadius: 8,
                        padding: "10px 14px",
                        color: "var(--red)",
                        fontSize: 14,
                        marginBottom: 16,
                    }}
                >
                    {t("config.loadError")}: {loadError}
                </div>
            )}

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
                            setDirty(true);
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
