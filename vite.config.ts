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
            // The dev server watches the project root. Rust builds write into
            // `target/` and Tauri's build script can rewrite generated files
            // under `src/crates/`; watching those makes the frontend reload on
            // every `cargo build` and, on Windows, surfaces EBUSY for the
            // linker's locked outputs. The prod build output is not an input
            // either.
            ignored: [
                "**/target/**",
                "**/src/crates/**",
                "**/src/tauri-gui-frontend/dist/**",
            ],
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
