import { useState, useCallback, useRef, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useSelectorExtractor } from "../hooks/useSelectorExtractor";
import HtmlSourceView, { type SelectedInfo } from "../components/HtmlSourceView";

const INFO_WIDTH_KEY = "instckr_selector_info_width";

export default function SelectorExtractor() {
    const { t } = useTranslation();
    const {
        html,
        loading,
        error,
        httpError,
        fetchHtml,
        loadLocalFile,
        url: hookUrl,
        filePath,
    } = useSelectorExtractor();

    const [urlInput, setUrlInput] = useState("");
    const [status, setStatus] = useState(t("selector.statusReady"));
    const [customHeaders, setCustomHeaders] = useState<{ key: string; value: string }[]>([]);
    const [noBrowserUA, setNoBrowserUA] = useState(false);
    const [onlyBody, setOnlyBody] = useState(false);
    const [selected, setSelected] = useState<SelectedInfo | null>(null);
    const [searchQuery, setSearchQuery] = useState("");
    const [searchFocusIdx, setSearchFocusIdx] = useState(0);
    const [searchMatchCount, setSearchMatchCount] = useState(0);
    const infoPanelRef = useRef<HTMLDivElement>(null);
    const splitterRef = useRef<HTMLDivElement>(null);
    const searchInputRef = useRef<HTMLInputElement>(null);

    const [infoWidth, setInfoWidth] = useState(() => {
        const saved = localStorage.getItem(INFO_WIDTH_KEY);
        return saved ? `${saved}px` : "380px";
    });

    /* ── URL fetch ── */
    const handleFetch = useCallback(async () => {
        const url = urlInput.trim();
        if (!url) return;
        const headers: Record<string, string> = {};
        for (const h of customHeaders) {
            const k = h.key.trim();
            if (k) headers[k] = h.value.trim();
        }
        const hdrs = Object.keys(headers).length > 0 ? headers : undefined;
        setStatus(t("selector.fetching", { url }));
        await fetchHtml(url, hdrs, noBrowserUA);
    }, [urlInput, fetchHtml, customHeaders, noBrowserUA, t]);

    /* ── Status sync ── */
    useEffect(() => {
        if (error) {
            setStatus(t("selector.fetchError", { error }));
        } else if (html) {
            setStatus(t("selector.loaded"));
        }
    }, [error, html, t]);

    const handleOpenFile = useCallback(async () => {
        await loadLocalFile();
    }, [loadLocalFile]);

    /* ── Sync hookUrl to urlInput ── */
    const urlInputRef = useRef(urlInput);
    urlInputRef.current = urlInput;
    const localFileSynced = useRef(false);
    useEffect(() => {
        if (hookUrl === "local file") {
            if (!localFileSynced.current) {
                localFileSynced.current = true;
                setUrlInput("");
            }
        } else {
            localFileSynced.current = false;
            if (hookUrl && hookUrl !== urlInputRef.current) {
                setUrlInput(hookUrl);
            }
        }
    }, [hookUrl]);

    /* ── Ctrl+F / Cmd+F to focus search ── */
    useEffect(() => {
        const onKeyDown = (e: KeyboardEvent) => {
            if ((e.ctrlKey || e.metaKey) && e.key === "f") {
                e.preventDefault();
                searchInputRef.current?.focus();
            }
        };
        document.addEventListener("keydown", onKeyDown);
        return () => document.removeEventListener("keydown", onKeyDown);
    }, []);

    /* ── Element selected ── */
    const handleSelect = useCallback(
        (info: SelectedInfo) => {
            setSelected(info);
            setStatus(t("selector.selected", { tag: info.tag }));
        },
        [t],
    );

    /* ── Search ── */
    const handleSearchChange = useCallback((e: React.ChangeEvent<HTMLInputElement>) => {
        setSearchQuery(e.target.value);
        setSearchFocusIdx(0);
    }, []);

    const focusSearch = useCallback(
        (delta: number) => {
            if (searchMatchCount === 0) return;
            setSearchFocusIdx((prev) => (prev + delta + searchMatchCount) % searchMatchCount);
        },
        [searchMatchCount],
    );

    const handleSearchKeyDown = useCallback(
        (e: React.KeyboardEvent) => {
            if (e.key === "Enter") {
                e.preventDefault();
                focusSearch(e.shiftKey ? -1 : 1);
            }
            if (e.key === "Escape") {
                (e.target as HTMLInputElement).blur();
                setSearchQuery("");
                setSearchFocusIdx(0);
            }
        },
        [focusSearch],
    );

    /* ── Header table editor ── */
    const updateHeaderKey = useCallback((idx: number, key: string) => {
        setCustomHeaders((prev) => prev.map((h, i) => (i === idx ? { ...h, key } : h)));
    }, []);
    const updateHeaderValue = useCallback((idx: number, value: string) => {
        setCustomHeaders((prev) => prev.map((h, i) => (i === idx ? { ...h, value } : h)));
    }, []);
    const removeHeader = useCallback((idx: number) => {
        setCustomHeaders((prev) => prev.filter((_, i) => i !== idx));
    }, []);
    const addHeader = useCallback(() => {
        setCustomHeaders((prev) => [...prev, { key: "", value: "" }]);
    }, []);

    /* ── Resizable splitter ── */
    const splitterDown = useCallback((e: React.MouseEvent) => {
        e.preventDefault();
        const splitter = splitterRef.current;
        if (splitter) splitter.classList.add("active");
        document.body.style.cursor = "col-resize";
        document.body.style.userSelect = "none";

        const onMove = (me: globalThis.MouseEvent) => {
            const main = document.getElementById("selector-main");
            if (!main) return;
            const containerRect = main.getBoundingClientRect();
            let w = containerRect.right - me.clientX;
            w = Math.max(240, Math.min(700, w));
            setInfoWidth(`${w}px`);
        };

        const onUp = () => {
            document.removeEventListener("mousemove", onMove);
            document.removeEventListener("mouseup", onUp);
            if (splitter) splitter.classList.remove("active");
            document.body.style.cursor = "";
            document.body.style.userSelect = "";
            const w = infoPanelRef.current?.getBoundingClientRect().width ?? 380;
            localStorage.setItem(INFO_WIDTH_KEY, String(Math.round(w)));
        };

        document.addEventListener("mousemove", onMove);
        document.addEventListener("mouseup", onUp);
    }, []);

    /* ── Enter key for URL ── */
    const handleKeyDown = useCallback(
        (e: React.KeyboardEvent) => {
            if (e.key === "Enter") handleFetch();
        },
        [handleFetch],
    );

    const searchLabel = searchQuery.trim()
        ? searchMatchCount > 0
            ? `${searchFocusIdx + 1}/${searchMatchCount}`
            : "0"
        : "";

    return (
        <div
            style={{
                display: "flex",
                flexDirection: "column",
                flex: 1,
                minHeight: 0,
                minWidth: 0,
                margin: -16,
            }}
        >
            {/* ── Toolbar ── */}
            <div className="sel-toolbar">
                <div className="sel-toolbar-row">
                    <input
                        type="text"
                        value={urlInput}
                        onChange={(e) => setUrlInput(e.target.value)}
                        onKeyDown={handleKeyDown}
                        placeholder={t("selector.urlPlaceholder")}
                        className="sel-url-input"
                    />
                    <button
                        className="sel-btn sel-btn-primary"
                        onClick={handleFetch}
                        disabled={loading || !urlInput.trim()}
                    >
                        {t("selector.fetch")}
                    </button>
                    <button className="sel-btn" onClick={handleOpenFile} disabled={loading}>
                        {t("selector.openFile")}
                    </button>
                </div>

                <div className="sel-toolbar-row">
                    <div className="sel-search-wrap">
                        <input
                            ref={searchInputRef}
                            type="text"
                            className="sel-search-input"
                            placeholder={t("selector.searchPlaceholder")}
                            value={searchQuery}
                            onChange={handleSearchChange}
                            onKeyDown={handleSearchKeyDown}
                        />
                        {searchLabel && <span className="sel-search-count">{searchLabel}</span>}
                        {searchMatchCount > 0 && (
                            <div className="sel-search-nav">
                                <button
                                    className="sel-search-nav-btn"
                                    onClick={() => focusSearch(-1)}
                                    tabIndex={-1}
                                >
                                    ◀
                                </button>
                                <button
                                    className="sel-search-nav-btn"
                                    onClick={() => focusSearch(1)}
                                    tabIndex={-1}
                                >
                                    ▶
                                </button>
                            </div>
                        )}
                        {searchQuery && (
                            <button
                                className="sel-search-nav-btn"
                                onClick={() => {
                                    setSearchQuery("");
                                    setSearchFocusIdx(0);
                                }}
                                tabIndex={-1}
                            >
                                ×
                            </button>
                        )}
                    </div>
                    <span className="sel-status">
                        {hookUrl ? (
                            <>
                                {t("selector.opened")}{" "}
                                <span className="sel-status-path">{filePath || hookUrl}</span>
                            </>
                        ) : (
                            status
                        )}
                    </span>
                </div>

                <details className="sel-advanced">
                    <summary>{t("selector.advanced")}</summary>
                    <div className="sel-advanced-row">
                        <label>{t("selector.headersLabel")}</label>
                        <div className="sel-headers-table">
                            {customHeaders.map((h, idx) => (
                                <div className="sel-header-row" key={idx}>
                                    <input
                                        className="sel-header-key"
                                        value={h.key}
                                        onChange={(e) => updateHeaderKey(idx, e.target.value)}
                                        placeholder={t("selector.headersPlaceholder")}
                                    />
                                    <span className="sel-header-sep">:</span>
                                    <input
                                        className="sel-header-value"
                                        value={h.value}
                                        onChange={(e) => updateHeaderValue(idx, e.target.value)}
                                        placeholder={t("selector.headerValuePlaceholder")}
                                    />
                                    <button
                                        className="sel-header-del"
                                        onClick={() => removeHeader(idx)}
                                        tabIndex={-1}
                                    >
                                        ×
                                    </button>
                                </div>
                            ))}
                        </div>
                        <button className="sel-btn sel-add-header-btn" onClick={addHeader}>
                            {t("selector.addHeader")}
                        </button>
                    </div>
                    <div className="sel-advanced-row">
                        <label>
                            <input
                                type="checkbox"
                                checked={noBrowserUA}
                                onChange={(e) => setNoBrowserUA(e.target.checked)}
                            />
                            <span>{t("selector.noBrowserUA")}</span>
                        </label>
                    </div>
                    <div className="sel-advanced-row">
                        <label>
                            <input
                                type="checkbox"
                                checked={onlyBody}
                                onChange={(e) => setOnlyBody(e.target.checked)}
                            />
                            <span dangerouslySetInnerHTML={{ __html: t("selector.onlyBody") }} />
                        </label>
                    </div>
                </details>
            </div>

            {/* ── Main: source view + splitter + info panel ── */}
            <div id="selector-main" className="sel-main">
                <div className="sel-preview">
                    {html ? (
                        <div className="sel-source-wrap">
                            {httpError && (
                                <div className="sel-error-banner">
                                    {t("selector.httpErrorBanner", { status: httpError })}
                                </div>
                            )}
                            <HtmlSourceView
                                html={html}
                                onSelect={handleSelect}
                                searchQuery={searchQuery}
                                searchFocusIdx={searchFocusIdx}
                                onSearchMatches={setSearchMatchCount}
                                onlyBody={onlyBody}
                            />
                        </div>
                    ) : (
                        <div className="sel-empty-state">{t("selector.selectorPlaceholder")}</div>
                    )}
                </div>

                <div ref={splitterRef} className="sel-splitter" onMouseDown={splitterDown} />

                <div ref={infoPanelRef} className="sel-info-panel" style={{ width: infoWidth }}>
                    {selected && (
                        <>
                            <div className="sel-info-group">
                                <label>{t("selector.uniqueSelector")}</label>
                                <textarea
                                    className="sel-selector-output"
                                    readOnly
                                    rows={7}
                                    value={selected.uniqueSelector}
                                />
                            </div>

                            <div className="sel-info-group">
                                <label>{t("selector.shortSelector")}</label>
                                <textarea
                                    className="sel-selector-output"
                                    readOnly
                                    rows={7}
                                    value={selected.shortSelector}
                                />
                            </div>

                            <div className="sel-info-group">
                                <label>{t("selector.tagName")}</label>
                                <input readOnly value={selected.tag} />
                            </div>

                            <div className="sel-info-group">
                                <label>{t("selector.textContent")}</label>
                                <textarea readOnly rows={3} value={selected.text.slice(0, 500)} />
                            </div>

                            <div className="sel-info-group">
                                <label>{t("selector.htmlContent")}</label>
                                <textarea readOnly rows={4} value={selected.html.slice(0, 2000)} />
                            </div>

                            <div className="sel-info-group">
                                <label>{t("selector.pathDepth")}</label>
                                <input
                                    className="sel-depth-output"
                                    readOnly
                                    value={selected.depth}
                                />
                            </div>
                        </>
                    )}
                    <div className="sel-info-hints">
                        <h4>{t("selector.hints")}</h4>
                        <ul>
                            <li dangerouslySetInnerHTML={{ __html: t("selector.hint1") }} />
                            <li dangerouslySetInnerHTML={{ __html: t("selector.hint2") }} />
                            <li dangerouslySetInnerHTML={{ __html: t("selector.hint3") }} />
                            <li dangerouslySetInnerHTML={{ __html: t("selector.hint4") }} />
                            <li dangerouslySetInnerHTML={{ __html: t("selector.hint5") }} />
                            <li dangerouslySetInnerHTML={{ __html: t("selector.hint6") }} />
                        </ul>
                    </div>
                </div>
            </div>
        </div>
    );
}
