import { useEffect, useRef, useCallback } from "react";

/* ── Helpers ── */

const SRC_ATTR = "data-src-id";

let nodeCounter = 0;

function esc(text: string) {
    return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function sanitizeHTML(raw: string): Document {
    const doc = new DOMParser().parseFromString(raw, "text/html");
    doc.querySelectorAll("iframe, object, embed, applet").forEach((el) => el.remove());
    const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_ELEMENT);
    while (walker.nextNode()) {
        const el = walker.currentNode as Element;
        for (const attr of el.getAttributeNames()) {
            if (/^on\w+$/i.test(attr)) el.removeAttribute(attr);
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

function emitAttributes(el: Element): string {
    const attrs = el.getAttributeNames().filter((a) => a !== SRC_ATTR);
    if (attrs.length === 0) return "";
    return (
        " " +
        attrs
            .map((a) => {
                const v = el.getAttribute(a)!;
                return `<span class="sa">${esc(a)}</span>=<span class="sv">"${esc(v)}"</span>`;
            })
            .join(" ")
    );
}

function emitNode(node: Node, out: string[], depth: number) {
    if (node.nodeType === Node.TEXT_NODE) {
        const text = node.textContent!.trim();
        if (text) out.push(`<span class="st">${esc(text)}</span>`);
        return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE) return;

    const el = node as Element;
    const tag = el.tagName.toLowerCase();
    const id = nodeCounter++;
    el.setAttribute(SRC_ATTR, String(id));

    const selfClosing = new Set([
        "br",
        "hr",
        "img",
        "input",
        "meta",
        "link",
        "area",
        "base",
        "col",
        "embed",
        "source",
        "track",
        "wbr",
    ]);
    const indent = "  ".repeat(depth);
    const isVoid = selfClosing.has(tag) || (!el.children.length && !el.textContent!.trim());

    out.push(`\n${indent}<span class="src-el" data-src-id="${id}">`);
    out.push(`<span class="stg">&lt;</span><span class="stn">${esc(tag)}</span>`);
    out.push(emitAttributes(el));

    if (isVoid) {
        out.push(`<span class="stg">&gt;</span></span>`);
        return;
    }

    out.push(`<span class="stg">&gt;</span>`);

    let child = el.firstChild;
    let hasElementChild = false;
    while (child) {
        if (child.nodeType === Node.ELEMENT_NODE) {
            hasElementChild = true;
            emitNode(child, out, depth + 1);
        } else if (child.nodeType === Node.TEXT_NODE) {
            const t = child.textContent!.trim();
            if (t) out.push(`<span class="st">${esc(t)}</span>`);
        }
        child = child.nextSibling;
    }

    if (hasElementChild) out.push(`\n${indent}`);
    out.push(
        `<span class="stg">&lt;/</span><span class="stn">${esc(tag)}</span><span class="stg">&gt;</span></span>`,
    );
}

function buildSourceHTML(doc: Document, onlyBody: boolean): string {
    nodeCounter = 0;
    const parts: string[] = [];
    emitNode(onlyBody ? doc.body || doc.documentElement : doc.documentElement, parts, 0);
    return parts.join("");
}

/* ── Selector Generation ── */

function nthChildIndex(el: Element): number {
    let count = 0;
    let child = el.parentElement!.firstElementChild;
    while (child) {
        count++;
        if (child === el) return count;
        child = child.nextElementSibling;
    }
    return 1;
}

function tagSegment(el: Element): string {
    const tag = el.tagName.toLowerCase();
    if (el.id) return "#" + CSS.escape(el.id);

    const classes = Array.from(el.classList).filter((c) => c.length > 1 && !/^\d/.test(c));
    let seg = tag;
    if (classes.length > 0) {
        classes.sort((a, b) => b.length - a.length);
        seg +=
            "." +
            classes
                .slice(0, 2)
                .map((c) => CSS.escape(c))
                .join(".");
    }

    const parent = el.parentElement;
    if (parent) {
        const siblings = Array.from(parent.children).filter((s) => s.tagName === el.tagName);
        if (siblings.length > 1) seg += ":nth-child(" + nthChildIndex(el) + ")";
    }
    return seg;
}

function buildUniqueSelector(el: Element): string {
    const path: Element[] = [];
    let cur: Element | null = el;
    while (cur && cur !== document.body.parentElement && cur !== document.body) {
        path.unshift(cur);
        cur = cur.parentElement;
    }

    for (let start = 0; start < path.length; start++) {
        const candidate = path.slice(start);
        const selector = candidate.map((c) => tagSegment(c)).join(" > ");
        try {
            const matches = document.querySelectorAll(selector);
            if (matches.length === 1 && matches[0] === el) return selector;
        } catch {
            /* invalid selector, continue */
        }
    }

    return path.map((c) => tagSegment(c)).join(" > ");
}

function buildShortSelector(el: Element): string {
    const parts: string[] = [];
    let current: Element | null = el;
    while (current && current !== document.body.parentElement) {
        if (current === document.body) {
            parts.push("body");
            break;
        }
        if (current.id) {
            parts.push("#" + CSS.escape(current.id));
            break;
        }
        parts.push(tagSegment(current));
        current = current.parentElement;
    }
    return parts.reverse().join(" > ");
}

/* ── Types ── */

export interface SelectedInfo {
    uniqueSelector: string;
    shortSelector: string;
    tag: string;
    text: string;
    html: string;
    depth: number;
}

/* ── Component ── */

interface Props {
    html: string;
    onSelect: (info: SelectedInfo) => void;
    searchQuery: string;
    searchFocusIdx: number;
    onSearchMatches: (count: number) => void;
    onlyBody?: boolean;
}

export default function HtmlSourceView({
    html,
    onSelect,
    searchQuery,
    searchFocusIdx,
    onSearchMatches,
    onlyBody,
}: Props) {
    const containerRef = useRef<HTMLDivElement>(null);
    const liveDocRef = useRef<Document | null>(null);
    const selectHistoryRef = useRef<Element[]>([]);

    /* ── Parse and render ── */
    useEffect(() => {
        if (!html) return;
        const doc = sanitizeHTML(html);
        liveDocRef.current = doc;
        selectHistoryRef.current = [];
        if (containerRef.current) {
            containerRef.current.innerHTML = buildSourceHTML(doc, onlyBody ?? false);
        }
    }, [html, onlyBody]);

    /* ── Element selection ── */
    const showInfo = useCallback(
        (el: Element) => {
            const uniqueSel = buildUniqueSelector(el);
            const shortSel = buildShortSelector(el);
            let d = 0;
            let cur: Element | null = el;
            while (
                cur &&
                cur !== liveDocRef.current?.body &&
                cur !== liveDocRef.current?.documentElement
            ) {
                d++;
                cur = cur.parentElement;
            }
            onSelect({
                uniqueSelector: uniqueSel,
                shortSelector: shortSel,
                tag: el.tagName.toLowerCase(),
                text: (el.textContent ?? "").trim().slice(0, 500),
                html: el.outerHTML.slice(0, 2000),
                depth: d,
            });
        },
        [onSelect],
    );

    /* ── Click / Hover delegation ── */
    useEffect(() => {
        const container = containerRef.current;
        if (!container) return;

        const onClick = (e: MouseEvent) => {
            const srcEl = (e.target as HTMLElement).closest(".src-el") as Element | null;
            if (!srcEl) return;
            e.stopPropagation();
            const container2 = containerRef.current;
            if (!container2) return;
            container2
                .querySelectorAll(".src-el.selected")
                .forEach((el) => el.classList.remove("selected"));
            srcEl.classList.add("selected");

            const srcId = srcEl.getAttribute(SRC_ATTR);
            const domNode = liveDocRef.current?.querySelector(`[${SRC_ATTR}="${srcId}"]`);
            if (!domNode) return;

            selectHistoryRef.current.push(domNode);
            showInfo(domNode);
        };

        const onMouseOver = (e: MouseEvent) => {
            const srcEl = (e.target as HTMLElement).closest(".src-el") as Element | null;
            container
                .querySelectorAll(".src-el.hover")
                .forEach((el) => el.classList.remove("hover"));
            if (srcEl) srcEl.classList.add("hover");
        };

        const onMouseOut = () => {
            container
                .querySelectorAll(".src-el.hover")
                .forEach((el) => el.classList.remove("hover"));
        };

        container.addEventListener("click", onClick);
        container.addEventListener("mouseover", onMouseOver);
        container.addEventListener("mouseout", onMouseOut);
        return () => {
            container.removeEventListener("click", onClick);
            container.removeEventListener("mouseover", onMouseOver);
            container.removeEventListener("mouseout", onMouseOut);
        };
    }, [showInfo]);

    /* ── Ctrl+Z parent navigation ── */
    useEffect(() => {
        const onKeyDown = (e: KeyboardEvent) => {
            if ((e.ctrlKey || e.metaKey) && e.key === "z") {
                const hist = selectHistoryRef.current;
                if (hist.length > 1) {
                    e.preventDefault();
                    hist.pop();
                    const prev = hist[hist.length - 1];
                    if (prev) {
                        const container = containerRef.current;
                        if (container) {
                            container
                                .querySelectorAll(".src-el.selected")
                                .forEach((el) => el.classList.remove("selected"));
                            const srcEl = container.querySelector(
                                `[${SRC_ATTR}="${prev.getAttribute(SRC_ATTR)}"]`,
                            );
                            if (srcEl) srcEl.classList.add("selected");
                        }
                        showInfo(prev);
                    }
                }
            }
        };
        document.addEventListener("keydown", onKeyDown);
        return () => document.removeEventListener("keydown", onKeyDown);
    }, [showInfo]);

    /* ── Search ── */
    useEffect(() => {
        const container = containerRef.current;
        if (!container) return;

        container
            .querySelectorAll(".src-el.search-match, .src-el.search-focus")
            .forEach((el) => el.classList.remove("search-match", "search-focus"));
        container
            .querySelectorAll(".search-hit")
            .forEach((el) => el.classList.remove("search-hit"));

        const q = searchQuery.trim().toLowerCase();
        if (!q) {
            onSearchMatches(0);
            return;
        }

        const matches: Element[] = [];
        container.querySelectorAll(".src-el").forEach((srcEl) => {
            const tokens = srcEl.querySelectorAll(
                ":scope > .stn, :scope > .sa, :scope > .sv, :scope > .st",
            );
            const text = Array.from(tokens)
                .map((s) => s.textContent)
                .join("")
                .toLowerCase();
            if (text.includes(q)) {
                matches.push(srcEl);
                srcEl.classList.add("search-match");
                tokens.forEach((t) => {
                    if (t.textContent!.toLowerCase().includes(q)) t.classList.add("search-hit");
                });
            }
        });

        onSearchMatches(matches.length);

        if (matches.length > 0) {
            const idx = Math.min(searchFocusIdx, matches.length - 1);
            matches[idx]?.classList.add("search-focus");
            matches[idx]?.scrollIntoView({ block: "nearest" });
        }
    }, [searchQuery, searchFocusIdx, onSearchMatches]);

    return <div ref={containerRef} className="source-view-container" />;
}
