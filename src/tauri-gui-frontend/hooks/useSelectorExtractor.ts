import { useState, useCallback } from "react";
import { useTranslation } from "react-i18next";

interface FetchHtmlResult {
    html: string;
    http_error: string | null;
}

interface OpenFileResult {
    html: string;
    path: string;
}

export function useSelectorExtractor() {
    const { t } = useTranslation();
    const [html, setHtml] = useState<string>("");
    const [url, setUrl] = useState<string>("");
    const [filePath, setFilePath] = useState<string>("");
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [httpError, setHttpError] = useState<string | null>(null);

    const fetchHtml = useCallback(
        async (pageUrl: string, customHeaders?: Record<string, string>) => {
            if (!pageUrl) {
                setError(t("selector.invalidUrl"));
                return;
            }

            setLoading(true);
            setError(null);
            setHttpError(null);
            setFilePath("");
            setHtml("");

            try {
                const { invoke } = await import("@tauri-apps/api/core");
                const headers =
                    customHeaders && Object.keys(customHeaders).length > 0
                        ? customHeaders
                        : undefined;
                const result = await invoke<FetchHtmlResult>("fetch_html", {
                    url: pageUrl,
                    customHeaders: headers,
                });
                setHtml(result.html);
                setUrl(pageUrl);
                if (result.http_error) {
                    setHttpError(result.http_error);
                }
            } catch (err) {
                setError(String(err));
            } finally {
                setLoading(false);
            }
        },
        [t],
    );

    const loadLocalFile = useCallback(async () => {
        try {
            const { invoke } = await import("@tauri-apps/api/core");
            const result = await invoke<OpenFileResult | null>("open_file_dialog");
            if (result) {
                setHtml(result.html);
                setFilePath(result.path);
                setUrl(t("selector.localFile"));
                setError(null);
                setHttpError(null);
            }
        } catch (err) {
            setError(String(err));
        }
    }, []);

    return { html, url, filePath, loading, error, httpError, fetchHtml, loadLocalFile, setError };
}
