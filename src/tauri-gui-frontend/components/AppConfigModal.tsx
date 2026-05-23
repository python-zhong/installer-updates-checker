import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useTheme } from "../hooks/useTheme";

const FONT_STORAGE_KEY = "instckr_font_mono";
const STARTUP_BEHAVIOR_KEY = "instckr_startup_behavior";
const DEFAULT_DIR_KEY = "instckr_default_dir";

function loadFont(): string {
  return localStorage.getItem(FONT_STORAGE_KEY) || "";
}

function applyFont(font: string) {
  document.documentElement.style.setProperty(
    "--font-mono",
    font || "'JetBrains Mono', 'Cascadia Code', 'Cascadia Mono', 'Consolas', monospace, sans-serif",
  );
}

interface Props {
  open: boolean;
  onClose: () => void;
}

export default function AppConfigModal({ open, onClose }: Props) {
  const { t, i18n } = useTranslation();
  const { mode, setMode } = useTheme();
  const [fontValue, setFontValue] = useState(loadFont);
  const [startupBehavior, setStartupBehavior] = useState<string>("last");
  const [defaultDir, setDefaultDir] = useState<string>("");

  useEffect(() => {
    if (open) {
      setFontValue(loadFont());
      setStartupBehavior(localStorage.getItem(STARTUP_BEHAVIOR_KEY) || "last");
      setDefaultDir(localStorage.getItem(DEFAULT_DIR_KEY) || "");
    }
  }, [open]);

  const handleFontChange = (val: string) => {
    const trimmed = val.trim();
    setFontValue(trimmed);
    localStorage.setItem(FONT_STORAGE_KEY, trimmed);
    applyFont(trimmed);
  };

  const handleStartupBehaviorChange = (val: string) => {
    setStartupBehavior(val);
    localStorage.setItem(STARTUP_BEHAVIOR_KEY, val);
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
          await message(
            t("dashboard.invalidDirMsg"),
            { title: t("dashboard.invalidDirTitle"), kind: "error" },
          );
          return;
        }
        setDefaultDir(path);
        localStorage.setItem(DEFAULT_DIR_KEY, path);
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
        <h3 style={{ fontSize: 18, fontWeight: 700 }}>{t("common.appConfig")}</h3>

        {/* Theme */}
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <label style={{ fontSize: 13, fontWeight: 600, color: "var(--text-dim)" }}>
            {t("common.theme")}
          </label>
          <select
            value={mode}
            onChange={(e) => setMode(e.target.value as typeof mode)}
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
            <div style={{ display: "flex", gap: 8, alignItems: "center", marginTop: 4 }}>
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
