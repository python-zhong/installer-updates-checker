import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig(async () => ({
    plugins: [react()],
    clearScreen: false,
    server: {
        port: 1420,
        strictPort: true,
        host: host || false,
        hmr: host
            ? {
                  protocol: "ws",
                  host,
                  port: 1421,
              }
            : undefined,
        watch: {
            ignored: ["**/src/crates/tauri-gui/**"],
        },
    },
    build: {
        outDir: "src/tauri-gui-frontend/dist",
        emptyOutDir: true,
        rollupOptions: {
            output: {
                manualChunks(id) {
                    if (id.includes("node_modules/monaco-editor")) return "monaco";
                    if (id.includes("node_modules/react") || id.includes("node_modules/scheduler"))
                        return "vendor";
                    if (id.includes("node_modules/@tauri-apps")) return "tauri-api";
                },
            },
        },
    },
}));
