export interface ParamEntry {
    key: string;
    value: string;
    subEntries?: { key: string; value: string }[];
    arrayValues?: string[];
}

export function ParamInputRow({
    entry,
    index,
    knownParams,
    booleanParams,
    numberParams,
    arrayParams = new Set(),
    choiceParams,
    paramDescriptions,
    kindDefaults,
    onChange,
    onChangeSubEntry,
    onAddSubEntry,
    onRemoveSubEntry,
    onChangeArray,
    onAddArrayItem,
    onRemoveArrayItem,
    onRemove,
    t,
}: {
    entry: ParamEntry;
    index: number;
    knownParams: string[];
    booleanParams: Set<string>;
    numberParams: Set<string>;
    arrayParams: Set<string>;
    choiceParams?: Record<string, string[]>;
    paramDescriptions?: Record<string, string>;
    kindDefaults?: Record<string, unknown>;
    onChange: (index: number, field: "key" | "value", val: string) => void;
    onChangeSubEntry?: (
        index: number,
        subIndex: number,
        field: "key" | "value",
        val: string,
    ) => void;
    onAddSubEntry?: (index: number) => void;
    onRemoveSubEntry?: (index: number, subIndex: number) => void;
    onChangeArray?: (index: number, itemIndex: number, val: string) => void;
    onAddArrayItem?: (index: number) => void;
    onRemoveArrayItem?: (index: number, itemIndex: number) => void;
    onRemove?: (index: number) => void;
    t: (key: string, vars?: Record<string, string>) => string;
}) {
    const isKnown = knownParams.includes(entry.key);

    return (
        <div
            key={index}
            style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "flex-start" }}
        >
            {isKnown ? (
                <span
                    style={{
                        width: 140,
                        flexShrink: 0,
                        minWidth: 0,
                        fontSize: 13,
                        padding: "4px 8px",
                        fontFamily: "var(--font-mono)",
                        color: "var(--accent)",
                        background: "var(--bg)",
                        borderRadius: 4,
                    }}
                    title={paramDescriptions?.[entry.key] || undefined}
                >
                    {entry.key}
                </span>
            ) : (
                <input
                    value={entry.key}
                    onChange={(e) => onChange(index, "key", e.target.value)}
                    placeholder={t("manage.paramKey")}
                    style={{
                        width: 140,
                        flexShrink: 0,
                        minWidth: 0,
                        fontSize: 13,
                        padding: "4px 8px",
                    }}
                />
            )}
            {entry.subEntries ? (
                <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 3 }}>
                    {entry.subEntries.map((se, si) => (
                        <div key={si} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                            <input
                                value={se.key}
                                onChange={(e) =>
                                    onChangeSubEntry?.(index, si, "key", e.target.value)
                                }
                                placeholder={t("manage.paramKeyShort")}
                                style={{
                                    flex: 1,
                                    fontSize: 12,
                                    padding: "2px 6px",
                                    fontFamily: "var(--font-mono)",
                                }}
                            />
                            <input
                                value={se.value}
                                onChange={(e) =>
                                    onChangeSubEntry?.(index, si, "value", e.target.value)
                                }
                                placeholder={t("manage.paramValueShort")}
                                style={{ flex: 1, fontSize: 12, padding: "2px 6px" }}
                            />
                            <button
                                onClick={() => onRemoveSubEntry?.(index, si)}
                                style={{
                                    fontSize: 11,
                                    padding: "0 6px",
                                    color: "var(--red)",
                                    background: "transparent",
                                    lineHeight: "18px",
                                }}
                            >
                                ×
                            </button>
                        </div>
                    ))}
                    <button
                        onClick={() => onAddSubEntry?.(index)}
                        style={{ fontSize: 10, padding: "1px 6px", alignSelf: "flex-start" }}
                    >
                        +
                    </button>
                </div>
            ) : booleanParams.has(entry.key) ? (
                <label
                    style={{
                        flex: 1,
                        display: "flex",
                        alignItems: "center",
                        gap: 6,
                        fontSize: 13,
                        cursor: "pointer",
                    }}
                >
                    <input
                        type="checkbox"
                        checked={entry.value === "true"}
                        onChange={(e) =>
                            onChange(index, "value", e.target.checked ? "true" : "false")
                        }
                    />
                    {entry.value === "true" ? "true" : "false"}
                    {kindDefaults?.[entry.key] !== undefined && !entry.value.trim() && (
                        <span style={{ fontSize: 10, color: "var(--text-dim)" }}>
                            ({t("manage.default")}: {String(kindDefaults[entry.key])})
                        </span>
                    )}
                </label>
            ) : arrayParams.has(entry.key) ? (
                <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 3 }}>
                    {(entry.arrayValues ?? [""]).map((v, ai) => (
                        <div key={ai} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                            <input
                                value={v}
                                onChange={(e) => onChangeArray?.(index, ai, e.target.value)}
                                placeholder={t("manage.paramValue")}
                                style={{
                                    flex: 1,
                                    fontSize: 12,
                                    padding: "2px 6px",
                                    fontFamily: "var(--font-mono)",
                                }}
                            />
                            <button
                                onClick={() => onRemoveArrayItem?.(index, ai)}
                                style={{
                                    fontSize: 11,
                                    padding: "0 6px",
                                    color: "var(--red)",
                                    background: "transparent",
                                    lineHeight: "18px",
                                }}
                            >
                                ×
                            </button>
                        </div>
                    ))}
                    <button
                        onClick={() => onAddArrayItem?.(index)}
                        style={{ fontSize: 10, padding: "1px 6px", alignSelf: "flex-start" }}
                    >
                        +
                    </button>
                </div>
            ) : numberParams.has(entry.key) ? (
                <input
                    type="number"
                    min={0}
                    value={entry.value}
                    onChange={(e) => onChange(index, "value", e.target.value)}
                    placeholder={
                        kindDefaults?.[entry.key] !== undefined && !entry.value.trim()
                            ? `${t("manage.default")}: ${String(kindDefaults[entry.key])}`
                            : t("manage.paramValue")
                    }
                    style={{ flex: 1, fontSize: 13, padding: "4px 8px" }}
                />
            ) : choiceParams?.[entry.key] ? (
                <select
                    value={entry.value}
                    onChange={(e) => onChange(index, "value", e.target.value)}
                    style={{ flex: 1, fontSize: 13, padding: "4px 8px" }}
                >
                    <option value="">—</option>
                    {choiceParams[entry.key].map((c, i) => (
                        <option key={i} value={c}>
                            {c}
                        </option>
                    ))}
                </select>
            ) : (
                <input
                    value={entry.value}
                    onChange={(e) => onChange(index, "value", e.target.value)}
                    placeholder={
                        kindDefaults?.[entry.key] !== undefined && !entry.value.trim()
                            ? `${t("manage.default")}: ${String(kindDefaults[entry.key])}`
                            : t("manage.paramValue")
                    }
                    style={{ flex: 1, fontSize: 13, padding: "4px 8px" }}
                />
            )}
            {!isKnown && onRemove && (
                <button
                    onClick={() => onRemove(index)}
                    style={{
                        fontSize: 11,
                        padding: "2px 8px",
                        color: "var(--red)",
                        background: "transparent",
                    }}
                >
                    ×
                </button>
            )}
        </div>
    );
}

