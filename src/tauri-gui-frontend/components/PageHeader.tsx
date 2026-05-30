import type { ReactNode } from "react";

interface Props {
    title: string;
    subtitle?: string;
    children?: ReactNode;
}

export default function PageHeader({ title, subtitle, children }: Props) {
    return (
        <div
            style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "flex-start",
                marginBottom: 24,
            }}
        >
            <div>
                <h2 style={{ fontSize: 22, fontWeight: 700, marginBottom: subtitle ? 4 : 0 }}>
                    {title}
                </h2>
                {subtitle && <p style={{ color: "var(--text-dim)", fontSize: 14 }}>{subtitle}</p>}
            </div>
            {children && (
                <div style={{ display: "flex", gap: 8, alignItems: "center" }}>{children}</div>
            )}
        </div>
    );
}
