import { useState } from "react";
import { CustomSourceData } from "./SourceParamsTable";
import { Modal } from "./BasicDialogs";

// ── Condition Dialog ───────────────────────────────────────────────────────

function ConditionDialog({
    customSourceName,
    initial,
    onSave,
    onClose,
    t,
}: {
    customSourceName: string;
    initial?: { condition: string; arg: string; params?: Record<string, string> };
    onSave: (arg: string, condition: string, params: Record<string, string>) => Promise<void>;
    onClose: () => void;
    t: (key: string, vars?: Record<string, string | number>) => string;
}) {
    const [arg, setArg] = useState(initial?.arg ?? "");
    const [condition, setCondition] = useState(initial?.condition ?? "exists");
    const [params, setParams] = useState<{ key: string; value: string }[]>(
        Object.entries(initial?.params ?? {}).map(([k, v]) => ({ key: k, value: v })),
    );
    const [saving, setSaving] = useState(false);

    const addParam = () => setParams([...params, { key: "", value: "" }]);
    const updateParam = (i: number, field: "key" | "value", val: string) => {
        const next = [...params];
        next[i] = { ...next[i], [field]: val };
        setParams(next);
    };
    const removeParam = (i: number) => setParams(params.filter((_, idx) => idx !== i));

    const CONDITION_TYPES = ["arg-exists", "arg-not-exist"];

    return (
        <Modal
            title={`${initial ? t("manage.editCondition") : t("manage.addCondition")} — ${customSourceName}`}
        >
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
                        {t("manage.conditionArg")}
                    </label>
                    <input
                        value={arg}
                        onChange={(e) => setArg(e.target.value)}
                        placeholder={t("manage.phArgName")}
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
                        {t("manage.conditionType")}
                    </label>
                    <select value={condition} onChange={(e) => setCondition(e.target.value)}>
                        {CONDITION_TYPES.map((ct) => (
                            <option key={ct} value={ct}>
                                {ct}
                            </option>
                        ))}
                    </select>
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
                            {t("manage.conditionParams")}
                        </span>
                        <button onClick={addParam} style={{ fontSize: 11, padding: "2px 8px" }}>
                            +
                        </button>
                    </div>
                    {params.map((p, i) => (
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
                                value={p.key}
                                onChange={(e) => updateParam(i, "key", e.target.value)}
                                placeholder={t("manage.paramKey")}
                                style={{
                                    flex: 1,
                                    fontSize: 12,
                                    padding: "3px 6px",
                                    fontFamily: "var(--font-mono)",
                                }}
                            />
                            <input
                                value={p.value}
                                onChange={(e) => updateParam(i, "value", e.target.value)}
                                placeholder={t("manage.paramValue")}
                                style={{ flex: 2, fontSize: 12, padding: "3px 6px" }}
                            />
                            <button
                                onClick={() => removeParam(i)}
                                style={{
                                    fontSize: 11,
                                    padding: "0 6px",
                                    color: "var(--red)",
                                    background: "transparent",
                                }}
                            >
                                ×
                            </button>
                        </div>
                    ))}
                </div>
                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
                    <button onClick={onClose} style={{ fontSize: 13 }}>
                        {t("common.cancel")}
                    </button>
                    <button
                        className="primary"
                        disabled={!arg.trim() || !condition.trim() || saving}
                        onClick={async () => {
                            setSaving(true);
                            const paramObj: Record<string, string> = {};
                            params.forEach((p) => {
                                if (p.key.trim()) paramObj[p.key.trim()] = p.value.trim();
                            });
                            await onSave(arg.trim(), condition.trim(), paramObj);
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

// ── Custom Card ────────────────────────────────────────────────────────────

function CustomCard({
    cs,
    index,
    total,
    onMoveUp,
    onMoveDown,
    onEdit,
    onDelete,
    callCmd,
    t,
}: {
    cs: CustomSourceData;
    index: number;
    total: number;
    onMoveUp: () => void;
    onMoveDown: () => void;
    onEdit: () => void;
    onDelete: () => void;
    callCmd: (cmd: string, args: Record<string, unknown>) => Promise<void>;
    t: (key: string, vars?: Record<string, string | number>) => string;
}) {
    const [addingArg, setAddingArg] = useState(false);
    const [newArgName, setNewArgName] = useState("");
    const [newArgRequired, setNewArgRequired] = useState(false);
    const [showConditionDialog, setShowConditionDialog] = useState(false);
    const [editingCondition, setEditingCondition] = useState<{
        arg: string;
        condition: string;
    } | null>(null);

    const conditions = cs.params?.if
        ? (cs.params.if as { condition: string; arg: string; params?: Record<string, string> }[])
        : null;

    return (
        <div style={{ background: "var(--surface)", borderRadius: 8, padding: 12 }}>
            <div
                style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    marginBottom:
                        (cs.args && cs.args.length > 0) || (conditions && conditions.length > 0)
                            ? 8
                            : 0,
                }}
            >
                <div>
                    <span style={{ fontWeight: 600, fontSize: 14 }}>{cs.name}</span>
                    <span style={{ color: "var(--text-dim)", fontSize: 13, marginLeft: 8 }}>
                        ({t("manage.customBase")}: {cs.base})
                    </span>
                    {cs.description && (
                        <div
                            style={{
                                fontSize: 12,
                                color: "var(--text-dim)",
                                fontStyle: "italic",
                                marginTop: 2,
                            }}
                        >
                            {cs.description}
                        </div>
                    )}
                </div>
                <div style={{ display: "flex", gap: 6 }}>
                    <button
                        onClick={onMoveUp}
                        disabled={index === 0}
                        style={{ fontSize: 12, padding: "2px 8px", opacity: index === 0 ? 0.6 : 1 }}
                    >
                        ↑
                    </button>
                    <button
                        onClick={onMoveDown}
                        disabled={index === total - 1}
                        style={{
                            fontSize: 12,
                            padding: "2px 8px",
                            opacity: index === total - 1 ? 0.6 : 1,
                        }}
                    >
                        ↓
                    </button>
                    <button onClick={onEdit} style={{ fontSize: 12, padding: "4px 10px" }}>
                        {t("common.edit")}
                    </button>
                    <button
                        onClick={onDelete}
                        style={{ fontSize: 12, padding: "4px 10px", color: "var(--red)" }}
                    >
                        {t("manage.deleteCustomSource")}
                    </button>
                </div>
            </div>
            {cs.args && cs.args.length > 0 && (
                <div style={{ paddingLeft: 8, marginBottom: 6 }}>
                    <span
                        style={{
                            fontSize: 12,
                            color: "var(--text-dim)",
                            fontWeight: 600,
                            textTransform: "uppercase",
                            letterSpacing: "0.03em",
                        }}
                    >
                        {t("manage.args")}:
                    </span>
                    <div style={{ marginTop: 4, display: "flex", flexDirection: "column", gap: 2 }}>
                        {cs.args.map((a) => (
                            <div
                                key={a.name}
                                style={{
                                    display: "flex",
                                    alignItems: "center",
                                    gap: 4,
                                    fontSize: 13,
                                }}
                            >
                                <span style={{ fontFamily: "var(--font-mono)" }}>{a.name}</span>
                                {a.required && (
                                    <span style={{ color: "var(--text-dim)", fontSize: 11 }}>
                                        ({t("manage.argRequired")})
                                    </span>
                                )}
                                {a.description && (
                                    <span
                                        style={{
                                            color: "var(--text-dim)",
                                            fontSize: 11,
                                            fontStyle: "italic",
                                            marginLeft: 4,
                                        }}
                                    >
                                        — {a.description}
                                    </span>
                                )}
                                <button
                                    onClick={async () => {
                                        if (
                                            !window.confirm(
                                                t("manage.confirmRemoveArg", {
                                                    arg: a.name,
                                                    name: cs.name,
                                                }),
                                            )
                                        )
                                            return;
                                        await callCmd("remove_custom_arg", {
                                            name: cs.name,
                                            argName: a.name,
                                        });
                                    }}
                                    style={{
                                        fontSize: 10,
                                        padding: "0 4px",
                                        color: "var(--red)",
                                        background: "transparent",
                                    }}
                                >
                                    ×
                                </button>
                            </div>
                        ))}
                    </div>
                </div>
            )}
            {addingArg ? (
                <div
                    style={{
                        display: "flex",
                        gap: 6,
                        alignItems: "center",
                        paddingLeft: 8,
                        marginTop: 4,
                    }}
                >
                    <input
                        value={newArgName}
                        onChange={(e) => setNewArgName(e.target.value)}
                        placeholder={t("manage.argName")}
                        style={{ fontSize: 12, padding: "3px 6px", width: 150 }}
                    />
                    <label style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 4 }}>
                        <input
                            type="checkbox"
                            checked={newArgRequired}
                            onChange={(e) => setNewArgRequired(e.target.checked)}
                        />
                        {t("manage.argRequired")}
                    </label>
                    <button
                        style={{ fontSize: 11, padding: "2px 8px" }}
                        disabled={!newArgName.trim()}
                        onClick={async () => {
                            await callCmd("add_custom_arg", {
                                name: cs.name,
                                argName: newArgName.trim(),
                                required: newArgRequired,
                            });
                            setNewArgName("");
                            setNewArgRequired(false);
                            setAddingArg(false);
                        }}
                    >
                        +
                    </button>
                    <button
                        onClick={() => {
                            setAddingArg(false);
                            setNewArgName("");
                        }}
                        style={{
                            fontSize: 11,
                            padding: "2px 8px",
                            background: "transparent",
                            color: "var(--text-dim)",
                        }}
                    >
                        {t("common.cancel")}
                    </button>
                </div>
            ) : (
                <button
                    onClick={() => setAddingArg(true)}
                    style={{ fontSize: 11, padding: "2px 8px", marginLeft: 8 }}
                >
                    + {t("manage.addArg")}
                </button>
            )}

            {/* ── Conditional params section ── */}
            <div style={{ marginTop: 8, paddingLeft: 8 }}>
                <div
                    style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        marginBottom: 4,
                    }}
                >
                    <span
                        style={{
                            fontSize: 12,
                            color: "var(--text-dim)",
                            fontWeight: 600,
                            textTransform: "uppercase",
                            letterSpacing: "0.03em",
                        }}
                    >
                        {t("manage.conditions")}:
                    </span>
                    <button
                        onClick={() => {
                            setEditingCondition(null);
                            setShowConditionDialog(true);
                        }}
                        style={{ fontSize: 11, padding: "2px 8px" }}
                    >
                        + {t("manage.addCondition")}
                    </button>
                </div>
                {conditions && conditions.length > 0 ? (
                    <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                        {conditions.map((c, i) => (
                            <div
                                key={i}
                                style={{
                                    display: "flex",
                                    alignItems: "flex-start",
                                    gap: 6,
                                    fontSize: 13,
                                    padding: "4px 8px",
                                    background: "var(--bg)",
                                    borderRadius: 4,
                                }}
                            >
                                <div style={{ flex: 1 }}>
                                    <span style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}>
                                        {c.arg}
                                    </span>
                                    <span style={{ color: "var(--text-dim)", margin: "0 4px" }}>
                                        →
                                    </span>
                                    <span style={{ color: "var(--accent)", fontSize: 12 }}>
                                        {c.condition}
                                    </span>
                                    {c.params && Object.keys(c.params).length > 0 && (
                                        <span
                                            style={{
                                                marginLeft: 8,
                                                fontSize: 12,
                                                color: "var(--text-dim)",
                                            }}
                                        >
                                            (
                                            {Object.entries(c.params)
                                                .map(([k, v]) => `${k}=${v}`)
                                                .join(", ")}
                                            )
                                        </span>
                                    )}
                                </div>
                                <div style={{ display: "flex", gap: 4 }}>
                                    <button
                                        onClick={() => {
                                            setEditingCondition({
                                                arg: c.arg,
                                                condition: c.condition,
                                            });
                                            setShowConditionDialog(true);
                                        }}
                                        style={{
                                            fontSize: 10,
                                            padding: "0 6px",
                                            background: "transparent",
                                        }}
                                    >
                                        {t("common.edit")}
                                    </button>
                                    <button
                                        onClick={async () => {
                                            if (
                                                confirm(
                                                    t("manage.confirmRemoveCondition", {
                                                        arg: c.arg,
                                                        cond: c.condition,
                                                    }),
                                                )
                                            ) {
                                                await callCmd("remove_custom_condition", {
                                                    name: cs.name,
                                                    arg: c.arg,
                                                    condition: c.condition,
                                                });
                                            }
                                        }}
                                        style={{
                                            fontSize: 10,
                                            padding: "0 6px",
                                            color: "var(--red)",
                                            background: "transparent",
                                        }}
                                    >
                                        ×
                                    </button>
                                </div>
                            </div>
                        ))}
                    </div>
                ) : (
                    <div style={{ fontSize: 12, color: "var(--text-dim)", fontStyle: "italic" }}>
                        {t("manage.noConditions")}
                    </div>
                )}
            </div>

            {showConditionDialog && (
                <ConditionDialog
                    customSourceName={cs.name}
                    initial={
                        editingCondition
                            ? (conditions?.find(
                                  (c) =>
                                      c.arg === editingCondition.arg &&
                                      c.condition === editingCondition.condition,
                              ) ?? undefined)
                            : undefined
                    }
                    onSave={async (arg, condition, params) => {
                        await callCmd("add_custom_condition", {
                            name: cs.name,
                            arg,
                            condition,
                            paramsJson: JSON.stringify(params),
                        });
                        setShowConditionDialog(false);
                        setEditingCondition(null);
                    }}
                    onClose={() => {
                        setShowConditionDialog(false);
                        setEditingCondition(null);
                    }}
                    t={t}
                />
            )}
        </div>
    );
}

export default CustomCard;
