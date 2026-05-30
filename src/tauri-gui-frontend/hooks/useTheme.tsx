import { createContext, useContext, useEffect, useState, type ReactNode } from "react";

type Theme = "light" | "dark";
type ThemeMode = "auto" | "light" | "dark";

interface ThemeContextValue {
    theme: Theme;
    mode: ThemeMode;
    setMode: (m: ThemeMode) => void;
}

const ThemeContext = createContext<ThemeContextValue>({
    theme: "dark",
    mode: "auto",
    setMode: () => {},
});

const STORAGE_KEY = "instckr_theme";

function systemTheme(): Theme {
    return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

export function ThemeProvider({ children }: { children: ReactNode }) {
    const [mode, setModeState] = useState<ThemeMode>(() => {
        const stored = localStorage.getItem(STORAGE_KEY);
        if (stored === "light" || stored === "dark" || stored === "auto") return stored;
        return "auto";
    });
    const [system, setSystem] = useState<Theme>(systemTheme);

    const setMode = (m: ThemeMode) => {
        localStorage.setItem(STORAGE_KEY, m);
        setModeState(m);
        // Persist to backend config
        import("@tauri-apps/api/core")
            .then(({ invoke }) => {
                invoke("get_app_config")
                    .then((config: any) => {
                        config.theme = m;
                        invoke("set_app_config", { config }).catch(() => {});
                    })
                    .catch(() => {});
            })
            .catch(() => {});
    };

    // Listen for system preference changes
    useEffect(() => {
        const mq = window.matchMedia("(prefers-color-scheme: light)");
        const handler = (e: MediaQueryListEvent) => setSystem(e.matches ? "light" : "dark");
        mq.addEventListener("change", handler);
        return () => mq.removeEventListener("change", handler);
    }, []);

    const theme: Theme = mode === "auto" ? system : mode;

    // Sync data-theme attribute
    useEffect(() => {
        document.documentElement.setAttribute("data-theme", theme);
    }, [theme]);

    return (
        <ThemeContext.Provider value={{ theme, mode, setMode }}>{children}</ThemeContext.Provider>
    );
}

export function useTheme() {
    return useContext(ThemeContext);
}
