import { loader } from "@monaco-editor/react";
import { useEffect, useState } from "react";

let ready = false;
let pending: Promise<void> | null = null;

const tomlTokens = {
    defaultToken: "",

    brackets: [
        { open: "{", close: "}", token: "delimiter.curly" },
        { open: "[", close: "]", token: "delimiter.square" },
    ],

    tokenizer: {
        root: [
            [/#.*$/, "comment"],

            [/\[\[.*?\]\]/, { token: "keyword", bracket: "@open" }],
            [/\[.*?\]/, { token: "keyword", bracket: "@open" }],

            [/"""/, { token: "string.quote", next: "mlstring" }],
            [/'''/, { token: "string.quote", next: "mlliteral" }],

            [/"/, { token: "string.quote", next: "string" }],
            [/'/, { token: "string.quote", next: "literal" }],

            [/\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})?/, "number"],
            [/\d{4}-\d{2}-\d{2}/, "number"],
            [/\d{2}:\d{2}:\d{2}(\.\d+)?/, "number"],

            [/[+-]?\d+(\.\d+)?([eE][+-]?\d+)?/, "number"],
            [/0x[\da-fA-F_]+/, "number.hex"],
            [/0o[0-7_]+/, "number.octal"],
            [/0b[01_]+/, "number.binary"],
            [/\b(?:inf|nan)\b/, "number"],

            [/\b(?:true|false)\b/, "keyword"],

            [/=/, "delimiter"],
            [/\./, "delimiter"],
            [/,/, "delimiter"],

            [/[A-Za-z0-9_-]+(?=\s*=)/, "key"],
            [/[A-Za-z0-9_-]+/, "identifier"],
        ],

        string: [
            [/[^"\\]+/, "string"],
            [/\\(?:[btnfr"\\/]|u[\da-fA-F]{4}|U[\da-fA-F]{8})/, "string.escape"],
            [/"/, { token: "string.quote", next: "@pop" }],
        ],

        literal: [
            [/[^']+/, "string"],
            [/'/, { token: "string.quote", next: "@pop" }],
        ],

        mlstring: [
            [/[^"\\]+/, "string"],
            [/\\(?:[btnfr"\\/]|u[\da-fA-F]{4}|U[\da-fA-F]{8})/, "string.escape"],
            [/"""/, { token: "string.quote", next: "@pop" }],
            [/["]{1,2}/, "string"],
        ],

        mlliteral: [
            [/[^']+/, "string"],
            [/'''/, { token: "string.quote", next: "@pop" }],
            [/[']{1,2}/, "string"],
        ],
    },
};

async function initMonaco() {
    if (ready) return;
    if (pending) return pending;

    pending = loader.init().then((monaco: any) => {
        // Register TOML language if not already registered
        const existing = monaco.languages.getLanguages().find((l: any) => l.id === "toml");
        if (!existing) {
            monaco.languages.register({ id: "toml" });
            monaco.languages.setMonarchTokensProvider("toml", tomlTokens);
        }
        ready = true;
    });

    return pending;
}

export function useMonacoSetup() {
    const [monacoReady, setMonacoReady] = useState(ready);

    useEffect(() => {
        if (ready) {
            setMonacoReady(true);
            return;
        }
        initMonaco().then(() => setMonacoReady(true));
    }, []);

    return monacoReady;
}
