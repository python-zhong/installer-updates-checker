import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./en.json";
import zhCn from "./zh-cn.json";

const savedLang = localStorage.getItem("lang");
// Migrate old "zh" key to "zh-CN"
const initialLang = savedLang === "zh" ? "zh-CN" : savedLang;

function detectLang(): string {
    const lang = navigator.language;
    if (lang === "zh-CN" || lang === "zh") return "zh-CN";
    return "en";
}

i18n.use(initReactI18next).init({
    resources: { en: { translation: en }, "zh-CN": { translation: zhCn } },
    lng: initialLang && initialLang !== "auto" ? initialLang : detectLang(),
    fallbackLng: "en",
    interpolation: { escapeValue: false },
});

// Sync initial language to backend config (fire-and-forget)
import("@tauri-apps/api/core").then(async ({ invoke }) => {
    try {
        const config = await invoke<Record<string, unknown>>("get_app_config");
        invoke("set_app_config", { config: { ...config, language: i18n.language } }).catch(
            () => {},
        );
    } catch {
        // not in Tauri environment
    }
});

i18n.on("languageChanged", (lng) => {
    if (localStorage.getItem("lang") !== "auto") {
        localStorage.setItem("lang", lng);
    }
    document.documentElement.lang = lng;
});

export default i18n;
