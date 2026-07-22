import { useState, useEffect } from "react";
import { Modal } from "./BasicDialogs";
import { useSourceKinds } from "../../hooks/useSourceKinds";
import { ParamInputRow, ExtraParamFields } from "./SourceParamEditor";

// ── Add Config ─────────────────────────────────────────────────────────────

export function AddConfigDialog({
    onSave,
    onClose,
    t,
}: {
    onSave: (
        sourceType: string,
        params: Record<string, string | Record<string, string> | string[]>,
    ) => Promise<void>;
    onClose: () => void;
    t: (key: string) => string;
}) {
    const {
        kinds,
        sourceParams,
        kindDescriptions,
        booleanParams,
        objectParams,
        numberParams,
        arrayParams,
        choiceParams,
        paramDescriptions,
    } = useSourceKinds();

    const [costomNames, setCostomNames] = useState<string[]>([]);

    useEffect(() => {
        import("@tauri-apps/api/core").then(async ({ invoke }) => {
            try {
                const json = await invoke<string>("get_repository_json");
                const repo = JSON.parse(json);
                const names: string[] = (repo.costom_sources || []).map((cs: any) => cs.name);
                setCostomNames(names);
            } catch {}
        });
    }, []);

    const allKinds = [...kinds, ...costomNames];
    const [kind, setKind] = useState(allKinds[0]);

    // Sync kind when kinds finish loading
    useEffect(() => {
        if (allKinds.length > 0 && kind === undefined) {
            setKind(allKinds[0]);
        }
    }, [allKinds, kind]);

    const [params, setParams] = useState<
        {
            key: string;
            value: string;
            subEntries?: { key: string; value: string }[];
            arrayValues?: string[];
        }[]
    >(
        (sourceParams[allKinds[0] ?? ""] ?? []).map((k) => {
            if (objectParams.has(k)) return { key: k, value: "", subEntries: [] };
            if (arrayParams.has(k)) return { key: k, value: "", arrayValues: [""] };
            return { key: k, value: "" };
        }),
    );
    const [extraParams, setExtraParams] = useState<
        { key: string; value: string; subEntries?: { key: string; value: string }[] }[]
    >([]);
    const [saving, setSaving] = useState(false);

    useEffect(() => {
        const known = sourceParams[kind] ?? [];
        setParams(
            known.map((k) => {
                if (objectParams.has(k)) return { key: k, value: "", subEntries: [] };
                if (arrayParams.has(k)) return { key: k, value: "", arrayValues: [""] };
                return { key: k, value: "" };
            }),
        );
        setExtraParams([]);
    }, [kind, sourceParams, objectParams, arrayParams]);

    const addExtra = () => setExtraParams([...extraParams, { key: "", value: "" }]);
    const updateExtra = (i: number, field: "key" | "value", val: string) => {
        const next = [...extraParams];
        next[i] = { ...next[i], [field]: val };
        setExtraParams(next);
    };
    const removeExtra = (i: number) => setExtraParams(extraParams.filter((_, idx) => idx !== i));

    return (
        <Modal title={t("manage.addConfig")}>
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div>
                    <label
                        style={{
                            fontSize: 13,
                            color: "var(--text-dim)",
                            display: "block",
                            marginBottom: 4,
                        }}
                    >
                        {t("manage.configSourceType")}
                    </label>
                    <select value={kind} onChange={(e) => setKind(e.target.value)}>
                        {allKinds.map((k) => (
                            <option key={k} value={k}>
                                {k}
                            </option>
                        ))}
                    </select>
                    {kindDescriptions?.[kind] && (
                        <div
                            style={{
                                fontSize: 12,
                                color: "var(--text-dim)",
                                fontStyle: "italic",
                                marginTop: 4,
                                lineHeight: 1.4,
                            }}
                        >
                            {kindDescriptions[kind]}
                        </div>
                    )}
                </div>
                <div>
                    <div
                        style={{
                            display: "flex",
                            justifyContent: "space-between",
                            alignItems: "center",
                            marginBottom: 4,
                        }}
                    >
                        <span style={{ fontSize: 13, color: "var(--text-dim)" }}>
                            {t("manage.sourceParams")}
                        </span>
                    </div>
                    {params.length > 0 && (
                        <div style={{ marginBottom: 8 }}>
                            {params.map((p, i) => (
                                <ParamInputRow
                                    key={i}
                                    entry={p}
                                    index={i}
                                    knownParams={sourceParams[kind] ?? []}
                                    booleanParams={booleanParams}
                                    numberParams={numberParams}
                                    arrayParams={arrayParams}
                                    choiceParams={choiceParams?.[kind]}
                                    paramDescriptions={paramDescriptions?.[kind]}
                                    onChange={(idx, field, val) => {
                                        const next = [...params];
                                        next[idx] = { ...next[idx], [field]: val };
                                        setParams(next);
                                    }}
                                    onChangeSubEntry={(idx, si, field, val) => {
                                        const next = [...params];
                                        const sub = [...(next[idx].subEntries ?? [])];
                                        sub[si] = { ...sub[si], [field]: val };
                                        next[idx] = { ...next[idx], subEntries: sub };
                                        setParams(next);
                                    }}
                                    onAddSubEntry={(idx) => {
                                        const next = [...params];
                                        next[idx] = {
                                            ...next[idx],
                                            subEntries: [
                                                ...(next[idx].subEntries ?? []),
                                                { key: "", value: "" },
                                            ],
                                        };
                                        setParams(next);
                                    }}
                                    onRemoveSubEntry={(idx, si) => {
                                        const next = [...params];
                                        const sub = [...(next[idx].subEntries ?? [])];
                                        sub.splice(si, 1);
                                        next[idx] = {
                                            ...next[idx],
                                            subEntries: sub.length > 0 ? sub : undefined,
                                        };
                                        setParams(next);
                                    }}
                                    t={t}
                                />
                            ))}
                        </div>
                    )}
                    <ExtraParamFields
                        extraParams={extraParams}
                        booleanParams={booleanParams}
                        numberParams={numberParams}
                        typeAware={false}
                        onUpdate={updateExtra}
                        onRemove={removeExtra}
                        onAdd={addExtra}
                        t={t}
                    />
                </div>
                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
                    <button onClick={onClose} style={{ fontSize: 13 }}>
                        {t("common.cancel")}
                    </button>
                    <button
                        className="primary"
                        disabled={saving}
                        onClick={async () => {
                            setSaving(true);
                            const paramObj: Record<
                                string,
                                string | Record<string, string> | string[]
                            > = {};
                            params.forEach((p) => {
                                if (p.key.trim()) {
                                    if (p.subEntries) {
                                        const obj: Record<string, string> = {};
                                        p.subEntries.forEach((se) => {
                                            if (se.key.trim()) obj[se.key.trim()] = se.value.trim();
                                        });
                                        paramObj[p.key.trim()] = obj;
                                    } else if (p.arrayValues) {
                                        const vals = p.arrayValues
                                            .map((v) => v.trim())
                                            .filter((v) => v.length > 0);
                                        if (vals.length > 0) {
                                            paramObj[p.key.trim()] = vals;
                                        }
                                    } else {
                                        paramObj[p.key.trim()] = p.value.trim();
                                    }
                                }
                            });
                            extraParams.forEach((p) => {
                                if (p.key.trim()) paramObj[p.key.trim()] = p.value.trim();
                            });
                            await onSave(kind, paramObj);
                            onClose();
                        }}
                    >
                        {t("manage.save")}
                    </button>
                </div>
            </div>
        </Modal>
    );
}

