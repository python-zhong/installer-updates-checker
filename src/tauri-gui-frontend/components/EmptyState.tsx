import type { ReactNode } from "react";

interface Props {
    title?: string;
    description?: string;
    children?: ReactNode;
}

export default function EmptyState({ title, description, children }: Props) {
    return (
        <div
            style={{
                textAlign: "center",
                padding: 48,
                maxWidth: 480,
                margin: "60px auto",
            }}
        >
            {title && (
                <p style={{ fontSize: title.length > 20 ? 16 : 18, marginBottom: 12 }}>{title}</p>
            )}
            {description && (
                <p
                    style={{
                        fontSize: 14,
                        lineHeight: 1.6,
                        color: "var(--text-dim)",
                        marginBottom: children ? 20 : 0,
                    }}
                >
                    {description}
                </p>
            )}
            {children && (
                <div style={{ display: "flex", gap: 12, justifyContent: "center" }}>{children}</div>
            )}
        </div>
    );
}
