//! The build scripts of Dost.
use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

const HELP: &str = "\
cargo xtask extension    makes the browser extension in dist/extension, ready for \"Load unpacked\"
cargo xtask dist         makes the Windows installer and the portable program in dist/, or on Linux the .deb and the AppImage.
                         Needs: cargo install tauri-cli";

fn main() -> Result {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no parent folder")?;
    match env::args().nth(1).as_deref() {
        Some("extension") => extension(root),
        Some("dist") => dist(root),
        _ => {
            println!("{HELP}");
            Ok(())
        }
    }
}

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn run(command: &mut Command) -> Result {
    let status = command.status()?;
    if status.success() { Ok(()) } else { Err(format!("{command:?} failed").into()) }
}

fn target(root: &Path) -> PathBuf {
    env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), |dir| root.join(dir))
}

fn copy(from: &Path, to: &Path) -> Result {
    if !from.is_dir() {
        fs::create_dir_all(to.parent().ok_or("no parent folder")?)?;
        fs::copy(from, to)?;
        return Ok(());
    }
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

/// Puts the Chrome extension together. The folders keep their places, so every import works here and there.
fn extension(root: &Path) -> Result {
    let wasm = "wasm32-unknown-unknown";
    run(cargo().current_dir(root).args(["build", "--release", "--package", "dost-extension", "--target", wasm]))?;
    let out = root.join("dist/extension");
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(target(root).join(wasm).join("release/dost_extension.wasm"))
        .out_name("dost")
        .web(true)?
        .typescript(false)
        .omit_default_module_path(false)
        .generate(out.join("extension/wasm"))?;

    copy(&root.join("extension"), &out.join("extension"))?;
    copy(&root.join("ui/audio"), &out.join("ui/audio"))?;
    for file in ["bird.js", "birds.js", "guards.js", "look.css", "mascots.css", "mascots.js", "memory.js", "fonts/jersey-10.woff2", "fonts/OFL.txt"] {
        copy(&root.join("ui").join(file), &out.join("ui").join(file))?;
    }
    fs::remove_file(out.join("extension/manifest.json"))?;
    for size in [16, 48, 128] {
        copy(&root.join(format!("crates/app/icons/{size}.png")), &out.join(format!("app/icons/{size}.png")))?;
    }
    let mut manifest: serde_json::Value = serde_json::from_str(&fs::read_to_string(root.join("extension/manifest.json"))?)?;
    manifest["version"] = env!("CARGO_PKG_VERSION").into();
    fs::write(out.join("manifest.json"), serde_json::to_string_pretty(&manifest)?)?;
    println!("Built dist/extension. In chrome://extensions, turn on Developer mode, click \"Load unpacked\" and choose that folder.");
    Ok(())
}

fn dist(root: &Path) -> Result {
    if !cfg!(any(windows, target_os = "linux")) {
        return Err("The installer is made on Windows or on Linux.".into());
    }
    let version = env!("CARGO_PKG_VERSION");
    // The tool that makes an AppImage is one too, and a build machine often has no FUSE to start it.
    run(cargo().current_dir(root.join("crates/app")).args(["tauri", "build"]).env("APPIMAGE_EXTRACT_AND_RUN", "1"))?;
    let release = target(root).join("release");
    let out = root.join("dist");
    if cfg!(target_os = "linux") {
        for (folder, end) in [("deb", "deb"), ("appimage", "AppImage")] {
            copy(&release.join(format!("bundle/{folder}/Dost_{version}_amd64.{end}")), &out.join(format!("Dost-{version}-linux-x86_64.{end}")))?;
        }
        println!("Built dist/Dost-{version}-linux-x86_64.deb and dist/Dost-{version}-linux-x86_64.AppImage.");
        return Ok(());
    }
    // The program is one file, so the portable version is the program itself.
    copy(&release.join("Dost.exe"), &out.join(format!("Dost-{version}-portable.exe")))?;
    copy(&release.join(format!("bundle/nsis/Dost_{version}_x64-setup.exe")), &out.join(format!("Dost-Setup-{version}.exe")))?;
    println!("Built dist/Dost-Setup-{version}.exe and dist/Dost-{version}-portable.exe.");
    Ok(())
}
