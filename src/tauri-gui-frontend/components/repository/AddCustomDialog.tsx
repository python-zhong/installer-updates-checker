import { useState, useEffect } from "react";
import { Modal } from "./BasicDialogs";
import { useSourceKinds } from "../../hooks/useSourceKinds";
import { ParamInputRow, ExtraParamFields } from "./SourceParamEditor";
import { CustomSourceData } from "./SourceParamsTable";

function AddCustomDialog({
    initial,
    onSave,
    onClose,
    t,
}: {
    initial?: CustomSourceData;
    onSave: (
        name: string,
        base: string,
        description: string,
        args: { name: string; required: boolean; description?: string }[],
        params: Record<string, unknown>,
        newName?: string,
    ) => void;
    onClose: () => void;
    t: (key: string) => string;
}) {
    const {
        kinds,
        sourceParams,
        booleanParams,
        numberParams,
        objectParams,
        kindDescriptions,
        arrayParams,
        choiceParams,
        paramDescriptions,
    } = useSourceKinds();
    const originalName = initial?.name ?? "";
    const [name, setName] = useState(originalName);
    const [description, setDescription] = useState(initial?.description ?? "");
    const [base, setBase] = useState(initial?.base ?? kinds[0]);
    const [args, setArgs] = useState<{ name: string; required: boolean; description?: string }[]>(
        initial?.args ?? [],
    );

    // Sync base when kinds finish loading after mount
    useEffect(() => {
        if (kinds.length > 0 && base === undefined) {
            setBase(initial?.base ?? kinds[0]);
        }
    }, [kinds, base, initial]);

    const hasConditionalParams = initial?.params ? Array.isArray(initial.params.if) : false;

    const initKnown = (sourceParams[initial?.base ?? kinds[0]] ?? []).filter((k) => k !== "if");
    const initExtra = Object.entries(initial?.params ?? {}).filter(
        ([k]) => k !== "if" && !initKnown.includes(k),
    );
    const [params, setParams] = useState<
        { key: string; value: string; subEntries?: { key: string; value: string }[] }[]
    >(
        initKnown.map((k) => {
            const v = initial?.params?.[k];
            if (typeof v === "object" && v !== null && !Array.isArray(v)) {
                return {
                    key: k,
                    value: "",
                    subEntries: Object.entries(v).map(([sk, sv]) => ({
                        key: sk,
                        value: String(sv),
                    })),
                };
            }
            if (objectParams.has(k)) {
                return { key: k, value: "", subEntries: [] };
            }
            return { key: k, value: v !== undefined ? String(v) : "" };
        }),
    );
    const [extraParams, setExtraParams] = useState<
        { key: string; value: string; subEntries?: { key: string; value: string }[] }[]
    >(
        initExtra.map(([k, v]) => {
            if (typeof v === "object" && v !== null && !Array.isArray(v)) {
                return {
                    key: k,
                    value: "",
                    subEntries: Object.entries(v).map(([sk, sv]) => ({
                        key: sk,
                        value: String(sv),
                    })),
                };
            }
            return { key: k, value: String(v) };
        }),
    );
    const [saving, setSaving] = useState(false);

    const changeBase = (newBase: string) => {
        setBase(newBase);
    };

    const addArg = () => setArgs([...args, { name: "", required: false, description: "" }]);
    const updateArg = (
        i: number,
        field: "name" | "required" | "description",
        val: string | boolean,
    ) => {
        const next = [...args];
        next[i] = { ...next[i], [field]: val as never };
        setArgs(next);
    };
    const removeArg = (i: number) => setArgs(args.filter((_, idx) => idx !== i));
    const addExtra = () => setExtraParams([...extraParams, { key: "", value: "" }]);
    const updateExtra = (i: number, field: "key" | "value", val: string) => {
        const next = [...extraParams];
        next[i] = { ...next[i], [field]: val };
        setExtraParams(next);
    };
    const removeExtra = (i: number) => setExtraParams(extraParams.filter((_, idx) => idx !== i));

    // Sync params when base changes (or schemas finish loading after mount).
    useEffect(() => {
        const effectiveBase = base ?? kinds[0];
        if (!effectiveBase) return;
        const known = sourceParams[effectiveBase] ?? [];
        setParams(
            known
                .filter((k) => k !== "if")
                .map((k) => {
                    const existing = initial?.params?.[k];
                    if (
                        typeof existing === "object" &&
                        existing !== null &&
                        !Array.isArray(existing)
                    ) {
                        return {
                            key: k,
                            value: "",
                            subEntries: Object.entries(existing).map(([sk, sv]) => ({
                                key: sk,
                                value: String(sv),
                            })),
                        };
                    }
                    if (objectParams.has(k)) {
                        return { key: k, value: "", subEntries: [] };
                    }
                    return { key: k, value: existing !== undefined ? String(existing) : "" };
                }),
        );
        setExtraParams([]);
    }, [base, sourceParams, objectParams, kinds]);

    return (
        <Modal title={initial ? t("manage.editCustomSource") : t("manage.addCustomSource")}>
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                {hasConditionalParams && (
                    <div
                        style={{
                            background: "var(--surface)",
                            border: "1px solid var(--yellow)",
                            borderRadius: 6,
                            padding: "8px 12px",
                            fontSize: 12,
                            color: "var(--yellow)",
                        }}
                    >
                        This custom source has conditional parameters. Use the raw config editor for
                        full control.
                    </div>
                )}
                <div>
                    <label
                        style={{
                            fontSize: 13,
                            color: "var(--text-dim)",
                            display: "block",
                            marginBottom: 4,
                        }}
                    >
                        {t("manage.customName")}
                    </label>
                    <input
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        placeholder={t("manage.phSourceName")}
                    />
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
                        {t("manage.customBase")}
                    </label>
                    <select value={base} onChange={(e) => changeBase(e.target.value)}>
                        {kinds.map((k) => (
                            <option key={k} value={k}>
                                {k}
                            </option>
                        ))}
                    </select>
                    {kindDescriptions?.[base] && (
                        <div
                            style={{
                                fontSize: 12,
                                color: "var(--text-dim)",
                                fontStyle: "italic",
                                marginTop: 4,
                                lineHeight: 1.4,
                            }}
                        >
                            {kindDescriptions[base]}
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
                        value={description}
                        onChange={(e) => setDescription(e.target.value)}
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
                            {t("manage.args")}
                        </span>
                        <button onClick={addArg} style={{ fontSize: 11, padding: "2px 8px" }}>
                            {t("manage.addArg")}
                        </button>
                    </div>
                    {args.map((a, i) => (
                        <div
                            key={i}
                            style={{
                                display: "flex",
                                gap: 6,
                                marginBottom: 4,
                                alignItems: "center",
                            }}
                        >
                            <input
                                value={a.name}
                                onChange={(e) => updateArg(i, "name", e.target.value)}
                                placeholder={t("manage.argName")}
                                style={{ flex: 1, fontSize: 13, padding: "4px 8px" }}
                            />
                            <label
                                style={{
                                    fontSize: 12,
                                    display: "flex",
                                    alignItems: "center",
                                    gap: 4,
                                    whiteSpace: "nowrap",
                                }}
                            >
                                <input
                                    type="checkbox"
                                    checked={a.required}
                                    onChange={(e) => updateArg(i, "required", e.target.checked)}
                                />
                                {t("manage.argRequired")}
                            </label>
                            <textarea
                                value={a.description ?? ""}
                                onChange={(e) => updateArg(i, "description", e.target.value)}
                                placeholder={t("manage.argDescription")}
                                rows={2}
                                style={{
                                    flex: 1,
                                    fontSize: 12,
                                    padding: "3px 6px",
                                    resize: "vertical",
                                }}
                            />
                            <button
                                onClick={() => removeArg(i)}
                                style={{
                                    fontSize: 11,
                                    padding: "2px 8px",
                                    color: "var(--red)",
                                    background: "transparent",
                                }}
                            >
                                ×
                            </button>
                        </div>
                    ))}
                </div>
                <div>
                    <div style={{ marginBottom: 4 }}>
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
                                    knownParams={sourceParams[base] ?? []}
                                    booleanParams={booleanParams}
                                    numberParams={numberParams}
                                    arrayParams={arrayParams}
                                    choiceParams={choiceParams?.[base]}
                                    paramDescriptions={paramDescriptions?.[base]}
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
                        disabled={!name.trim() || saving}
                        onClick={async () => {
                            setSaving(true);
                            const paramObj: Record<string, unknown> = {};
                            params.forEach((p) => {
                                if (p.key.trim()) {
                                    if (p.subEntries) {
                                        const obj: Record<string, string> = {};
                                        p.subEntries.forEach((se) => {
                                            if (se.key.trim()) obj[se.key.trim()] = se.value.trim();
                                        });
                                        paramObj[p.key.trim()] = obj;
                                    } else {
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
                                        paramObj[p.key.trim()] = obj;
                                    } else {
                                        paramObj[p.key.trim()] = p.value.trim();
                                    }
                                }
                            });
                            if (hasConditionalParams) {
                                paramObj.if = initial!.params!.if;
                            }
                            const argsData = args.filter((a) => a.name.trim());
                            const newName =
                                initial && name.trim() !== originalName ? name.trim() : undefined;
                            await onSave(
                                originalName || name.trim(),
                                base,
                                description.trim(),
                                argsData,
                                paramObj,
                                newName,
                            );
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

export default AddCustomDialog;
