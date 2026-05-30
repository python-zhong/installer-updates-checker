import { useEffect } from "react";

let _count = 0;

async function setItems(enabled: boolean) {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("set_menu_item_enabled", { id: "select_dir", enabled }).catch(() => {});
    await invoke("set_menu_item_enabled", { id: "close_dir", enabled }).catch(() => {});
}

export function useMenuBlocker(blocked: boolean) {
    useEffect(() => {
        if (!blocked) return;
        _count++;
        if (_count === 1) setItems(false);
        return () => {
            _count--;
            if (_count === 0) setItems(true);
        };
    }, [blocked]);
}
