//! Windows-only: embed assets/contexa.ico (+ version info) into contexa.exe
//! so it behaves like a regular Windows application (icon in Explorer, on
//! the taskbar and in shortcuts). If the Windows SDK resource compiler
//! (rc.exe) is unavailable the build still succeeds — just without the icon.

#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=assets/contexa.ico");
    add_windows_sdk_to_path();

    let mut res = winres::WindowsResource::new();
    res.set_icon("assets\\contexa.ico");
    res.set("CompanyName", "Contexa");
    res.set(
        "FileDescription",
        "Contexa - AI command centre (terminal TUI)",
    );
    res.set("LegalCopyright", "Copyright (c) 2026 Contexa contributors");
    res.set("OriginalFilename", "contexa.exe");
    res.set("ProductName", "Contexa");
    res.set("ProductVersion", env!("CARGO_PKG_VERSION"));

    if let Err(err) = res.compile() {
        println!("cargo:warning=Contexa icon not embedded ({err}); build continues without it");
    }
}

#[cfg(not(windows))]
fn main() {}

/// rc.exe ships with the Windows 10/11 SDK but is usually not on PATH;
/// winres invokes it by name, so prepend the newest SDK x64 bin dir.
#[cfg(windows)]
fn add_windows_sdk_to_path() {
    use std::path::PathBuf;

    let kits_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let Ok(entries) = std::fs::read_dir(&kits_bin) else {
        return;
    };
    let mut versions: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_dir())
        .collect();
    versions.sort_unstable();
    for version_dir in versions.iter().rev() {
        let x64_dir = version_dir.join("x64");
        if x64_dir.join("rc.exe").is_file() {
            let current = std::env::var("PATH").unwrap_or_default();
            std::env::set_var("PATH", format!("{};{}", x64_dir.display(), current));
            return;
        }
    }
}
