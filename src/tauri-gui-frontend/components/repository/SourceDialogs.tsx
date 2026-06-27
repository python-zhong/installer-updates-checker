import { useState, useEffect } from "react";
import { Modal } from "./BasicDialogs";
import { useSourceKinds } from "../../hooks/useSourceKinds";
import { ParamInputRow, ExtraParamFields } from "./SourceParamEditor";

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
    onSave: (kind: string, params: Record<string, string>) => void;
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
        choiceParams,
        paramDescriptions,
    } = useSourceKinds();

    const [costomNames, setCostomNames] = useState<string[]>([]);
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
                const names: string[] = (repo.costom_sources || []).map((cs: any) => cs.name);
                setCostomNames(names);
            } catch {}
        });
    }, []);

    const allKinds = [...kinds, ...costomNames];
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
        if (!costomNames.includes(kind)) return;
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
    }, [kind, sourceParams, costomNames]);

    const [params, setParams] = useState<
        { key: string; value: string; subEntries?: { key: string; value: string }[] }[]
    >(
        (sourceParams[allKinds[0] ?? ""] ?? []).map((k) =>
            objectParams.has(k) ? { key: k, value: "", subEntries: [] } : { key: k, value: "" },
        ),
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
            src.map((k) =>
                objectParams.has(k) ? { key: k, value: "", subEntries: [] } : { key: k, value: "" },
            ),
        );
        setExtraParams([]);
    }, [kind, sourceParams, objectParams, customSourceBase, customParams]);

    const addExtra = () => setExtraParams([...extraParams, { key: "", value: "" }]);
    const updateExtra = (i: number, field: "key" | "value", val: string) => {
        const next = [...extraParams];
        next[i] = { ...next[i], [field]: val };
        setExtraParams(next);
    };
    const removeExtra = (i: number) => setExtraParams(extraParams.filter((_, idx) => idx !== i));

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

    const unfilled = [
        ...params
            .filter((p) => (requiredParams[effectiveKind] ?? []).includes(p.key) && !p.value.trim())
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
                                    t={t}
                                />
                            ))}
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
                            const paramObj: Record<string, string | Record<string, string>> = {};
                            params.forEach((p) => {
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
    onSave: (kind: string, params: Record<string, string | Record<string, string>>) => void;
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
        choiceParams,
        paramDescriptions,
    } = useSourceKinds();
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
        { key: string; value: string; subEntries?: { key: string; value: string }[] }[]
    >(() => {
        const known = sourceParams[kind] ?? [];
        const entries: {
            key: string;
            value: string;
            subEntries?: { key: string; value: string }[];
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
            if (k === "description") continue;
            if (!seen.has(k)) {
                if (typeof v === "object" && v !== null && !Array.isArray(v)) {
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

    const unfilled = [
        ...paramList
            .filter((p) => (requiredParams[effectiveKind] ?? []).includes(p.key) && !p.value.trim())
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
                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
                    <button onClick={onClose} style={{ fontSize: 13 }}>
                        {t("common.cancel")}
                    </button>
                    <button
                        className="primary"
                        disabled={saving || unfilled.length > 0}
                        onClick={async () => {
                            setSaving(true);
                            const paramObj: Record<string, string | Record<string, string>> = {};
                            paramList.forEach((p) => {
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
                            if (sourceDescription.trim()) {
                                paramObj.description = sourceDescription.trim();
                            }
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
