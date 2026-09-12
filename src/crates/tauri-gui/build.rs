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

    // The Windows manifest is only embedded on Windows. Declaring `attrs` as
    // `mut` unconditionally makes every other target warn about an unused
    // mutability, and CI runs clippy with `-D warnings`.
    #[cfg(target_os = "windows")]
    let attrs = {
        let windows = tauri_build::WindowsAttributes::new()
            .app_manifest(include_str!("../../../windows/manifest.xml"));
        tauri_build::Attributes::new().windows_attributes(windows)
    };
    #[cfg(not(target_os = "windows"))]
    let attrs = tauri_build::Attributes::new();

    tauri_build::try_build(attrs).expect("failed to run build script");
}
