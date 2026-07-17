fn main() {
    // Build-time version info
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let build_date = chrono::Local::now().format("%Y-%m-%d").to_string();

    let commit = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string());

    let full_version = match commit {
        Some(ref sha) => format!("{} ({} {})", version, sha, build_date),
        None => format!("{} ({})", version, build_date),
    };
    println!("cargo:rustc-env=INSTCKR_GUI_VERSION={}", full_version);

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
