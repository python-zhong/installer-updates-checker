// ─── HTML sanitization ────────────────────────────────────────────────────────
function sanitizeHTML(raw) {
  const doc = new DOMParser().parseFromString(raw, "text/html");

  // Remove elements that load external content or pose a security risk.
  // <script> tags are safe — innerHTML does not execute them per HTML spec.
  doc.querySelectorAll("iframe, object, embed, applet").forEach((el) => el.remove());

  // Walk all elements, strip dangerous attributes
  const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_ELEMENT);
  while (walker.nextNode()) {
    const el = walker.currentNode;
    for (const attr of el.getAttributeNames()) {
      if (/^on\w+$/i.test(attr)) {
        el.removeAttribute(attr);
      }
    }
    for (const attr of ["href", "src", "action", "formaction", "xlink:href"]) {
      const val = el.getAttribute(attr);
      if (val && /^\s*j\s*a\s*v\s*a\s*s\s*c\s*r\s*i\s*p\s*t\s*:/i.test(val)) {
        el.setAttribute(attr, "#blocked");
      }
    }
  }

  return doc;
}

// ─── Syntax-Highlighted Source View ──────────────────────────────────────────
// Build a clickable, syntax-highlighted HTML source tree from a DOM document.
// Each element gets a unique id (src-0, src-1, …) so clicks can map back to nodes.

let nodeCounter = 0;
const SRC_ATTR = "data-src-id";

