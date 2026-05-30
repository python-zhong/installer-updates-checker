import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ThemeProvider } from "./hooks/useTheme";
import "./i18n";
import "./styles/global.css";

// ── Monaco Editor: use local package instead of CDN ────────────────────────
// Prevents tracking-prevention blocks when loading from jsDelivr in Tauri
// webview, and avoids network dependency for the editor.
import * as monaco from "monaco-editor";
import { loader } from "@monaco-editor/react";

// Vite worker imports — tells Vite to bundle workers as separate chunks
import editorWorker from "monaco-editor/esm/vs/editor/editor.worker.js?worker";

self.MonacoEnvironment = {
    getWorker() {
        return new editorWorker();
    },
};

// Point @monaco-editor/react to the local instance instead of CDN
loader.config({ monaco });

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
        <ThemeProvider>
            <App />
        </ThemeProvider>
    </React.StrictMode>,
);
