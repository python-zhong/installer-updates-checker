import { useState, useEffect } from "react";
import { Modal } from "./BasicDialogs";
import { useSourceKinds } from "../../hooks/useSourceKinds";
import { ParamInputRow, ExtraParamFields } from "./SourceParamEditor";

// ── Download entry types ───────────────────────────────────────────────────

interface DownloadEntryInput {
    url?: string;
    url_raw?: string;
    glob?: string;
    prefix_type?: string;
    description?: string;
}

const PREFIX_TYPE_CHOICES = [
    { value: "", label: "(none)" },
    { value: "release-download", label: "release-download" },
    { value: "tag-archive", label: "tag-archive" },
    { value: "commit-archive", label: "commit-archive" },
    { value: "repo-raw", label: "repo-raw" },
    { value: "repo-raw-branch", label: "repo-raw-branch" },
    { value: "sf-download", label: "sf-download" },
    { value: "url", label: "url" },
];

const SPECIAL_TEMPLATES = ["{json:<path>}", "{re:<pattern>}", "{sel:<css>}", "{sel:<css>@<attr>}"];

// ── Add Source ─────────────────────────────────────────────────────────────

export function AddSourceDialog({
    swId,
    channelName,
    onSave,
    onClose,
    t,
    configDefaults,
}: {
    swId: string;
    channelName: string;
    onSave: (kind: string, params: Record<string, string | string[]>) => void;
    onClose: () => void;
    t: (key: string, vars?: Record<string, string>) => string;
    configDefaults?: Record<string, Record<string, unknown>>;
}) {
    const {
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
    } = useSourceKinds();

    const [customNames, setCustomNames] = useState<string[]>([]);
    const [customSourceBase, setCustomSourceBase] = useState<string | null>(null);
    const [customParams, setCustomParams] = useState<string[]>([]);
    const [customDefaults, setCustomDefaults] = useState<Record<string, string>>({});
    const [customArgs, setCustomArgs] = useState<string[]>([]);
    const [argDescriptions, setArgDescriptions] = useState<Record<string, string>>({});
    const [customSourceDesc, setCustomSourceDesc] = useState<string | null>(null);
    const [conditionals, setConditionals] = useState<
        Array<{ condition: string; arg: string; params: Record<string, string> }>
    >([]);

    useEffect(() => {
        import("@tauri-apps/api/core").then(async ({ invoke }) => {
            try {
                const json = await invoke<string>("get_repository_json");
                const repo = JSON.parse(json);
                const names: string[] = (repo.custom_sources || []).map((cs: any) => cs.name);
                setCustomNames(names);
            } catch {}
        });
    }, []);

    const allKinds = [...kinds, ...customNames];
    const [kind, setKind] = useState(allKinds[0]);

    // Sync kind when kinds finish loading after mount
    useEffect(() => {
        if (allKinds.length > 0 && kind === undefined) {
            setKind(allKinds[0]);
        }
    }, [allKinds, kind]);

    // Fetch base type for custom sources so descriptions/choices can be looked up
    useEffect(() => {
        if (sourceParams[kind]) {
            setCustomSourceBase(null);
            setCustomParams([]);
            setCustomDefaults({});
            setCustomArgs([]);
            setArgDescriptions({});
            setCustomSourceDesc(null);
            setConditionals([]);
            return;
        }
        if (!customNames.includes(kind)) return;
        import("@tauri-apps/api/core").then(async ({ invoke }) => {
            try {
                const info = JSON.parse(await invoke<string>("get_source_params_info", { kind }));
                setCustomSourceBase(info.base);
                setCustomParams(info.custom_params || []);
                setCustomDefaults(info.defaults || {});
                setCustomArgs(info.args || []);
                setArgDescriptions(info.arg_descriptions || {});
                setCustomSourceDesc(info.description || null);
                setConditionals(info.conditionals || []);
            } catch {}
        });
    }, [kind, sourceParams, customNames]);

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
    const [sourceDesc, setSourceDesc] = useState("");
    const [saving, setSaving] = useState(false);

    const kindDefaults = configDefaults?.[kind] ?? {};

    useEffect(() => {
        const baseParams =
            sourceParams[kind] ??
            (customSourceBase ? sourceParams[customSourceBase] : undefined) ??
            [];
        const src = [...baseParams, ...customParams.filter((k) => !baseParams.includes(k))];
        setParams(
            src.map((k) => {
                if (objectParams.has(k)) {
                    return { key: k, value: "", subEntries: [] };
                }
                if (arrayParams.has(k)) {
                    return { key: k, value: "", arrayValues: [""] };
                }
                return { key: k, value: "" };
            }),
        );
        setExtraParams([]);
    }, [kind, sourceParams, objectParams, arrayParams, customSourceBase, customParams]);

    const addExtra = () => setExtraParams([...extraParams, { key: "", value: "" }]);
    const updateExtra = (i: number, field: "key" | "value", val: string) => {
        const next = [...extraParams];
        next[i] = { ...next[i], [field]: val };
        setExtraParams(next);
    };
    const removeExtra = (i: number) => setExtraParams(extraParams.filter((_, idx) => idx !== i));

    const updateArrayItem = (i: number, ai: number, val: string) => {
        const next = [...params];
        const arr = [...(next[i].arrayValues ?? [""])];
        arr[ai] = val;
        next[i] = { ...next[i], arrayValues: arr };
        setParams(next);
    };
    const addArrayItem = (i: number) => {
        const next = [...params];
        next[i] = { ...next[i], arrayValues: [...(next[i].arrayValues ?? [""]), ""] };
        setParams(next);
    };
    const removeArrayItem = (i: number, ai: number) => {
        const next = [...params];
        const arr = (next[i].arrayValues ?? [""]).filter((_, idx) => idx !== ai);
        next[i] = { ...next[i], arrayValues: arr.length > 0 ? arr : [""] };
        setParams(next);
    };

    const effectiveKind = customSourceBase || kind;
    const effectiveKnownParams =
        sourceParams[kind] ??
        (customSourceBase ? [...(sourceParams[customSourceBase] ?? []), ...customParams] : []);

    // Determine which conditional params are triggered by filled args
    const activeConditionalParams = new Set<string>();
    for (const c of conditionals) {
        const argValue = params.find((p) => p.key === c.arg)?.value.trim();
        const argFilled = !!argValue;
        const met = c.condition === "arg-exists" ? argFilled : !argFilled;
        if (met) {
            Object.keys(c.params).forEach((k) => activeConditionalParams.add(k));
        }
    }

    // ── args / arg<n> mutual exclusivity ──
    const hasArgsFilled = params.some(
        (p) => p.key === "args" && (p.arrayValues ?? []).some((v) => v.trim().length > 0),
    );
    const hasArgN = extraParams.some((p) => /^arg\d+$/.test(p.key) && p.value.trim().length > 0);
    const hasArgNConflict = hasArgsFilled && hasArgN;

    const unfilled = [
        ...params
            .filter((p) => (requiredParams[effectiveKind] ?? []).includes(p.key))
            .filter((p) => {
                // `args` array param: check arrayValues, and accept arg<n> extra params as alternative
                if (p.key === "args" && arrayParams.has(p.key)) {
                    const argsOk = (p.arrayValues ?? []).some((v) => v.trim().length > 0);
                    const argNOk = extraParams.some(
                        (ep) => /^arg\d+$/.test(ep.key) && ep.value.trim().length > 0,
                    );
                    return !(argsOk || argNOk);
                }
                return !p.value.trim();
            })
            .filter((p) => !customDefaults[p.key])
            .filter((p) => !activeConditionalParams.has(p.key))
            .map((p) => p.key),
        ...customArgs.filter((a) => !params.find((p) => p.key === a)?.value.trim()),
    ];

    return (
        <Modal title={`${t("manage.addSource")} — ${channelName || swId}`}>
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
                        {t("manage.sourceKind")}
                    </label>
                    <select value={kind} onChange={(e) => setKind(e.target.value)}>
                        {allKinds.map((k) => (
                            <option key={k} value={k}>
                                {k}
                            </option>
                        ))}
                    </select>
                    {(kindDescriptions?.[kind] || customSourceDesc) && (
                        <div
                            style={{
                                fontSize: 12,
                                color: "var(--text-dim)",
                                fontStyle: "italic",
                                marginTop: 4,
                                lineHeight: 1.4,
                            }}
                        >
                            {kindDescriptions[kind] || customSourceDesc}
                        </div>
                    )}
                </div>
                <div>
                    <label
                        style={{
                            fontSize: 13,
                            color: "var(--text-dim)",
                            display: "block",
                            marginBottom: 4,
                        }}
                    >
                        {t("manage.description")}
                    </label>
                    <textarea
                        value={sourceDesc}
                        onChange={(e) => setSourceDesc(e.target.value)}
                        placeholder={t("dashboard.noDescription")}
                        className="input-sans"
                        rows={2}
                        style={{ fontSize: 13, padding: "4px 8px" }}
                    />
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
                                    knownParams={effectiveKnownParams}
                                    booleanParams={booleanParams}
                                    numberParams={numberParams}
                                    arrayParams={arrayParams}
                                    choiceParams={choiceParams?.[effectiveKind]}
                                    paramDescriptions={{
                                        ...(paramDescriptions?.[effectiveKind] ?? {}),
                                        ...argDescriptions,
                                    }}
                                    kindDefaults={kindDefaults}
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
                                    onChangeArray={updateArrayItem}
                                    onAddArrayItem={addArrayItem}
                                    onRemoveArrayItem={removeArrayItem}
                                    t={t}
                                />
                            ))}
                        </div>
                    )}
                    {channelName && hasArgNConflict && (
                        <div
                            style={{
                                fontSize: 11,
                                color: "var(--red)",
                                marginBottom: 6,
                                paddingLeft: 2,
                            }}
                        >
                            {t("manage.conflictArgsAndArgN")}
                        </div>
                    )}
                    {channelName && unfilled.length > 0 && (
                        <div
                            style={{
                                fontSize: 11,
                                color: "var(--red)",
                                marginBottom: 6,
                                paddingLeft: 2,
                            }}
                        >
                            {t("manage.unfilledParams", { params: unfilled.join(", ") })}
                        </div>
                    )}
                    <ExtraParamFields
                        extraParams={extraParams}
                        booleanParams={booleanParams}
                        numberParams={numberParams}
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
                        disabled={saving || unfilled.length > 0}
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
                                        if (Object.keys(obj).length > 0)
                                            paramObj[p.key.trim()] = obj;
                                    } else if (p.arrayValues) {
                                        const vals = p.arrayValues
                                            .map((v) => v.trim())
                                            .filter((v) => v.length > 0);
                                        if (vals.length > 0) {
                                            paramObj[p.key.trim()] = vals;
                                        }
                                    } else {
                                        if (p.value.trim() !== "")
                                            paramObj[p.key.trim()] = p.value.trim();
                                    }
                                }
                            });
                            extraParams.forEach((p) => {
                                if (p.key.trim()) {
                                    if (p.subEntries) {
                                        const obj: Record<string, string> = {};
                                        p.subEntries.forEach((se) => {
                                            if (se.key.trim()) obj[se.key.trim()] = se.value.trim();
                                        });
                                        if (Object.keys(obj).length > 0)
                                            paramObj[p.key.trim()] = obj;
                                    } else {
                                        if (p.value.trim() !== "")
                                            paramObj[p.key.trim()] = p.value.trim();
                                    }
                                }
                            });
                            if (sourceDesc.trim()) {
                                paramObj.description = sourceDesc.trim();
                            }
                            await onSave(kind, paramObj as any);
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