function esc(text) {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function buildSourceHTML(doc) {
  nodeCounter = 0;
  const parts = [];
  emitNode(doc.body || doc.documentElement, parts, 0);
  return parts.join("");
}

function emitAttributes(el) {
  const attrs = el.getAttributeNames().filter((a) => a !== SRC_ATTR);
  if (attrs.length === 0) return "";
  return (
    " " +
    attrs
      .map((a) => {
        const v = el.getAttribute(a);
        return `<span class="sa">${esc(a)}</span>=<span class="sv">"${esc(v)}"</span>`;
      })
      .join(" ")
  );
}

function emitNode(node, out, depth) {
  if (node.nodeType === Node.TEXT_NODE) {
    const text = node.textContent.trim();
    if (text) {
      out.push(`<span class="st">${esc(text)}</span>`);
    }
    return;
  }

  if (node.nodeType !== Node.ELEMENT_NODE) return;

  const el = node;
  const tag = el.tagName.toLowerCase();
  const id = nodeCounter++;
  el.setAttribute(SRC_ATTR, id);

  const selfClosing = [
    "br", "hr", "img", "input", "meta", "link", "area",
    "base", "col", "embed", "source", "track", "wbr",
  ];

  const indent = "  ".repeat(depth);
  const isVoid = selfClosing.includes(tag) || !el.children.length && !el.textContent.trim();

  // Opening tag
  out.push(`\n${indent}<span class="src-el" data-src-id="${id}">`);
  out.push(`<span class="stg">&lt;</span><span class="stn">${esc(tag)}</span>`);
  out.push(emitAttributes(el));

  if (isVoid) {
    out.push(`<span class="stg">&gt;</span>`);
    out.push(`</span>`);
    return;
  }

  out.push(`<span class="stg">&gt;</span>`);

  // Children
  let child = el.firstChild;
  let hasElementChild = false;
  while (child) {
    if (child.nodeType === Node.ELEMENT_NODE) {
      hasElementChild = true;
      emitNode(child, out, depth + 1);
    } else if (child.nodeType === Node.TEXT_NODE) {
      const text = child.textContent.trim();
      if (text) {
        out.push(`<span class="st">${esc(text)}</span>`);
      }
    }
    child = child.nextSibling;
  }

  // Closing tag
  if (hasElementChild) {
    out.push(`\n${indent}`);
  }
  out.push(`<span class="stg">&lt;/</span><span class="stn">${esc(tag)}</span><span class="stg">&gt;</span>`);
  out.push(`</span>`);
}

// ─── Selector Generation ────────────────────────────────────────────────────
function escapeCSS(str) {
  return CSS.escape(str);
}

function nthChildIndex(el) {
  let count = 0;
  let child = el.parentNode.firstElementChild;
  while (child) {
    count++;
    if (child === el) return count;
    child = child.nextElementSibling;
  }
  return 1;
}

function tagSegment(el) {
  const tag = el.tagName.toLowerCase();
  let seg = tag;

  if (el.id) {
    return "#" + escapeCSS(el.id);
  }

  const classNames = [];
  for (const cls of el.classList) {
    if (cls.length <= 1) continue;
    if (/^\d/.test(cls)) continue;
    classNames.push(cls);
  }

  if (classNames.length > 0) {
    classNames.sort((a, b) => b.length - a.length);
    seg += "." + classNames.slice(0, 2).map((c) => escapeCSS(c)).join(".");
  }

  const parent = el.parentNode;
  if (parent) {
    const siblings = Array.from(parent.children).filter(
      (s) => s.tagName === el.tagName
    );
    if (siblings.length > 1) {
      seg += ":nth-child(" + nthChildIndex(el) + ")";
    }
  }

  return seg;
}

function buildFullSelector(el) {
  const parts = [];
  let current = el;
  while (current && current !== document.body.parentNode) {
    if (current === document.body) {
      parts.push("body");
      break;
    }
    if (current.id) {
      parts.push("#" + escapeCSS(current.id));
      break;
    }
    parts.push(tagSegment(current));
    current = current.parentElement;
  }
  return parts.reverse().join(" > ");
}

function buildShortSelector(el) {
  const path = [];
  let cur = el;
  while (cur && cur !== document.body.parentNode && cur !== document.body) {
    path.unshift(cur);
    cur = cur.parentElement;
  }

  for (let start = 0; start < path.length; start++) {
    const candidate = path.slice(start);
    const selector = candidate.map((c) => tagSegment(c)).join(" > ");
    const matches = document.querySelectorAll(selector);
    if (matches.length === 1 && matches[0] === el) {
      return selector;
    }
  }

  return path.map((c) => tagSegment(c)).join(" > ");
}

// ─── App State ──────────────────────────────────────────────────────────────
let liveDoc = null;        // the parsed DOM tree (for selector generation)
let selectedNode = null;
let selectHistory = [];

const previewContent = document.getElementById("preview-content");
const selectorOut = document.getElementById("selector-output");
const tagOut = document.getElementById("tag-output");
const textOut = document.getElementById("text-output");
const htmlOut = document.getElementById("html-output");
const depthOut = document.getElementById("depth-output");
const copyBtn = document.getElementById("copy-btn");
const statusEl = document.getElementById("status");
const searchPrevBtn = document.getElementById("search-prev-btn");
const searchNextBtn = document.getElementById("search-next-btn");
const searchCloseBtn = document.getElementById("search-close-btn");

// ─── Render Source View ─────────────────────────────────────────────────────
function renderSourceView(rawHTML) {
  liveDoc = sanitizeHTML(rawHTML);
  selectedNode = null;
  selectHistory = [];
  clearInfo();
  previewContent.innerHTML = buildSourceHTML(liveDoc);
  statusEl.textContent = t("status.loaded");
}

function clearInfo() {
  selectorOut.value = "";
  tagOut.value = "";
  textOut.value = "";
  htmlOut.value = "";
  depthOut.value = "";
  copyBtn.disabled = true;
}

// ─── Element Selection ──────────────────────────────────────────────────────
function getDOMNode(srcId) {
  if (!liveDoc) return null;
  return liveDoc.querySelector(`[${SRC_ATTR}="${srcId}"]`);
}

function selectSourceElement(srcEl) {
  // Clear previous highlight
  document.querySelectorAll(".src-el.selected").forEach((el) => el.classList.remove("selected"));

  srcEl.classList.add("selected");

  const srcId = srcEl.getAttribute(SRC_ATTR);
  const domNode = getDOMNode(srcId);
  if (!domNode) {
    clearInfo();
    return;
  }

  selectedNode = domNode;
  selectHistory.push(domNode);

  const fullSel = buildFullSelector(domNode);
  const shortSel = buildShortSelector(domNode);
  const tagName = domNode.tagName.toLowerCase();
  selectorOut.value =
    shortSel !== fullSel
      ? shortSel + "\n" + t("selector.comment.full", { sel: fullSel })
      : fullSel;
  tagOut.value = tagName;
  textOut.value = domNode.textContent.trim().slice(0, 500);
  htmlOut.value = domNode.outerHTML.slice(0, 2000);

  let d = 0;
  let cur = domNode;
  while (cur && cur !== liveDoc.body && cur !== liveDoc.documentElement) {
    d++;
    cur = cur.parentElement;
  }
  depthOut.value = d;

  copyBtn.disabled = false;
  statusEl.textContent = t("status.selected", { tag: tagName });
}

// ─── Event Listeners ────────────────────────────────────────────────────────

// Click on source element
previewContent.addEventListener("click", (e) => {
  const srcEl = e.target.closest(".src-el");
  if (!srcEl) return;
  e.stopPropagation();
  selectSourceElement(srcEl);
});

// Hover highlight
previewContent.addEventListener("mouseover", (e) => {
  const srcEl = e.target.closest(".src-el");
  document.querySelectorAll(".src-el.hover").forEach((el) => el.classList.remove("hover"));
  if (srcEl) srcEl.classList.add("hover");
});

previewContent.addEventListener("mouseout", () => {
  document.querySelectorAll(".src-el.hover").forEach((el) => el.classList.remove("hover"));
});

// Ctrl+Z to go back to parent
document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key === "z" && selectHistory.length > 1) {
    e.preventDefault();
    selectHistory.pop();
    const prev = selectHistory[selectHistory.length - 1];
    if (prev) {
      selectedNode = prev;
      const srcEl = document.querySelector(`[${SRC_ATTR}="${prev.getAttribute(SRC_ATTR)}"]`);
      if (srcEl) {
        document.querySelectorAll(".src-el.selected").forEach((el) => el.classList.remove("selected"));
        srcEl.classList.add("selected");
      }
      showElementInfo(prev);
    } else {
      selectedNode = null;
      clearInfo();
    }
    return;
  }

  if ((e.ctrlKey || e.metaKey) && e.key === "f") {
    e.preventDefault();
    searchInput.focus();
    searchInput.select();
  }
});

