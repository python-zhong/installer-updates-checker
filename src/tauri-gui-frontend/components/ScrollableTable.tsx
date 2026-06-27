import { type CSSProperties, type ReactNode } from "react";

export interface Column<T> {
    key: string;
    label: ReactNode;
    width?: string;
    render: (item: T) => ReactNode;
}

interface Props<T> {
    columns: Column<T>[];
    data: T[];
    rowKey: (item: T) => string;
    rowStyle?: (item: T) => CSSProperties | undefined;
    onRowClick?: (item: T) => void;
}

export default function ScrollableTable<T>({
    columns,
    data,
    rowKey,
    rowStyle,
    onRowClick,
}: Props<T>) {
    return (
        <div style={{ flex: 1, overflowY: "auto", minHeight: 0 }}>
            <style>{`
                .scroll-table tbody tr:hover td {
                    background: var(--surface);
                }
            `}</style>
            <table
                className="scroll-table"
                style={{ width: "100%", borderCollapse: "separate", borderSpacing: 0 }}
            >
                <thead>
                    <tr>
                        {columns.map((col) => (
                            <th
                                key={col.key}
                                style={{
                                    position: "sticky",
                                    top: 0,
                                    zIndex: 1,
                                    background: "var(--bg)",
                                }}
                            >
                                {col.label}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody>
                    {data.map((item) => (
                        <tr
                            key={rowKey(item)}
                            style={{
                                ...(rowStyle?.(item) ?? {}),
                                ...(onRowClick ? { cursor: "pointer" } : {}),
                            }}
                            onClick={() => onRowClick?.(item)}
                        >
                            {columns.map((col) => (
                                <td key={col.key}>{col.render(item)}</td>
                            ))}
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
}
