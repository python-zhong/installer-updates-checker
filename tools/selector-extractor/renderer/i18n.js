// ─── Simple i18n Module ──────────────────────────────────────────────────────
// Languages are inline so there's no async loading delay.

const LANGUAGES = {
  zh: (() => {
    /* eslint-disable */
    // zh.json inlined
    const data = {
      "app.title": "Selector Extractor",

      "toolbar.url.placeholder": "输入 URL（不含 JS 渲染）…",
      "toolbar.fetch": "获取",
      "toolbar.file": "打开本地文件",
      "toolbar.status.ready": "就绪",
      "toolbar.search.placeholder": "搜索标签 / 属性 / 文本…",
      "toolbar.advanced": "高级",
      "toolbar.headers.label": "自定义请求头:",
      "toolbar.headers.placeholder": "Name: Value, 每行一个，如 User-Agent: MyAgent/1.0",
      "toolbar.noBrowserUA.label": "不发送浏览器 User-Agent（no-browser-ua）",

      "info.selected": "选中元素",
      "info.selector": "CSS 选择器",
      "info.selector.placeholder": "点击源码视图中的标签…",
      "info.copy": "复制",
      "info.copied": "已复制!",
      "info.tag": "标签名",
      "info.text": "inner text（scraper 将看到的）",
      "info.html": "element HTML（设 entire-tag=true 时）",
      "info.depth": "路径长度",
      "info.hints": "用法",
      "info.hint1": "点击源码视图中的 <code>&lt;tag&gt;</code> 来选择元素",
      "info.hint2": "选择器与 Rust <code>scraper</code> crate 兼容",
      "info.hint3": "青色 = 标签名，紫色 = 属性名，绿色 = 属性值",
      "info.hint4": "建议优先用 <code>#id</code> 或 <code>.class</code>，避免长 <code>:nth-child</code> 链",
      "info.hint5": "用 <kbd>Ctrl+Z</kbd> 回退到父级选择器",
      "info.hint6": "显示的是原始 HTML 源码，不含 JS 渲染",

      "status.loaded": "已加载 — 点击标签来选择",
      "status.selected": "选中 <{tag}>",
      "status.fetching": "正在获取 {url} …",
      "status.error": "错误: {error}",
      "status.opened": "已打开 {path}",

      "selector.comment.full": "/* full: {sel} */"
    };
    return data;
  })(),

  en: (() => {
    const data = {
      "app.title": "Selector Extractor",

      "toolbar.url.placeholder": "Enter URL (no JS rendering)…",
      "toolbar.fetch": "Fetch",
      "toolbar.file": "Open Local File",
      "toolbar.status.ready": "Ready",
      "toolbar.search.placeholder": "Search tag / attr / text…",
      "toolbar.advanced": "Advanced",
      "toolbar.headers.label": "Custom Headers:",
      "toolbar.headers.placeholder": "One per line, e.g. User-Agent: MyAgent/1.0",
      "toolbar.noBrowserUA.label": "Omit browser User-Agent (no-browser-ua)",

      "info.selected": "Selected Element",
      "info.selector": "CSS Selector",
      "info.selector.placeholder": "Click an element in source view…",
      "info.copy": "Copy",
      "info.copied": "Copied!",
      "info.tag": "Tag",
      "info.text": "inner text (what scraper sees)",
      "info.html": "element HTML (for entire-tag=true)",
      "info.depth": "Path Depth",
      "info.hints": "Usage",
      "info.hint1": "Click a <code>&lt;tag&gt;</code> in the source view to select it",
      "info.hint2": "Selectors are compatible with Rust <code>scraper</code> crate",
      "info.hint3": "Cyan = tag name, purple = attribute name, green = attribute value",
      "info.hint4": "Prefer <code>#id</code> or <code>.class</code> over long <code>:nth-child</code> chains",
      "info.hint5": "Use <kbd>Ctrl+Z</kbd> to go back to parent element",
      "info.hint6": "Displays raw HTML source, no JS rendering",

      "status.loaded": "Loaded — click a tag to select",
      "status.selected": "Selected <{tag}>",
      "status.fetching": "Fetching {url} …",
      "status.error": "Error: {error}",
      "status.opened": "Opened {path}",

      "selector.comment.full": "/* full: {sel} */"
    };
    return data;
  })(),
};

const FALLBACK_LANG = "en";
const STORAGE_KEY = "selector-extractor-lang";

// ─── Current language ───────────────────────────────────────────────────────
let currentLang = localStorage.getItem(STORAGE_KEY) || "zh";
if (!LANGUAGES[currentLang]) currentLang = FALLBACK_LANG;

function setLanguage(lang) {
  if (!LANGUAGES[lang]) lang = FALLBACK_LANG;
  currentLang = lang;
  localStorage.setItem(STORAGE_KEY, lang);
  document.documentElement.lang = lang === "zh" ? "zh-CN" : "en";
  applyI18n();
  document.dispatchEvent(new CustomEvent("langchange", { detail: lang }));
  // Sync native menu language
  if (window.api && window.api.setLanguage) {
    window.api.setLanguage(lang);
  }
}

function getLanguage() {
  return currentLang;
}

// ─── Translation function ───────────────────────────────────────────────────
function t(key, params) {
  const dict = LANGUAGES[currentLang] || LANGUAGES[FALLBACK_LANG];
  let val = dict[key];
  if (val === undefined) {
    // fallback
    val = LANGUAGES[FALLBACK_LANG][key];
  }
  if (val === undefined) return `[${key}]`;
  if (!params) return val;
  return val.replace(/\{(\w+)\}/g, (_, k) => params[k] !== undefined ? params[k] : `{${k}}`);
}

// ─── Apply to static DOM elements ───────────────────────────────────────────
function applyI18n() {
  document.querySelectorAll("[data-i18n]").forEach((el) => {
    const key = el.getAttribute("data-i18n");
    if ((el.tagName === "INPUT" || el.tagName === "TEXTAREA") && el.hasAttribute("placeholder")) {
      el.placeholder = t(key);
    } else {
      el.innerHTML = t(key);
    }
  });
  document.title = t("app.title");
}

// ─── Init ───────────────────────────────────────────────────────────────────
document.documentElement.lang = currentLang === "zh" ? "zh-CN" : "en";
document.addEventListener("DOMContentLoaded", () => {
  applyI18n();
  // Sync initial menu language with UI
  if (window.api && window.api.setLanguage) {
    window.api.setLanguage(currentLang);
  }
});
