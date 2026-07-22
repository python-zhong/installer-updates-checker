import { useState, useEffect, useMemo } from "react";
import { type SourceSchema } from "../constants/sourceKinds";

export interface SourceKindsData {
    loading: boolean;
    schemas: SourceSchema[] | null;
    kinds: string[];
    kindDescriptions: Record<string, string>;
    sourceParams: Record<string, string[]>;
    requiredParams: Record<string, string[]>;
    booleanParams: Set<string>;
    objectParams: Set<string>;
    numberParams: Set<string>;
    arrayParams: Set<string>;
    choiceParams: Record<string, Record<string, string[]>>;
    paramDescriptions: Record<string, Record<string, string>>;
    templateParams: Record<string, string[]>;
}

export function useSourceKinds(): SourceKindsData {
    const [schemas, setSchemas] = useState<SourceSchema[] | null>(null);

    useEffect(() => {
        (async () => {
            try {
                const { invoke } = await import("@tauri-apps/api/core");
                const result = await invoke<SourceSchema[]>("get_source_schemas");
                setSchemas(result);
            } catch {}
        })();
    }, []);

    return useMemo(() => {
        if (!schemas) {
            return {
                loading: true,
                schemas: null,
                kinds: [],
                kindDescriptions: {},
                sourceParams: {},
                requiredParams: {},
                booleanParams: new Set(),
                objectParams: new Set(),
                numberParams: new Set(),
                arrayParams: new Set(),
                choiceParams: {},
                paramDescriptions: {},
                templateParams: {},
            };
        }

        const kinds = schemas.map((s) => s.kind);
        const sourceParams: Record<string, string[]> = {};
        const requiredParams: Record<string, string[]> = {};
        const kindDescriptions: Record<string, string> = {};
        const booleanParams = new Set<string>();
        const objectParams = new Set<string>();
        const numberParams = new Set<string>();
        const arrayParams = new Set<string>();
        const choiceParams: Record<string, Record<string, string[]>> = {};
        const paramDescriptions: Record<string, Record<string, string>> = {};
        const templateParams: Record<string, string[]> = {};
        for (const s of schemas) {
            templateParams[s.kind] = s.params.filter((p) => p.template_key).map((p) => p.name);
            sourceParams[s.kind] = s.params.map((p) => p.name);
            requiredParams[s.kind] = s.params.filter((p) => p.required).map((p) => p.name);
            if (s.description) {
                kindDescriptions[s.kind] = s.description;
            }
            for (const p of s.params) {
                if (p.param_type === "Bool") booleanParams.add(p.name);
                else if (p.param_type === "Json") objectParams.add(p.name);
                else if (p.param_type === "Number") numberParams.add(p.name);
                else if (p.param_type === "Array") arrayParams.add(p.name);
                if (p.choices && p.choices.length > 0) {
                    if (!choiceParams[s.kind]) choiceParams[s.kind] = {};
                    choiceParams[s.kind][p.name] = p.choices;
                }
                if (p.description) {
                    if (!paramDescriptions[s.kind]) paramDescriptions[s.kind] = {};
                    paramDescriptions[s.kind][p.name] = p.description;
                }
            }
        }
        return {
            loading: false,
            schemas,
            kinds,
            kindDescriptions,
            sourceParams,
            requiredParams,
            booleanParams,
            objectParams,
            numberParams,
            arrayParams,
            choiceParams,
            paramDescriptions,
            templateParams,
        };
    }, [schemas]);
}