export function ExtraParamFields({
    extraParams,
    booleanParams,
    numberParams,
    typeAware,
    onUpdate,
    onRemove,
    onAdd,
    t,
}: {
    extraParams: { key: string; value: string; subEntries?: { key: string; value: string }[] }[];
    booleanParams: Set<string>;
    numberParams: Set<string>;
    typeAware?: boolean;
    onUpdate: (i: number, field: "key" | "value", val: string) => void;
    onRemove: (i: number) => void;
    onAdd: () => void;
    t: (key: string, vars?: Record<string, string>) => string;
}) {
    if (extraParams.length > 0) {
        return (
            <div style={{ marginBottom: 4 }}>
                <span style={{ fontSize: 11, color: "var(--text-dim)", fontWeight: 600 }}>
                    {t("manage.extraParams")}:
                </span>
                {extraParams.map((p, i) => (
                    <div
                        key={i}
                        style={{ display: "flex", gap: 6, marginBottom: 4, alignItems: "center" }}
                    >
                        <input
                            value={p.key}
                            onChange={(e) => onUpdate(i, "key", e.target.value)}
                            placeholder={t("manage.paramKey")}
                            style={{
                                width: 140,
                                flexShrink: 0,
                                minWidth: 0,
                                fontSize: 13,
                                padding: "4px 8px",
                            }}
                        />
                        {typeAware !== false && booleanParams.has(p.key) ? (
                            <label
                                style={{
                                    flex: 1,
                                    display: "flex",
                                    alignItems: "center",
                                    gap: 6,
                                    fontSize: 13,
                                    cursor: "pointer",
                                }}
                            >
                                <input
                                    type="checkbox"
                                    checked={p.value === "true"}
                                    onChange={(e) =>
                                        onUpdate(i, "value", e.target.checked ? "true" : "false")
                                    }
                                />
                                {p.value === "true" ? "true" : "false"}
                            </label>
                        ) : typeAware !== false && numberParams.has(p.key) ? (
                            <input
                                type="number"
                                min={0}
                                value={p.value}
                                onChange={(e) => onUpdate(i, "value", e.target.value)}
                                placeholder={t("manage.paramValue")}
                                style={{ flex: 1, fontSize: 13, padding: "4px 8px" }}
                            />
                        ) : (
                            <input
                                value={p.value}
                                onChange={(e) => onUpdate(i, "value", e.target.value)}
                                placeholder={t("manage.paramValue")}
                                style={{ flex: 1, fontSize: 13, padding: "4px 8px" }}
                            />
                        )}
                        <button
                            onClick={() => onRemove(i)}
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
                <button onClick={onAdd} style={{ fontSize: 11, padding: "2px 8px" }}>
                    {t("manage.addParam")}
                </button>
            </div>
        );
    }
    return (
        <button onClick={onAdd} style={{ fontSize: 11, padding: "2px 8px" }}>
            {t("manage.addParam")}
        </button>
    );
}