// ── Edit Source ────────────────────────────────────────────────────────────

export function EditSourceDialog({
    channelName,
    kind,
    params,
    swSources,
    onSave,
    onClose,
    t,
    configDefaults,
}: {
    swId: string;
    channelName: string;
    kind: string;
    params: Record<string, unknown>;
    swSources?: Record<string, Record<string, unknown>>;
    onSave: (
        kind: string,
        params: Record<string, string | Record<string, string> | string[]>,
        downloadEntries?: DownloadEntryInput[],
    ) => Promise<void>;
    onClose: () => void;
    t: (key: string, vars?: Record<string, string>) => string;
    configDefaults?: Record<string, Record<string, unknown>>;
}) {
    const {
        kindDescriptions,
        sourceParams,
        requiredParams,
        booleanParams,
        numberParams,
        objectParams,
        arrayParams,
        choiceParams,
        paramDescriptions,
        templateParams,
    } = useSourceKinds();
    const templateKeys = (templateParams[kind] ?? []).filter(
        (k) => k !== "description" && k !== "download" && k !== "download-url",
    );
    const [knownParams, setKnownParams] = useState<string[]>(sourceParams[kind] ?? []);
    const [customSourceBase, setCustomSourceBase] = useState<string | null>(null);
    const [customParams, setCustomParams] = useState<string[]>([]);
    const [customDefaults, setCustomDefaults] = useState<Record<string, string>>({});
    const [customArgs, setCustomArgs] = useState<string[]>([]);
    const [argDescriptions, setArgDescriptions] = useState<Record<string, string>>({});
    const [customSourceDesc, setCustomSourceDesc] = useState<string | null>(null);
    const [conditionals, setConditionals] = useState<
        Array<{ condition: string; arg: string; params: Record<string, string> }>
    >([]);
    const kindDefaults = configDefaults?.[kind] ?? {};
    const [sourceDescription, setSourceDescription] = useState<string>(() =>
        typeof params.description === "string" ? params.description : "",
    );
    // Initialize: known params (with existing values) + extra params not in known list
    // Skip "description" — it's a reserved meta key handled separately above
    const [paramList, setParamList] = useState<
        {
            key: string;
            value: string;
            subEntries?: { key: string; value: string }[];
            arrayValues?: string[];
        }[]
    >(() => {
        const known = sourceParams[kind] ?? [];
        const entries: {
            key: string;
            value: string;
            subEntries?: { key: string; value: string }[];
            arrayValues?: string[];
        }[] = [];
        const seen = new Set<string>();
        for (const k of known) {
            const v = params[k];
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
            } else if (typeof v === "object" && v !== null && !Array.isArray(v)) {
                entries.push({
                    key: k,
                    value: "",
                    subEntries: Object.entries(v).map(([sk, sv]) => ({
                        key: sk,
                        value: String(sv),
                    })),
                });
            } else {
                entries.push({ key: k, value: k in params ? String(params[k]) : "" });
            }
            seen.add(k);
        }
        for (const [k, v] of Object.entries(params)) {
            if (k === "description" || k === "download" || k === "download-url") continue;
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

    // ── Download entries (channel sources only) ──
    const initialDownloadEntries: DownloadEntryInput[] = (() => {
        if (!channelName) return [];
        const dl = params["download"];
        if (Array.isArray(dl)) {
            return dl.map((entry: any) => ({
                url: typeof entry.url === "string" ? entry.url : undefined,
                url_raw: typeof entry["url-raw"] === "string" ? entry["url-raw"] : undefined,
                glob: typeof entry.glob === "string" ? entry.glob : undefined,
                prefix_type:
                    typeof entry["prefix-type"] === "string" && entry["prefix-type"]
                        ? entry["prefix-type"]
                        : undefined,
                description:
                    typeof entry.description === "string" && entry.description
                        ? entry.description
                        : undefined,
            }));
        }
        return [];
    })();

    const [downloadEntries, setDownloadEntries] =
        useState<DownloadEntryInput[]>(initialDownloadEntries);
    const [showDownloadForm, setShowDownloadForm] = useState(false);
    const [editingDlIdx, setEditingDlIdx] = useState<number | null>(null);
    const [dlForm, setDlForm] = useState<DownloadEntryInput>({ url: "" });

    const resetDlForm = () => {
        setDlForm({ url: "" });
        setShowDownloadForm(false);
        setEditingDlIdx(null);
    };
    const startAddDownload = () => {
        setDlForm({ url: "" });
        setEditingDlIdx(null);
        setShowDownloadForm(true);
    };
    const startEditDownload = (idx: number) => {
        setDlForm({ ...downloadEntries[idx] });
        setEditingDlIdx(idx);
        setShowDownloadForm(true);
    };
    const saveDownloadEntry = () => {
        const entry: DownloadEntryInput = {};
        if (dlForm.url !== undefined) entry.url = dlForm.url.trim();
        else if (dlForm.url_raw !== undefined) entry.url_raw = dlForm.url_raw.trim();
        else if (dlForm.glob !== undefined) entry.glob = dlForm.glob.trim();
        if (dlForm.prefix_type) entry.prefix_type = dlForm.prefix_type;
        if (dlForm.description?.trim()) entry.description = dlForm.description.trim();
        if (!entry.url && !entry.url_raw && !entry.glob) return;

        if (editingDlIdx !== null)
            setDownloadEntries((prev) => prev.map((e, i) => (i === editingDlIdx ? entry : e)));
        else setDownloadEntries((prev) => [...prev, entry]);
        resetDlForm();
    };
    const deleteDownloadEntry = (idx: number) => {
        if (window.confirm(t("manage.confirmDeleteDownloadUrl")))
            setDownloadEntries((prev) => prev.filter((_, i) => i !== idx));
    };

    // Fetch params info for custom sources (fallback when not in built-in params)
    useEffect(() => {
        if (sourceParams[kind]) {
            setKnownParams(sourceParams[kind]);
            setCustomSourceBase(null);
            setCustomParams([]);
            setCustomDefaults({});
            setCustomArgs([]);
            setArgDescriptions({});
            setCustomSourceDesc(null);
            setConditionals([]);
            return;
        }
        (async () => {
            try {
                const { invoke } = await import("@tauri-apps/api/core");
                const info = JSON.parse(await invoke<string>("get_source_params_info", { kind }));
                setKnownParams(info.params);
                setCustomSourceBase(info.base);
                setCustomParams(info.custom_params || []);
                setCustomDefaults(info.defaults || {});
                setCustomArgs(info.args || []);
                setArgDescriptions(info.arg_descriptions || {});
                setCustomSourceDesc(info.description || null);
                setConditionals(info.conditionals || []);
            } catch {}
        })();
    }, [kind, sourceParams]);

    // Sync paramList when sourceParams loads after mount — rebuild with known first
    useEffect(() => {
        const known =
            sourceParams[kind] ?? (customSourceBase ? sourceParams[customSourceBase] : undefined);
        if (!known || known.length === 0) return;
        setParamList((prev) => {
            const knownSet = new Set(known.filter((k) => k !== "if"));
            const extra = prev.filter((p) => !knownSet.has(p.key));
            const knownEntries = known
                .filter((k) => k !== "if")
                .map((k) => {
                    const existing = prev.find((p) => p.key === k);
                    if (existing) return existing;
                    const v = params[k];
                    if (objectParams.has(k)) {
                        return {
                            key: k,
                            value: "",
                            subEntries:
                                typeof v === "object" && v !== null && !Array.isArray(v)
                                    ? Object.entries(v).map(([sk, sv]) => ({
                                          key: sk,
                                          value: String(sv),
                                      }))
                                    : [],
                        };
                    }
                    return { key: k, value: k in params ? String(params[k]) : "" };
                });
            return [...knownEntries, ...extra];
        });
    }, [kind, sourceParams, params, objectParams, customSourceBase]);

    const addParam = () => setParamList([...paramList, { key: "", value: "" }]);
    const updateParam = (i: number, field: "key" | "value", val: string) => {
        const next = [...paramList];
        next[i] = { ...next[i], [field]: val };
        setParamList(next);
    };
    const removeParam = (i: number) => setParamList(paramList.filter((_, idx) => idx !== i));

    const updateArrayItem = (i: number, ai: number, val: string) => {
        const next = [...paramList];
        const arr = [...(next[i].arrayValues ?? [""])];
        arr[ai] = val;
        next[i] = { ...next[i], arrayValues: arr };
        setParamList(next);
    };
    const addArrayItem = (i: number) => {
        const next = [...paramList];
        next[i] = { ...next[i], arrayValues: [...(next[i].arrayValues ?? [""]), ""] };
        setParamList(next);
    };
    const removeArrayItem = (i: number, ai: number) => {
        const next = [...paramList];
        const arr = (next[i].arrayValues ?? [""]).filter((_, idx) => idx !== ai);
        next[i] = { ...next[i], arrayValues: arr.length > 0 ? arr : [""] };
        setParamList(next);
    };

    const effectiveKind = customSourceBase || kind;
    const effectiveKnownParams = customSourceBase ? [...knownParams, ...customParams] : knownParams;

    // Determine which conditional params are triggered by filled args
    const activeConditionalParams = new Set<string>();
    for (const c of conditionals) {
        const argValue = paramList.find((p) => p.key === c.arg)?.value.trim();
        const argFilled = !!argValue;
        const met = c.condition === "arg-exists" ? argFilled : !argFilled;
        if (met) {
            Object.keys(c.params).forEach((k) => activeConditionalParams.add(k));
        }
    }

    // Values inherited from software-level sources (for unfilled check)
    const swKindParams = (swSources?.[kind] ?? {}) as Record<string, unknown>;

    // ── args / arg<n> mutual exclusivity ──
    const hasArgsFilled = paramList.some(
        (p) => p.key === "args" && (p.arrayValues ?? []).some((v) => v.trim().length > 0),
    );
    const hasArgN = paramList.some((p) => /^arg\d+$/.test(p.key) && p.value.trim().length > 0);
    const hasArgNConflict = hasArgsFilled && hasArgN;

    const unfilled = [
        ...paramList
            .filter((p) => (requiredParams[effectiveKind] ?? []).includes(p.key))
            .filter((p) => {
                // `args` array param: check arrayValues, and accept arg<n> params as alternative
                if (p.key === "args" && arrayParams.has(p.key)) {
                    const argsOk = (p.arrayValues ?? []).some((v) => v.trim().length > 0);
                    const argNOk = paramList.some(
                        (ep) => /^arg\d+$/.test(ep.key) && ep.value.trim().length > 0,
                    );
                    // Also check inherited sw-level arg<n> params
                    const swArgNOk = Object.keys(swKindParams).some(
                        (k) =>
                            /^arg\d+$/.test(k) &&
                            typeof swKindParams[k] === "string" &&
                            (swKindParams[k] as string).trim(),
                    );
                    return !(argsOk || argNOk || swArgNOk);
                }
                return !p.value.trim();
            })
            .filter((p) => !customDefaults[p.key])
            .filter((p) => !activeConditionalParams.has(p.key))
            .filter(
                (p) =>
                    !(
                        typeof swKindParams[p.key] === "string" &&
                        (swKindParams[p.key] as string).trim()
                    ),
            )
            .map((p) => p.key),
        ...customArgs.filter(
            (a) =>
                !paramList.find((p) => p.key === a)?.value.trim() &&
                !(typeof swKindParams[a] === "string" && (swKindParams[a] as string).trim()),
        ),
    ];

    return (
        <Modal
            title={`${t("manage.editSource")} — ${kind}` + (channelName ? ` (${channelName})` : "")}
        >
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div>
                    <span style={{ fontSize: 13, color: "var(--text-dim)" }}>
                        {t("manage.sourceKind")}:{" "}
                        <strong style={{ color: "var(--accent)" }}>{kind}</strong>
                    </span>
                    {(kindDescriptions?.[kind] || customSourceDesc) && (
                        <div
                            style={{
                                fontSize: 12,
                                color: "var(--text-dim)",
                                fontStyle: "italic",
                                marginTop: 4,
                                lineHeight: 1.4,
                            }}
                        >
                            {kindDescriptions[kind] || customSourceDesc}
                        </div>
                    )}
                </div>
                <div>
                    <label
                        style={{
                            fontSize: 13,
                            color: "var(--text-dim)",
                            display: "block",
                            marginBottom: 4,
                        }}
                    >
                        {t("manage.description")}
                    </label>
                    <textarea
                        value={sourceDescription}
                        onChange={(e) => setSourceDescription(e.target.value)}
                        placeholder={t("dashboard.noDescription")}
                        className="input-sans"
                        rows={2}
                        style={{ fontSize: 13, padding: "4px 8px" }}
                    />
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
                    {paramList.map((p, i) => (
                        <ParamInputRow
                            key={i}
                            entry={p}
                            index={i}
                            knownParams={effectiveKnownParams}
                            booleanParams={booleanParams}
                            numberParams={numberParams}
                            arrayParams={arrayParams}
                            choiceParams={choiceParams?.[effectiveKind]}
                            paramDescriptions={{
                                ...(paramDescriptions?.[effectiveKind] ?? {}),
                                ...argDescriptions,
                            }}
                            kindDefaults={kindDefaults}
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
                            onChangeArray={updateArrayItem}
                            onAddArrayItem={addArrayItem}
                            onRemoveArrayItem={removeArrayItem}
                            onRemove={removeParam}
                            t={t}
                        />
                    ))}
                    <button
                        onClick={addParam}
                        style={{ fontSize: 11, padding: "2px 8px", marginTop: 4 }}
                    >
                        {t("manage.addParam")}
                    </button>
                    {channelName && hasArgNConflict && (
                        <div
                            style={{
                                fontSize: 11,
                                color: "var(--red)",
                                marginTop: 4,
                                marginBottom: 2,
                                paddingLeft: 2,
                            }}
                        >
                            {t("manage.conflictArgsAndArgN")}
                        </div>
                    )}
                    {channelName && unfilled.length > 0 && (
                        <div
                            style={{
                                fontSize: 11,
                                color: "var(--red)",
                                marginTop: 4,
                                marginBottom: 2,
                                paddingLeft: 2,
                            }}
                        >
                            {t("manage.unfilledParams", { params: unfilled.join(", ") })}
                        </div>
                    )}
                </div>

                {/* ── Download URLs (channel sources only) ── */}
                {channelName && (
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
                                {t("manage.downloadUrls")}
                                {downloadEntries.length > 0 && ` (${downloadEntries.length})`}
                            </span>
                            {!showDownloadForm && (
                                <button
                                    onClick={startAddDownload}
                                    style={{ fontSize: 11, padding: "2px 8px" }}
                                >
                                    {t("manage.addDownloadUrl")}
                                </button>
                            )}
                        </div>

                        {downloadEntries.length === 0 && !showDownloadForm && (
                            <p
                                style={{
                                    fontSize: 12,
                                    color: "var(--text-dim)",
                                    fontStyle: "italic",
                                    marginBottom: 4,
                                }}
                            >
                                {t("manage.noDownloadUrls")}
                            </p>
                        )}

                        {/* Entry list */}
                        {downloadEntries.map((entry, idx) => (
                            <div
                                key={idx}
                                style={{
                                    display: "flex",
                                    alignItems: "center",
                                    gap: 6,
                                    marginBottom: 3,
                                    fontSize: 12,
                                    padding: "4px 8px",
                                    background: "var(--bg)",
                                    borderRadius: 4,
                                }}
                            >
                                <span
                                    style={{
                                        fontFamily: "var(--font-mono)",
                                        fontSize: 10,
                                        padding: "1px 5px",
                                        borderRadius: 3,
                                        fontWeight: 600,
                                        color: "#fff",
                                        flexShrink: 0,
                                        background: entry.url
                                            ? "var(--accent)"
                                            : entry.url_raw
                                              ? "var(--green)"
                                              : "var(--purple)",
                                    }}
                                >
                                    {entry.url ? "URL" : entry.url_raw ? "RAW" : "GLOB"}
                                </span>
                                <span
                                    style={{
                                        flex: 1,
                                        fontFamily: "var(--font-mono)",
                                        fontSize: 11,
                                        overflow: "hidden",
                                        textOverflow: "ellipsis",
                                        whiteSpace: "nowrap",
                                    }}
                                    title={entry.url || entry.url_raw || entry.glob || ""}
                                >
                                    {entry.url || entry.url_raw || entry.glob}
                                </span>
                                {entry.prefix_type && (
                                    <span
                                        style={{
                                            fontSize: 10,
                                            color: "var(--text-dim)",
                                            flexShrink: 0,
                                        }}
                                    >
                                        [{entry.prefix_type}]
                                    </span>
                                )}
                                {entry.description && (
                                    <span
                                        style={{
                                            fontSize: 10,
                                            color: "var(--text-dim)",
                                            fontStyle: "italic",
                                            flexShrink: 0,
                                            maxWidth: 100,
                                            overflow: "hidden",
                                            textOverflow: "ellipsis",
                                            whiteSpace: "nowrap",
                                        }}
                                        title={entry.description}
                                    >
                                        {entry.description}
                                    </span>
                                )}
                                <button
                                    onClick={() => startEditDownload(idx)}
                                    style={{
                                        fontSize: 10,
                                        padding: "1px 5px",
                                        background: "transparent",
                                        color: "var(--yellow)",
                                    }}
                                >
                                    {t("common.edit")}
                                </button>
                                <button
                                    onClick={() => deleteDownloadEntry(idx)}
                                    style={{
                                        fontSize: 10,
                                        padding: "1px 5px",
                                        background: "transparent",
                                        color: "var(--red)",
                                    }}
                                >
                                    ×
                                </button>
                            </div>
                        ))}

                        {/* Inline add/edit form */}
                        {showDownloadForm && (
                            <div
                                style={{
                                    background: "var(--surface)",
                                    borderRadius: 6,
                                    padding: 8,
                                    marginBottom: 4,
                                    display: "flex",
                                    flexDirection: "column",
                                    gap: 6,
                                }}
                            >
                                {/* Type selector */}
                                <div
                                    style={{
                                        display: "flex",
                                        gap: 6,
                                        alignItems: "center",
                                    }}
                                >
                                    <label
                                        style={{
                                            fontSize: 11,
                                            color: "var(--text-dim)",
                                            width: 56,
                                            flexShrink: 0,
                                        }}
                                    >
                                        {t("manage.downloadUrlType")}
                                    </label>
                                    <select
                                        value={
                                            dlForm.url !== undefined
                                                ? "url"
                                                : dlForm.url_raw !== undefined
                                                  ? "url-raw"
                                                  : "glob"
                                        }
                                        onChange={(e) => {
                                            const t = e.target.value;
                                            setDlForm({
                                                url: t === "url" ? (dlForm.url ?? "") : undefined,
                                                url_raw:
                                                    t === "url-raw"
                                                        ? (dlForm.url_raw ?? "")
                                                        : undefined,
                                                glob:
                                                    t === "glob" ? (dlForm.glob ?? "") : undefined,
                                                prefix_type:
                                                    t === "url" ? dlForm.prefix_type : undefined,
                                                description: dlForm.description,
                                            });
                                        }}
                                        style={{
                                            fontSize: 12,
                                            padding: "2px 6px",
                                            flex: 1,
                                        }}
                                    >
                                        <option value="url">url</option>
                                        <option value="url-raw">url-raw</option>
                                        <option value="glob">glob</option>
                                    </select>
                                </div>

                                {/* Value input */}
                                <div
                                    style={{
                                        display: "flex",
                                        gap: 6,
                                        alignItems: "center",
                                    }}
                                >
                                    <label
                                        style={{
                                            fontSize: 11,
                                            color: "var(--text-dim)",
                                            width: 56,
                                            flexShrink: 0,
                                        }}
                                    >
                                        {t("manage.downloadUrlValue")}
                                    </label>
                                    <input
                                        id="dl-value-input"
                                        value={dlForm.url ?? dlForm.url_raw ?? dlForm.glob ?? ""}
                                        onChange={(e) => {
                                            const v = e.target.value;
                                            setDlForm((prev) => {
                                                if (prev.url !== undefined)
                                                    return { ...prev, url: v };
                                                if (prev.url_raw !== undefined)
                                                    return { ...prev, url_raw: v };
                                                return { ...prev, glob: v };
                                            });
                                        }}
                                        style={{
                                            flex: 1,
                                            fontSize: 12,
                                            padding: "3px 6px",
                                            fontFamily: "var(--font-mono)",
                                        }}
                                        placeholder={
                                            dlForm.url !== undefined
                                                ? "file-{version}.exe"
                                                : dlForm.url_raw !== undefined
                                                  ? "https://..."
                                                  : "*-x64.zip"
                                        }
                                    />
                                </div>

                                {/* Template chips (url type only) */}
                                {dlForm.url !== undefined && (
                                    <div>
                                        <span
                                            style={{
                                                fontSize: 10,
                                                color: "var(--text-dim)",
                                            }}
                                        >
                                            {t("manage.downloadUrlTemplateHints")}
                                        </span>
                                        <div
                                            style={{
                                                display: "flex",
                                                flexWrap: "wrap",
                                                gap: 3,
                                                marginTop: 2,
                                            }}
                                        >
                                            <button
                                                key="version"
                                                onClick={() => {
                                                    const input = document.getElementById(
                                                        "dl-value-input",
                                                    ) as HTMLInputElement;
                                                    if (!input) return;
                                                    const start =
                                                        input.selectionStart ?? input.value.length;
                                                    const end = input.selectionEnd ?? start;
                                                    const ph = "{version}";
                                                    const newVal =
                                                        input.value.slice(0, start) +
                                                        ph +
                                                        input.value.slice(end);
                                                    setDlForm((prev) => ({
                                                        ...prev,
                                                        url: newVal,
                                                    }));
                                                    setTimeout(() => {
                                                        input.focus();
                                                        input.setSelectionRange(
                                                            start + ph.length,
                                                            start + ph.length,
                                                        );
                                                    }, 0);
                                                }}
                                                style={{
                                                    fontSize: 10,
                                                    padding: "1px 5px",
                                                    background: "var(--bg)",
                                                    color: "var(--accent)",
                                                    fontFamily: "var(--font-mono)",
                                                    cursor: "pointer",
                                                }}
                                                title="Insert {version}"
                                            >
                                                {"{version}"}
                                            </button>
                                            {templateKeys.map((k) => (
                                                <button
                                                    key={k}
                                                    onClick={() => {
                                                        const input = document.getElementById(
                                                            "dl-value-input",
                                                        ) as HTMLInputElement;
                                                        if (!input) return;
                                                        const start =
                                                            input.selectionStart ??
                                                            input.value.length;
                                                        const end = input.selectionEnd ?? start;
                                                        const ph = `{${k}}`;
                                                        const newVal =
                                                            input.value.slice(0, start) +
                                                            ph +
                                                            input.value.slice(end);
                                                        setDlForm((prev) => ({
                                                            ...prev,
                                                            url: newVal,
                                                        }));
                                                        setTimeout(() => {
                                                            input.focus();
                                                            input.setSelectionRange(
                                                                start + ph.length,
                                                                start + ph.length,
                                                            );
                                                        }, 0);
                                                    }}
                                                    style={{
                                                        fontSize: 10,
                                                        padding: "1px 5px",
                                                        background: "var(--bg)",
                                                        color: "var(--accent)",
                                                        fontFamily: "var(--font-mono)",
                                                        cursor: "pointer",
                                                    }}
                                                    title={`Insert {${k}}`}
                                                >
                                                    {`{${k}}`}
                                                </button>
                                            ))}
                                        </div>
                                    </div>
                                )}

                                {/* Special syntax hints (url type only) */}
                                {dlForm.url !== undefined && (
                                    <div>
                                        <span
                                            style={{
                                                fontSize: 10,
                                                color: "var(--text-dim)",
                                            }}
                                        >
                                            {t("manage.downloadUrlSpecialHints")}
                                        </span>
                                        <span
                                            style={{
                                                fontSize: 10,
                                                fontFamily: "var(--font-mono)",
                                                color: "var(--text-dim)",
                                                marginLeft: 4,
                                            }}
                                        >
                                            {SPECIAL_TEMPLATES.join("  ")}
                                        </span>
                                    </div>
                                )}

                                {/* Glob hint (glob type only) */}
                                {dlForm.glob !== undefined && (
                                    <div
                                        style={{
                                            fontSize: 10,
                                            color: "var(--text-dim)",
                                            fontStyle: "italic",
                                        }}
                                    >
                                        {t("manage.downloadUrlGlobHint")}
                                    </div>
                                )}

                                {/* Prefix type (url type only) */}
                                {dlForm.url !== undefined && (
                                    <div
                                        style={{
                                            display: "flex",
                                            gap: 6,
                                            alignItems: "center",
                                        }}
                                    >
                                        <label
                                            style={{
                                                fontSize: 11,
                                                color: "var(--text-dim)",
                                                width: 56,
                                                flexShrink: 0,
                                            }}
                                        >
                                            {t("manage.downloadUrlPrefixType")}
                                        </label>
                                        <select
                                            value={dlForm.prefix_type ?? ""}
                                            onChange={(e) =>
                                                setDlForm({
                                                    ...dlForm,
                                                    prefix_type: e.target.value || undefined,
                                                })
                                            }
                                            style={{
                                                flex: 1,
                                                fontSize: 12,
                                                padding: "2px 6px",
                                            }}
                                        >
                                            {PREFIX_TYPE_CHOICES.map((p) => (
                                                <option key={p.value} value={p.value}>
                                                    {p.label}
                                                </option>
                                            ))}
                                        </select>
                                    </div>
                                )}

                                {/* Description */}
                                <div
                                    style={{
                                        display: "flex",
                                        gap: 6,
                                        alignItems: "center",
                                    }}
                                >
                                    <label
                                        style={{
                                            fontSize: 11,
                                            color: "var(--text-dim)",
                                            width: 56,
                                            flexShrink: 0,
                                        }}
                                    >
                                        {t("manage.downloadUrlDescription")}
                                    </label>
                                    <input
                                        value={dlForm.description ?? ""}
                                        onChange={(e) =>
                                            setDlForm({
                                                ...dlForm,
                                                description: e.target.value || undefined,
                                            })
                                        }
                                        className="input-sans"
                                        style={{
                                            flex: 1,
                                            fontSize: 12,
                                            padding: "3px 6px",
                                        }}
                                        placeholder={t("dashboard.noDescription")}
                                    />
                                </div>

                                {/* Form buttons */}
                                <div
                                    style={{
                                        display: "flex",
                                        gap: 6,
                                        justifyContent: "flex-end",
                                    }}
                                >
                                    <button
                                        onClick={resetDlForm}
                                        style={{
                                            fontSize: 11,
                                            padding: "2px 8px",
                                        }}
                                    >
                                        {t("common.cancel")}
                                    </button>
                                    <button
                                        className="primary"
                                        disabled={!(dlForm.url || dlForm.url_raw || dlForm.glob)}
                                        onClick={saveDownloadEntry}
                                        style={{
                                            fontSize: 11,
                                            padding: "2px 8px",
                                        }}
                                    >
                                        {editingDlIdx !== null
                                            ? t("manage.save")
                                            : t("manage.addDownloadUrl")}
                                    </button>
                                </div>
                            </div>
                        )}
                    </div>
                )}

                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
                    <button onClick={onClose} style={{ fontSize: 13 }}>
                        {t("common.cancel")}
                    </button>
                    <button
                        className="primary"
                        disabled={saving || unfilled.length > 0}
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
                                        if (Object.keys(obj).length > 0)
                                            paramObj[p.key.trim()] = obj;
                                    } else if (p.arrayValues) {
                                        const vals = p.arrayValues
                                            .map((v) => v.trim())
                                            .filter((v) => v.length > 0);
                                        if (vals.length > 0) {
                                            paramObj[p.key.trim()] = vals;
                                        }
                                    } else {
                                        if (p.value.trim() !== "")
                                            paramObj[p.key.trim()] = p.value.trim();
                                    }
                                }
                            });
                            if (sourceDescription.trim()) {
                                paramObj.description = sourceDescription.trim();
                            }
                            await onSave(kind, paramObj, channelName ? downloadEntries : undefined);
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