function showElementInfo(el) {
  const tagName = el.tagName.toLowerCase();
  const fullSel = buildFullSelector(el);
  const shortSel = buildShortSelector(el);
  selectorOut.value =
    shortSel !== fullSel
      ? shortSel + "\n" + t("selector.comment.full", { sel: fullSel })
      : fullSel;
  tagOut.value = tagName;
  textOut.value = el.textContent.trim().slice(0, 500);
  htmlOut.value = el.outerHTML.slice(0, 2000);
  let d = 0;
  let cur = el;
  while (cur && cur !== liveDoc.body && cur !== liveDoc.documentElement) {
    d++;
    cur = cur.parentElement;
  }
  depthOut.value = d;
  copyBtn.disabled = false;
  statusEl.textContent = t("status.selected", { tag: tagName });
}

// Copy button
copyBtn.addEventListener("click", () => {
  let text = selectorOut.value;
  text = text.replace(/\s*\/\*.*\*\/\s*$/, "").trim();
  navigator.clipboard.writeText(text).then(() => {
    const orig = copyBtn.textContent;
    copyBtn.textContent = t("info.copied");
    setTimeout(() => (copyBtn.textContent = orig), 1200);
  });
});

// ─── URL Fetch ──────────────────────────────────────────────────────────────
document.getElementById("fetch-btn").addEventListener("click", async () => {
  const url = document.getElementById("url-input").value.trim();
  if (!url) return;

  // Parse custom headers from the advanced textarea (one per line, "Name: Value").
  let headers;
  const raw = document.getElementById("headers-input").value.trim();
  if (raw) {
    headers = {};
    for (const line of raw.split("\n")) {
      const idx = line.indexOf(":");
      if (idx > 0) {
        const k = line.slice(0, idx).trim();
        const v = line.slice(idx + 1).trim();
        if (k) headers[k] = v;
      }
    }
    if (Object.keys(headers).length === 0) headers = undefined;
  }
  const noBrowserUA = document.getElementById("no-browser-ua-checkbox").checked;
  statusEl.textContent = t("status.fetching", { url });
  const result = await window.api.fetchURL(url, headers, noBrowserUA);
  if (!result.ok) {
    statusEl.textContent = t("status.error", { error: result.error });
    if (result.body) {
      // Render the error page body but keep the error status.
      hasContent = true;
      clearSearch();
      liveDoc = sanitizeHTML(result.body);
      selectedNode = null;
      selectHistory = [];
      clearInfo();
      previewContent.innerHTML = buildSourceHTML(liveDoc);
    }
    return;
  }

  renderSourceView(result.html);
});

