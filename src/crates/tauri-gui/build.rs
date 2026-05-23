fn main() {
    let mut attrs = tauri_build::Attributes::new();

    #[cfg(target_os = "windows")]
    // Embed Windows manifest (common controls v6, longPathAware, Win10+ compat).
    // Skipped on non-Windows — manifest is Win32-specific.
    {
        let windows = tauri_build::WindowsAttributes::new()
            .app_manifest(include_str!("../../../windows/manifest.xml"));
        attrs = attrs.windows_attributes(windows);
    }

    tauri_build::try_build(attrs).expect("failed to run build script");
}
