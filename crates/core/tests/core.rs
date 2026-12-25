//! core/ has no desktop code, so the extension and a mobile app can use it.
//! The compiler proves the rest: `cargo xtask extension` builds this crate for the browser.

#[test]
fn core_has_no_desktop_code() {
    let manifest = include_str!("../Cargo.toml");
    let dependencies = &manifest[manifest.find("[dependencies]").unwrap()..];
    for name in ["tauri", "windows", "xcap", "dirs", "dost-"] {
        assert!(!dependencies.contains(&format!("\n{name}")), "core/ depends on {name}");
    }
    let mut folders = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap();
            for word in ["std::process", "std::fs", "std::env", "std::thread", "std::net"] {
                assert!(!code.contains(word), "{} uses {word}", path.display());
            }
        }
    }
}