document.getElementById("url-input").addEventListener("keydown", (e) => {
  if (e.key === "Enter") document.getElementById("fetch-btn").click();
});

// ─── File Open ──────────────────────────────────────────────────────────────
document.getElementById("file-btn").addEventListener("click", async () => {
  const result = await window.api.openFile();
  if (!result) return;

  renderSourceView(result.html);
  document.getElementById("url-input").value = result.path;
  statusEl.textContent = t("status.opened", { path: result.path });
});

// ─── Language Switch ─────────────────────────────────────────────────────
let hasContent = false;

document.getElementById("lang-btn").addEventListener("click", () => {
  const next = getLanguage() === "zh" ? "en" : "zh";
  setLanguage(next);
});

// When language changes, refresh the source view to re-translate comments,
// and restore the appropriate status message.
document.addEventListener("langchange", () => {
  const statusKey = hasContent ? "status.loaded" : "toolbar.status.ready";
  statusEl.textContent = t(statusKey);
});

// Override renderSourceView to track content state
const origRender = renderSourceView;
renderSourceView = function (rawHTML) {
  hasContent = true;
  clearSearch();
  origRender(rawHTML);
};

// ─── Search ─────────────────────────────────────────────────────────────────
// Full include case-insensitive live search across tag names, attributes,
// and text content. Clears previous highlights on each search.

const searchInput = document.getElementById("search-input");
const searchCount = document.getElementById("search-count");

let searchMatches = [];
let searchFocusIdx = -1;

function clearSearch() {
  searchInput.value = "";
  searchCount.textContent = "";
  searchMatches = [];
  searchFocusIdx = -1;
  document.querySelectorAll(".src-el.search-match, .src-el.search-focus")
    .forEach((el) => el.classList.remove("search-match", "search-focus"));
  document.querySelectorAll(".search-hit")
    .forEach((el) => el.classList.remove("search-hit"));
}

function highlightSearchHits(srcEl, query) {
  const q = query.toLowerCase();
  const targets = srcEl.querySelectorAll(
    ":scope > .stn, :scope > .sa, :scope > .sv, :scope > .st"
  );
  for (const span of targets) {
    if (span.textContent.toLowerCase().includes(q)) {
      span.classList.add("search-hit");
    }
  }
}

