fn main() {
    // Build-time version info
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let target = std::env::var("TARGET").unwrap_or_default();
    let build_date = chrono::Local::now().format("%Y-%m-%d").to_string();

    let commit = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string());

    let full_version = match commit {
        Some(ref sha) => format!("{} ({} {} {})", version, sha, build_date, target),
        None => format!("{} ({} {})", version, build_date, target),
    };
    println!("cargo:rustc-env=INSTCKR_VERSION={}", full_version);

    #[cfg(windows)]
    // Embed Windows version info + manifest for better file properties in Explorer.
    // Skipped on non-Windows — no effect and rc.exe isn't available.
    {
        let out_dir = std::env::var("OUT_DIR").unwrap();
        let out_path = std::path::Path::new(&out_dir);

        let version = std::env::var("CARGO_PKG_VERSION").unwrap();
        let comma_version = version.replace('.', ",");

        let rc = include_str!("../../../windows/resource.rc")
            .replace("@VERSION@", &version)
            .replace("@VERSION_COMMAS@", &comma_version)
            .replace("@TYPE@", "CLI")
            .replace("@VERSION_BLOCK@\r\n", "")
            .replace("@VERSION_BLOCK@\n", "");

        std::fs::write(out_path.join("instckr.rc"), rc).unwrap();
        std::fs::write(
            out_path.join("manifest.xml"),
            include_str!("../../../windows/manifest.xml"),
        )
        .unwrap();
        // Copy icon.ico so the .rc ICON statement resolves.
        let ico_src =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../icons/icon.ico");
        std::fs::copy(&ico_src, out_path.join("icon.ico")).unwrap();
        if let Err(e) = embed_resource::compile(out_path.join("instckr.rc"), embed_resource::NONE)
            .manifest_optional()
        {
            eprintln!("embed-resource: {e}");
        }
    }
}
