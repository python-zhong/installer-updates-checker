import { NavLink, useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { type ReactNode, useEffect, useState, useCallback } from "react";
import AppConfigModal from "./AppConfigModal";

const STARTUP_BEHAVIOR_KEY = "instckr_startup_behavior";
const LAST_DIR_KEY = "instckr_last_dir";
const DEFAULT_DIR_KEY = "instckr_default_dir";
const CURRENT_DIR_KEY = "instckr_current_dir";

const navItems = [
  { to: "/", labelKey: "nav.dashboard" },
  { to: "/manage", labelKey: "nav.manage" },
  { to: "/selector", labelKey: "nav.selector" },
] as const;

export default function Layout({ children }: { children: ReactNode }) {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const [configOpen, setConfigOpen] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);

  const selectDataDir = useCallback(async () => {
    try {
      const { open, message } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ directory: true, multiple: false });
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
        await invoke("set_data_dir", { path });
        localStorage.setItem(LAST_DIR_KEY, path);
        localStorage.setItem(CURRENT_DIR_KEY, path);
        invoke("set_menu_item_enabled", { id: "close_dir", enabled: true }).catch(() => {});
        window.dispatchEvent(new Event("instckr-dir-changed"));
        navigate("/");
      }
    } catch {
      // not in Tauri environment
    }
  }, [t, navigate]);

  const closeDir = useCallback(() => {
    localStorage.removeItem(CURRENT_DIR_KEY);
    import("@tauri-apps/api/core").then(({ invoke }) =>
      invoke("set_menu_item_enabled", { id: "close_dir", enabled: false }).catch(() => {}),
    );
    window.dispatchEvent(new Event("instckr-dir-changed"));
    navigate("/");
  }, [navigate]);

  // On app start: clear current dir, then populate from behavior
  useEffect(() => {
    localStorage.removeItem(CURRENT_DIR_KEY);

    const behavior = localStorage.getItem(STARTUP_BEHAVIOR_KEY) || "last";
    let hasDir = false;
    if (behavior === "last") {
      const lastDir = localStorage.getItem(LAST_DIR_KEY);
      if (lastDir) { localStorage.setItem(CURRENT_DIR_KEY, lastDir); hasDir = true; }
    } else if (behavior === "default") {
      const defaultDir = localStorage.getItem(DEFAULT_DIR_KEY);
      if (defaultDir) { localStorage.setItem(CURRENT_DIR_KEY, defaultDir); hasDir = true; }
    }
    // "none" → leave CURRENT_DIR_KEY cleared

    if (hasDir) {
      import("@tauri-apps/api/core").then(({ invoke }) =>
        invoke("set_menu_item_enabled", { id: "close_dir", enabled: true }).catch(() => {}),
      );
    }
  }, []);

  // Listen for menu events from the native OS menu
  useEffect(() => {
    let cancelled = false;
    const unlisteners: (() => void)[] = [];
    import("@tauri-apps/api/event").then(({ listen }) => {
      if (cancelled) return;
      Promise.all([
        listen("select_dir", () => selectDataDir()),
        listen("close_dir", () => closeDir()),
        listen("config-app", () => setConfigOpen(true)),
        listen("about", () => setAboutOpen(true)),
      ]).then((results) => {
        if (cancelled) { results.forEach((fn) => fn()); return; }
        unlisteners.push(...results);
      });
    });
    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, [selectDataDir, closeDir]);

  // Sync menu labels when language changes (menu already created in .setup)
  useEffect(() => {
    import("@tauri-apps/api/core").then(async ({ invoke }) => {
      await invoke("init_menu").catch(() => {});
      invoke("set_menu_labels", {
        labels: {
          "file-menu": t("menu.file"),
          "select_dir": t("menu.selectDir"),
          "close_dir": t("menu.closeDir"),
          "config-app": t("menu.config"),
          "help-menu": t("menu.help"),
          "about": t("menu.about"),
        },
      }).catch(() => {});
    });
  }, [i18n.language, t]);

  useEffect(() => {
    const stored = localStorage.getItem("instckr_font_mono");
    if (stored) {
      document.documentElement.style.setProperty("--font-mono", stored);
    }
  }, []);

  return (
    <div style={{ display: "flex", minHeight: "100vh", width: "100%" }}>
      <nav
        style={{
          width: 220,
          height: "100vh",
          position: "sticky",
          top: 0,
          flexShrink: 0,
          background: "var(--sidebar)",
          padding: "24px 16px",
          display: "flex",
          flexDirection: "column",
          borderRight: "1px solid var(--surface)",
        }}
      >
        <h1
          style={{
            fontSize: 16,
            fontWeight: 700,
            color: "var(--accent)",
            marginBottom: 32,
            letterSpacing: "0.02em",
          }}
        >
          Installer Updates Checker
        </h1>

        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          {navItems.map(({ to, labelKey }) => (
            <NavLink
              key={to}
              to={to}
              end={to === "/"}
              style={({ isActive }) => ({
                padding: "10px 12px",
                borderRadius: 8,
                color: isActive ? "var(--accent)" : "var(--text-dim)",
                background: isActive ? "var(--surface)" : "transparent",
                textDecoration: "none",
                fontSize: 14,
                fontWeight: isActive ? 600 : 400,
                transition: "all 0.15s",
              })}
            >
              {t(labelKey)}
            </NavLink>
          ))}
        </div>

      </nav>

      <AppConfigModal open={configOpen} onClose={() => setConfigOpen(false)} />

      <main style={{ flex: 1, padding: 16, overflow: "hidden", display: "flex", flexDirection: "column" }}>
        {children}
      </main>

      {aboutOpen && (
        <div
          onClick={() => setAboutOpen(false)}
          style={{
            position: "fixed", inset: 0, background: "rgba(0,0,0,0.5)",
            display: "flex", alignItems: "center", justifyContent: "center", zIndex: 1000,
          }}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            style={{
              background: "var(--bg)", border: "1px solid var(--surface)",
              borderRadius: 12, padding: 28, width: 400, maxWidth: "90vw",
              display: "flex", flexDirection: "column", gap: 12,
            }}
          >
            <h3 style={{ fontSize: 18, fontWeight: 700 }}>Installer Updates Checker</h3>
            <p style={{ fontSize: 14, color: "var(--text-dim)", lineHeight: 1.5 }}>
              {t("about.description")}
            </p>
            <div style={{ fontSize: 13, color: "var(--text-dim)", display: "flex", gap: 4 }}>
              <span>{t("about.version")}:</span>
              <span style={{ fontFamily: "var(--font-mono)" }}>0.0.1</span>
            </div>
            <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 4 }}>
              <button onClick={() => setAboutOpen(false)} style={{ fontSize: 13, padding: "6px 16px" }}>
                {t("common.close")}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