function runSearch(query) {
  // Clear previous highlights completely
  document.querySelectorAll(".src-el.search-match, .src-el.search-focus")
    .forEach((el) => el.classList.remove("search-match", "search-focus"));
  document.querySelectorAll(".search-hit")
    .forEach((el) => el.classList.remove("search-hit"));

  if (!query.trim() || !liveDoc) {
    searchCount.textContent = "";
    searchMatches = [];
    searchFocusIdx = -1;
    return;
  }

  const q = query.trim();
  const srcEls = document.querySelectorAll(".src-el");
  searchMatches = [];
  searchFocusIdx = -1;

  for (const srcEl of srcEls) {
    // Only search direct token spans — skip nested child elements
    const tokens = srcEl.querySelectorAll(
      ":scope > .stn, :scope > .sa, :scope > .sv, :scope > .st"
    );
    const directText = Array.from(tokens).map((s) => s.textContent).join("");
    if (directText.toLowerCase().includes(q)) {
      searchMatches.push(srcEl);
      srcEl.classList.add("search-match");
      highlightSearchHits(srcEl, q);
    }
  }

  if (searchMatches.length > 0) {
    searchFocusIdx = 0;
    searchMatches[0].classList.add("search-focus");
    searchMatches[0].scrollIntoView({ block: "nearest" });
    searchCount.textContent = `1/${searchMatches.length}`;
  } else {
    searchCount.textContent = "0";
  }
}

function focusSearchMatch(delta) {
  if (searchMatches.length === 0) return;
  // Remove focus from current
  if (searchFocusIdx >= 0) {
    searchMatches[searchFocusIdx].classList.remove("search-focus");
  }
  searchFocusIdx = (searchFocusIdx + delta + searchMatches.length) % searchMatches.length;
  searchMatches[searchFocusIdx].classList.add("search-focus");
  searchMatches[searchFocusIdx].scrollIntoView({ block: "nearest" });
  searchCount.textContent = `${searchFocusIdx + 1}/${searchMatches.length}`;
}

searchInput.addEventListener("input", () => runSearch(searchInput.value));

searchInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    if (e.shiftKey) {
      focusSearchMatch(-1);
    } else {
      focusSearchMatch(1);
    }
  }
  if (e.key === "Escape") {
    searchInput.blur();
    clearSearch();
  }
});

searchPrevBtn.addEventListener("click", () => focusSearchMatch(-1));
searchNextBtn.addEventListener("click", () => focusSearchMatch(1));
searchCloseBtn.addEventListener("click", () => {
  clearSearch();
  searchInput.blur();
});

// ─── Splitter — adjustable info panel width ───────────────────────────────
const splitter = document.getElementById("splitter");
const infoPanel = document.getElementById("info-panel");
const STORAGE_WIDTH_KEY = "selector-extractor-info-width";

const savedWidth = localStorage.getItem(STORAGE_WIDTH_KEY);
if (savedWidth) {
  infoPanel.style.setProperty("--info-width", savedWidth + "px");
}

let dragging = false;

splitter.addEventListener("mousedown", (e) => {
  dragging = true;
  splitter.classList.add("active");
  document.body.style.cursor = "col-resize";
  document.body.style.userSelect = "none";
  e.preventDefault();
});

document.addEventListener("mousemove", (e) => {
  if (!dragging) return;
  const containerRect = document.getElementById("main").getBoundingClientRect();
  let width = containerRect.right - e.clientX;
  width = Math.max(240, Math.min(700, width));
  infoPanel.style.setProperty("--info-width", width + "px");
});

document.addEventListener("mouseup", () => {
  if (!dragging) return;
  dragging = false;
  splitter.classList.remove("active");
  document.body.style.cursor = "";
  document.body.style.userSelect = "";
  const w = infoPanel.getBoundingClientRect().width;
  localStorage.setItem(STORAGE_WIDTH_KEY, Math.round(w));
});

// ─── Menu Event Listeners ────────────────────────────────────────────────
window.api.onMenuOpenFile(() => document.getElementById("file-btn").click());
window.api.onMenuFind(() => {
  searchInput.focus();
  searchInput.select();
});
