import { NavLink, useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { type ReactNode, useEffect, useState, useCallback } from "react";
import AppConfigModal from "./AppConfigModal";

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
    const [appVersion, setAppVersion] = useState("");

    const selectDataDir = useCallback(async () => {
        try {
            const { open, message } = await import("@tauri-apps/plugin-dialog");
            const selected = await open({ directory: true, multiple: false });
            if (selected) {
                const path = selected as string;
                const { invoke } = await import("@tauri-apps/api/core");
                const hasRepo = await invoke<boolean>("check_repo_exists", { path });
                if (!hasRepo) {
                    await message(t("dashboard.invalidDirMsg"), {
                        title: t("dashboard.invalidDirTitle"),
                        kind: "error",
                    });
                    // Close current directory and reset to no-config state
                    import("@tauri-apps/api/core").then(({ invoke }) => {
                        invoke("close_repo").catch(() => {});
                        invoke("set_menu_item_enabled", { id: "close_dir", enabled: false }).catch(
                            () => {},
                        );
                    });
                    navigate("/");
                    return;
                }
                try {
                    await invoke("set_data_dir", { path });
                } catch (e) {
                    await message(String(e), { title: t("common.error"), kind: "error" });
                    import("@tauri-apps/api/core").then(({ invoke }) => {
                        invoke("close_repo").catch(() => {});
                        invoke("set_menu_item_enabled", { id: "close_dir", enabled: false }).catch(
                            () => {},
                        );
                    });
                    navigate("/");
                    return;
                }
                invoke("set_menu_item_enabled", { id: "close_dir", enabled: true }).catch(() => {});
                navigate("/");
            }
        } catch {
            // not in Tauri environment
        }
    }, [t, navigate]);

    const closeDir = useCallback(() => {
        import("@tauri-apps/api/core").then(({ invoke }) => {
            invoke("set_menu_item_enabled", { id: "close_dir", enabled: false }).catch(() => {});
            invoke("close_repo").catch(() => {});
        });
        navigate("/");
    }, [navigate]);

    // On app start: try to restore directory from persisted config
    useEffect(() => {
        import("@tauri-apps/api/core").then(async ({ invoke }) => {
            const config = await invoke<Record<string, unknown>>("get_app_config");
            const behavior = config.startup_behavior as string;
            const candidate =
                behavior === "default"
                    ? (config.default_dir as string | null)
                    : behavior === "last"
                      ? (config.last_dir as string | null)
                      : null;
            if (candidate) {
                const valid = await invoke<boolean>("check_repo_exists", { path: candidate }).catch(
                    () => false,
                );
                if (valid) {
                    await invoke("set_data_dir", { path: candidate }).catch(() => {});
                    invoke("set_menu_item_enabled", { id: "close_dir", enabled: true }).catch(
                        () => {},
                    );
                }
            }
            // Apply persisted theme/language/font from config
            // Note: we only persist the raw mode string ("auto"|"light"|"dark") to
            // localStorage here; ThemeProvider (which already initialized from
            // localStorage at render time) is the single source of truth for
            // resolving "auto" → actual system theme and setting data-theme.
            // Setting data-theme directly here would override ThemeProvider's
            // resolution and can leave data-theme="auto" (invalid CSS) on startup.
            if (config.theme) {
                localStorage.setItem("instckr_theme", config.theme as string);
            }
            if (config.font_mono) {
                localStorage.setItem("instckr_font_mono", config.font_mono as string);
            }
        });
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
                listen("about", async () => {
                    try {
                        const { invoke } = await import("@tauri-apps/api/core");
                        setAppVersion(await invoke<string>("get_app_version"));
                    } catch {
                        setAppVersion("0.0.1");
                    }
                    setAboutOpen(true);
                }),
                listen("dir-error", (event) => {
                    const payload = event.payload as { msg: string };
                    import("@tauri-apps/plugin-dialog").then(({ message }) => {
                        message(payload.msg, { title: t("common.error"), kind: "error" }).catch(
                            () => {},
                        );
                    });
                }),
                listen("dir-changed", async () => {
                    const { invoke } = await import("@tauri-apps/api/core");
                    const dir = await invoke<string>("get_data_dir");
                    if (dir) {
                        invoke("set_menu_item_enabled", { id: "close_dir", enabled: true }).catch(
                            () => {},
                        );
                    } else {
                        invoke("set_menu_item_enabled", { id: "close_dir", enabled: false }).catch(
                            () => {},
                        );
                    }
                    window.dispatchEvent(new Event("instckr-dir-changed"));
                }),
            ]).then((results) => {
                if (cancelled) {
                    results.forEach((fn) => fn());
                    return;
                }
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
                    select_dir: t("menu.selectDir"),
                    close_dir: t("menu.closeDir"),
                    "config-app": t("menu.config"),
                    quit: t("menu.quit"),
                    "help-menu": t("menu.help"),
                    about: t("menu.about"),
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

            <main
                style={{
                    flex: 1,
                    padding: 16,
                    overflow: "hidden",
                    display: "flex",
                    flexDirection: "column",
                }}
            >
                {children}
            </main>

            {aboutOpen && (
                <div
                    onClick={() => setAboutOpen(false)}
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
                            width: 400,
                            maxWidth: "90vw",
                            display: "flex",
                            flexDirection: "column",
                            gap: 12,
                        }}
                    >
                        <h3 style={{ fontSize: 18, fontWeight: 700 }}>Installer Updates Checker</h3>
                        <p style={{ fontSize: 14, color: "var(--text-dim)", lineHeight: 1.5 }}>
                            {t("about.description")}
                        </p>
                        <div
                            style={{
                                fontSize: 13,
                                color: "var(--text-dim)",
                                display: "flex",
                                gap: 4,
                            }}
                        >
                            <span>{t("about.version")}:</span>
                            <span style={{ fontFamily: "var(--font-mono)" }}>{appVersion}</span>
                        </div>
                        <div
                            style={{
                                display: "flex",
                                gap: 8,
                                justifyContent: "flex-end",
                                marginTop: 4,
                            }}
                        >
                            <button
                                onClick={() => setAboutOpen(false)}
                                style={{ fontSize: 13, padding: "6px 16px" }}
                            >
                                {t("common.close")}
                            </button>
                        </div>
                    </div>
                </div>
            )}
        </div>
    );
}
