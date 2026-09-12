import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { useDialogA11y } from "../../hooks/useDialogA11y";

// ── Modal ─────────────────────────────────────────────────────────────────

export function Modal({
    title,
    onClose,
    children,
}: {
    title: string;
    onClose?: () => void;
    children: React.ReactNode;
}) {
    const { t } = useTranslation();
    const titleId = useId();
    // Behaviour (dialog role, Escape, focus trap, focus restore) lives in one
    // hook, shared with the larger dialogs that render their own overlays.
    const dialogRef = useDialogA11y({ onClose });

    return (
        <div
            style={{
                position: "fixed",
                inset: 0,
                background: "rgba(0,0,0,0.6)",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                zIndex: 999,
            }}
            onClick={onClose}
        >
            <div
                ref={dialogRef}
                role="dialog"
                aria-modal="true"
                aria-labelledby={titleId}
                // Focusable so the dialog can hold focus when it has no controls.
                tabIndex={-1}
                style={{
                    background: "var(--surface)",
                    borderRadius: 12,
                    padding: 24,
                    minWidth: 460,
                    resize: "both",
                    overflow: "auto",
                    maxHeight: "90vh",
                    outline: "none",
                }}
                onClick={(e) => e.stopPropagation()}
            >
                <div
                    style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "baseline",
                        marginBottom: 16,
                    }}
                >
                    <h3 id={titleId} style={{ fontSize: 16, fontWeight: 700 }}>
                        {title}
                    </h3>
                    {onClose && (
                        <button
                            type="button"
                            onClick={onClose}
                            aria-label={t("common.close")}
                            title={t("common.close")}
                            style={{
                                background: "none",
                                border: "none",
                                color: "var(--text-dim)",
                                cursor: "pointer",
                                fontSize: 18,
                                lineHeight: 1,
                                padding: "0 4px",
                            }}
                        >
                            ×
                        </button>
                    )}
                </div>
                {children}
            </div>
        </div>
    );
}

// ── Add Software ────────────────────────────────────────────────────────────

export function AddSoftwareDialog({
    onSave,
    onClose,
    t,
}: {
    onSave: (id: string, name: string, description: string) => void;
    onClose: () => void;
    t: (key: string) => string;
}) {
    const [id, setId] = useState("");
    const [name, setName] = useState("");
    const [description, setDescription] = useState("");
    const [saving, setSaving] = useState(false);

    return (
        <Modal title={t("manage.addSoftware")}>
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
                        {t("manage.softwareId")}
                    </label>
                    <input
                        value={id}
                        onChange={(e) => setId(e.target.value)}
                        placeholder={t("manage.phSoftwareId")}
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
                        {t("manage.softwareName")}
                    </label>
                    <input
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        placeholder={t("manage.phSoftwareName")}
                        className="input-sans"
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
                        {t("manage.description")}
                    </label>
                    <textarea
                        value={description}
                        onChange={(e) => setDescription(e.target.value)}
                        placeholder={t("dashboard.noDescription")}
                        className="input-sans"
                        rows={2}
                    />
                </div>
                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
                    <button onClick={onClose} style={{ fontSize: 13 }}>
                        {t("common.cancel")}
                    </button>
                    <button
                        className="primary"
                        disabled={!id.trim() || !name.trim() || saving}
                        onClick={async () => {
                            setSaving(true);
                            await onSave(id.trim(), name.trim(), description.trim());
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

// ── Add Channel ─────────────────────────────────────────────────────────────

export function AddChannelDialog({
    swId,
    onSave,
    onClose,
    t,
}: {
    swId: string;
    onSave: (name: string, description: string) => void;
    onClose: () => void;
    t: (key: string) => string;
}) {
    const [name, setName] = useState("");
    const [description, setDescription] = useState("");
    const [saving, setSaving] = useState(false);

    return (
        <Modal title={`${t("manage.addChannel")} — ${swId}`}>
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
                        {t("manage.channelName")}
                    </label>
                    <input
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        placeholder={t("manage.phChannelName")}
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
                        {t("manage.description")}
                    </label>
                    <textarea
                        value={description}
                        onChange={(e) => setDescription(e.target.value)}
                        placeholder={t("dashboard.noDescription")}
                        className="input-sans"
                        rows={2}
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
                            await onSave(name.trim(), description.trim());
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

// ── Edit Software ───────────────────────────────────────────────────────────

export function EditSoftwareDialog({
    swId,
    initialName,
    initialDescription,
    onSave,
    onClose,
    t,
}: {
    swId: string;
    initialName: string;
    initialDescription?: string;
    onSave: (name: string, description: string) => void;
    onClose: () => void;
    t: (key: string) => string;
}) {
    const [name, setName] = useState(initialName);
    const [description, setDescription] = useState(initialDescription ?? "");
    const [saving, setSaving] = useState(false);

    return (
        <Modal title={t("manage.editSoftware") + " — " + swId}>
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
                        {t("manage.softwareName")}
                    </label>
                    <input
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        placeholder={t("manage.phSoftwareName")}
                        className="input-sans"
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
                        {t("manage.description")}
                    </label>
                    <textarea
                        value={description}
                        onChange={(e) => setDescription(e.target.value)}
                        placeholder={t("dashboard.noDescription")}
                        className="input-sans"
                        rows={2}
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
                            await onSave(name.trim(), description.trim());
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

// ── Edit Channel ────────────────────────────────────────────────────────────

export function EditChannelDialog({
    swId,
    initialName,
    initialDescription,
    onSave,
    onClose,
    t,
}: {
    swId: string;
    initialName: string;
    initialDescription?: string;
    onSave: (newName: string, description: string) => void;
    onClose: () => void;
    t: (key: string) => string;
}) {
    const [name, setName] = useState(initialName);
    const [description, setDescription] = useState(initialDescription ?? "");
    const [saving, setSaving] = useState(false);

    return (
        <Modal title={`${t("manage.editChannel")} — ${swId}`}>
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
                        {t("manage.channelName")}
                    </label>
                    <input
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        placeholder={t("manage.phChannelName")}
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
                        {t("manage.description")}
                    </label>
                    <textarea
                        value={description}
                        onChange={(e) => setDescription(e.target.value)}
                        placeholder={t("dashboard.noDescription")}
                        className="input-sans"
                        rows={2}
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
                            await onSave(name.trim(), description.trim());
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