// ── Edit Config ────────────────────────────────────────────────────────────

export function EditConfigDialog({
    sourceType,
    initialParams,
    onSave,
    onClose,
    t,
}: {
    sourceType: string;
    initialParams: Record<string, unknown>;
    onSave: (params: Record<string, string | Record<string, string> | string[]>) => Promise<void>;
    onClose: () => void;
    t: (key: string) => string;
}) {
    const {
        sourceParams,
        booleanParams,
        numberParams,
        objectParams,
        arrayParams,
        kindDescriptions,
        choiceParams,
        paramDescriptions,
    } = useSourceKinds();
    const [paramList, setParamList] = useState<
        {
            key: string;
            value: string;
            subEntries?: { key: string; value: string }[];
            arrayValues?: string[];
        }[]
    >(() => {
        const known = sourceParams[sourceType] ?? [];
        const entries: {
            key: string;
            value: string;
            subEntries?: { key: string; value: string }[];
            arrayValues?: string[];
        }[] = [];
        const seen = new Set<string>();
        for (const k of known) {
            const v = initialParams[k];
            if (objectParams.has(k)) {
                entries.push({
                    key: k,
                    value: "",
                    subEntries:
                        typeof v === "object" && v !== null && !Array.isArray(v)
                            ? Object.entries(v).map(([sk, sv]) => ({ key: sk, value: String(sv) }))
                            : [],
                });
            } else if (arrayParams.has(k)) {
                if (Array.isArray(v)) {
                    entries.push({
                        key: k,
                        value: "",
                        arrayValues: v.map((item) => String(item)),
                    });
                } else {
                    entries.push({ key: k, value: "", arrayValues: [""] });
                }
            } else {
                entries.push({ key: k, value: k in initialParams ? String(initialParams[k]) : "" });
            }
            seen.add(k);
        }
        for (const [k, v] of Object.entries(initialParams)) {
            if (!seen.has(k)) {
                if (Array.isArray(v)) {
                    entries.push({
                        key: k,
                        value: "",
                        arrayValues: v.map((item) => String(item)),
                    });
                } else if (typeof v === "object" && v !== null) {
                    entries.push({
                        key: k,
                        value: "",
                        subEntries: Object.entries(v).map(([sk, sv]) => ({
                            key: sk,
                            value: String(sv),
                        })),
                    });
                } else {
                    entries.push({ key: k, value: String(v) });
                }
            }
        }
        return entries;
    });
    const [saving, setSaving] = useState(false);

    const addExtra = () => setParamList([...paramList, { key: "", value: "" }]);
    const updateParam = (i: number, field: "key" | "value", val: string) => {
        const next = [...paramList];
        next[i] = { ...next[i], [field]: val };
        setParamList(next);
    };
    const removeParam = (i: number) => setParamList(paramList.filter((_, idx) => idx !== i));

    const knownParams = sourceParams[sourceType] ?? [];

    return (
        <Modal title={`${t("manage.editConfigParams")} — ${sourceType}`}>
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div>
                    <span style={{ fontSize: 13, color: "var(--text-dim)" }}>
                        {t("manage.configSourceType")}:{" "}
                        <strong style={{ color: "var(--accent)" }}>{sourceType}</strong>
                    </span>
                    {kindDescriptions?.[sourceType] && (
                        <div
                            style={{
                                fontSize: 12,
                                color: "var(--text-dim)",
                                fontStyle: "italic",
                                marginTop: 4,
                                lineHeight: 1.4,
                            }}
                        >
                            {kindDescriptions[sourceType]}
                        </div>
                    )}
                </div>
                <div>
                    <div style={{ marginBottom: 4 }}>
                        <span style={{ fontSize: 13, color: "var(--text-dim)" }}>
                            {t("manage.sourceParams")}
                        </span>
                    </div>
                    {paramList.map((p, i) => (
                        <ParamInputRow
                            key={i}
                            entry={p}
                            index={i}
                            knownParams={knownParams}
                            booleanParams={booleanParams}
                            numberParams={numberParams}
                            arrayParams={arrayParams}
                            choiceParams={choiceParams?.[sourceType]}
                            paramDescriptions={paramDescriptions?.[sourceType]}
                            onChange={updateParam}
                            onChangeSubEntry={(idx, si, field, val) => {
                                const next = [...paramList];
                                const sub = [...(next[idx].subEntries ?? [])];
                                sub[si] = { ...sub[si], [field]: val };
                                next[idx] = { ...next[idx], subEntries: sub };
                                setParamList(next);
                            }}
                            onAddSubEntry={(idx) => {
                                const next = [...paramList];
                                next[idx] = {
                                    ...next[idx],
                                    subEntries: [
                                        ...(next[idx].subEntries ?? []),
                                        { key: "", value: "" },
                                    ],
                                };
                                setParamList(next);
                            }}
                            onRemoveSubEntry={(idx, si) => {
                                const next = [...paramList];
                                const sub = [...(next[idx].subEntries ?? [])];
                                sub.splice(si, 1);
                                next[idx] = {
                                    ...next[idx],
                                    subEntries: sub.length > 0 ? sub : undefined,
                                };
                                setParamList(next);
                            }}
                            onRemove={removeParam}
                            t={t}
                        />
                    ))}
                    <button
                        onClick={addExtra}
                        style={{ fontSize: 11, padding: "2px 8px", marginTop: 4 }}
                    >
                        {t("manage.addParam")}
                    </button>
                </div>
                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
                    <button onClick={onClose} style={{ fontSize: 13 }}>
                        {t("common.cancel")}
                    </button>
                    <button
                        className="primary"
                        disabled={saving}
                        onClick={async () => {
                            setSaving(true);
                            const paramObj: Record<
                                string,
                                string | Record<string, string> | string[]
                            > = {};
                            paramList.forEach((p) => {
                                if (p.key.trim()) {
                                    if (p.subEntries) {
                                        const obj: Record<string, string> = {};
                                        p.subEntries.forEach((se) => {
                                            if (se.key.trim()) obj[se.key.trim()] = se.value.trim();
                                        });
                                        paramObj[p.key.trim()] = obj;
                                    } else if (p.arrayValues) {
                                        const vals = p.arrayValues
                                            .map((v) => v.trim())
                                            .filter((v) => v.length > 0);
                                        if (vals.length > 0) {
                                            paramObj[p.key.trim()] = vals;
                                        }
                                    } else {
                                        paramObj[p.key.trim()] = p.value.trim();
                                    }
                                }
                            });
                            await onSave(paramObj);
                            onClose();
                        }}
                    >
                        {t("manage.save")}
                    </button>
                </div>
            </div>
        </Modal>
    );
}
