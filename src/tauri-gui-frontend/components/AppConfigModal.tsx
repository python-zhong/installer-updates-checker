import { useEffect, useState, useRef, useId } from "react";
import { useTranslation } from "react-i18next";
import { useTheme } from "../hooks/useTheme";
import { useDialogA11y } from "../hooks/useDialogA11y";

function applyFont(font: string) {
    document.documentElement.style.setProperty(
        "--font-mono",
        font ||
            "'JetBrains Mono', 'Cascadia Code', 'Cascadia Mono', 'Consolas', monospace, sans-serif",
    );
}

interface Props {
    open: boolean;
    onClose: () => void;
}

export default function AppConfigModal({ open, onClose }: Props) {
    const titleId = useId();
    // Dialog semantics, Escape and a focus trap for this bespoke overlay.
    const dialogRef = useDialogA11y({ onClose, active: open });
    const { t, i18n } = useTranslation();
    const { mode, setMode } = useTheme();
    const [fontValue, setFontValue] = useState("");
    const [startupBehavior, setStartupBehavior] = useState<string>("last");
    const [defaultDir, setDefaultDir] = useState<string>("");
    const [currentConfig, setCurrentConfig] = useState<Record<string, unknown>>({});
    const configRef = useRef(currentConfig);
    configRef.current = currentConfig;

    useEffect(() => {
        if (open) {
            import("@tauri-apps/api/core").then(async ({ invoke }) => {
                const config = await invoke<Record<string, unknown>>("get_app_config");
                setCurrentConfig(config);
                setStartupBehavior((config.startup_behavior as string) || "last");
                setDefaultDir((config.default_dir as string) || "");
                const font =
                    (config.font_mono as string) || localStorage.getItem("instckr_font_mono") || "";
                setFontValue(font);
            });
        }
    }, [open]);

    const handleFontChange = (val: string) => {
        const trimmed = val.trim();
        setFontValue(trimmed);
        localStorage.setItem("instckr_font_mono", trimmed);
        applyFont(trimmed);
        const updated = { ...configRef.current, font_mono: trimmed };
        setCurrentConfig(updated);
        import("@tauri-apps/api/core").then(({ invoke }) => {
            invoke("set_app_config", { config: updated }).catch(() => {});
        });
    };

    const handleStartupBehaviorChange = (val: string) => {
        setStartupBehavior(val);
        const updated = { ...configRef.current, startup_behavior: val };
        setCurrentConfig(updated);
        import("@tauri-apps/api/core").then(({ invoke }) => {
            invoke("set_app_config", { config: updated }).catch(() => {});
        });
    };

    const pickDefaultDir = async () => {
        try {
            const { open: dialog, message } = await import("@tauri-apps/plugin-dialog");
            const selected = await dialog({ directory: true, multiple: false });
            if (selected) {
                const path = selected as string;
                const { invoke } = await import("@tauri-apps/api/core");
                const hasRepo = await invoke<boolean>("check_repo_exists", { path });
                if (!hasRepo) {
                    await message(t("dashboard.invalidDirMsg"), {
                        title: t("dashboard.invalidDirTitle"),
                        kind: "error",
                    });
                    return;
                }
                setDefaultDir(path);
                const updated = { ...configRef.current, default_dir: path };
                setCurrentConfig(updated);
                await invoke("set_app_config", { config: updated }).catch(() => {});
            }
        } catch {
            // not in Tauri environment
        }
    };

    if (!open) return null;

    return (
        <div
            onClick={onClose}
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
                    padding: 28,
                    width: 480,
                    maxWidth: "90vw",
                    display: "flex",
                    flexDirection: "column",
                    gap: 20,
                }}
            >
                <h3 id={titleId} style={{ fontSize: 18, fontWeight: 700 }}>
                    {t("common.appConfig")}
                </h3>

                {/* Theme */}
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <label style={{ fontSize: 13, fontWeight: 600, color: "var(--text-dim)" }}>
                        {t("common.theme")}
                    </label>
                    <select
                        value={mode}
                        onChange={(e) => {
                            const val = e.target.value as typeof mode;
                            setMode(val);
                            const updated = { ...configRef.current, theme: val };
                            setCurrentConfig(updated);
                            import("@tauri-apps/api/core").then(({ invoke }) => {
                                invoke("set_app_config", { config: updated }).catch(() => {});
                            });
                        }}
                        style={{ fontSize: 13, padding: "6px 8px" }}
                    >
                        <option value="auto">{t("common.auto")}</option>
                        <option value="light">{t("common.light")}</option>
                        <option value="dark">{t("common.dark")}</option>
                    </select>
                </div>

                {/* Language */}
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <label style={{ fontSize: 13, fontWeight: 600, color: "var(--text-dim)" }}>
                        {t("common.language")}
                    </label>
                    <select
                        value={localStorage.getItem("lang") === "auto" ? "auto" : i18n.language}
                        onChange={(e) => {
                            const val = e.target.value;
                            if (val === "auto") {
                                localStorage.setItem("lang", "auto");
                                const osLang = navigator.language;
                                let detected = "en";
                                if (osLang === "zh-CN" || osLang === "zh") detected = "zh-CN";
                                i18n.changeLanguage(detected);
                            } else {
                                localStorage.setItem("lang", val);
                                i18n.changeLanguage(val);
                            }
                            // Persist language preference to backend config
                            const updated = { ...configRef.current, language: val };
                            setCurrentConfig(updated);
                            import("@tauri-apps/api/core").then(({ invoke }) => {
                                invoke("set_app_config", { config: updated }).catch(() => {});
                            });
                        }}
                        style={{ fontSize: 13, padding: "6px 8px" }}
                    >
                        <option value="auto">{t("common.auto")}</option>
                        <option value="en">English</option>
                        <option value="zh-CN">简体中文 | Chinese (Simplified)</option>
                    </select>
                </div>

                {/* Startup Behavior */}
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <label style={{ fontSize: 13, fontWeight: 600, color: "var(--text-dim)" }}>
                        {t("common.startupBehavior")}
                    </label>
                    <select
                        value={startupBehavior}
                        onChange={(e) => handleStartupBehaviorChange(e.target.value)}
                        style={{ fontSize: 13, padding: "6px 8px" }}
                    >
                        <option value="last">{t("common.startupLastDir")}</option>
                        <option value="default">{t("common.startupDefaultDir")}</option>
                        <option value="none">{t("common.startupNone")}</option>
                    </select>

                    {startupBehavior === "default" && (
                        <div
                            style={{ display: "flex", gap: 8, alignItems: "center", marginTop: 4 }}
                        >
                            <input
                                type="text"
                                value={defaultDir}
                                readOnly
                                placeholder={t("common.noDirectorySelected")}
                                style={{ flex: 1, fontSize: 13 }}
                            />
                            <button
                                onClick={pickDefaultDir}
                                style={{ fontSize: 12, padding: "6px 12px", whiteSpace: "nowrap" }}
                            >
                                {t("common.chooseDirectory")}
                            </button>
                        </div>
                    )}
                </div>

                {/* Monospace Font */}
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <label style={{ fontSize: 13, fontWeight: 600, color: "var(--text-dim)" }}>
                        {t("common.monospaceFont")}
                    </label>
                    <input
                        type="text"
                        value={fontValue}
                        onChange={(e) => handleFontChange(e.target.value)}
                        placeholder="'JetBrains Mono', 'Cascadia Code', 'Consolas', monospace, sans-serif"
                        style={{ fontSize: 13, fontFamily: "var(--font-mono)" }}
                    />
                    <p style={{ fontSize: 11, color: "var(--text-dim)", marginTop: 2 }}>
                        {t("common.fontHelp")}
                    </p>
                </div>

                {/* Close */}
                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 4 }}>
                    <button onClick={onClose} style={{ fontSize: 13, padding: "6px 16px" }}>
                        {t("common.close")}
                    </button>
                </div>
            </div>
        </div>
    );
}
