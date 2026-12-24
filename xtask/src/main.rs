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
cargo xtask android      makes the Android app in dist/. Needs the Android SDK and its NDK. Add --release for the small one
cargo xtask dist         makes the Windows installer and the portable program in dist/. Needs: cargo install tauri-cli
cargo run -p xtask --features icons -- icons
                         draws the icons again after a change to crates/app/icons/dost.svg";

fn main() -> Result {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no parent folder")?;
    match env::args().nth(1).as_deref() {
        Some("extension") => extension(root),
        Some("android") => android(root, env::args().any(|a| a == "--release")),
        Some("dist") => dist(root),
        Some("icons") => icons(root),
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
    for file in ["bird.js", "birds.js", "guards.js", "look.css", "mascots.css", "mascots.js", "fonts/jersey-10.woff2", "fonts/OFL.txt"] {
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

/// The newest folder in a folder of versions.
fn newest(folder: &Path) -> Result<PathBuf> {
    let version = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().split('.').map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>();
    let all = fs::read_dir(folder).map_err(|e| format!("{}: {e}. Install the NDK in Android Studio, SDK Manager.", folder.display()))?;
    all.filter_map(|entry| Some(entry.ok()?.path())).max_by_key(version).ok_or_else(|| format!("{} is empty", folder.display()).into())
}

/// Compiles the engine for phones, and then the Kotlin app around it.
fn android(root: &Path, release: bool) -> Result {
    /// Android 11
    const API: u32 = 30;
    let sdk = env::var_os("ANDROID_HOME").map(PathBuf::from).ok_or("Set ANDROID_HOME to the folder of the Android SDK.")?;
    let ndk = env::var_os("NDK_HOME").map_or_else(|| newest(&sdk.join("ndk")), |ndk| Ok(ndk.into()))?;
    let host = if cfg!(windows) {
        "windows-x86_64"
    } else if cfg!(target_os = "macos") {
        "darwin-x86_64"
    } else {
        "linux-x86_64"
    };
    let bin = ndk.join("toolchains/llvm/prebuilt").join(host).join("bin");
    let (script, program) = if cfg!(windows) { (".cmd", ".exe") } else { ("", "") };
    // Nearly every phone has the first one. The emulator has the second one.
    let machines = [("aarch64-linux-android", "arm64-v8a"), ("x86_64-linux-android", "x86_64")];
    let machines = if release { &machines[..1] } else { &machines[..] };

    let mut build = cargo();
    build.current_dir(root).args(["build", "--package", "dost-android", "--lib", "--release"]);
    for (target, _) in machines {
        run(Command::new("rustup").args(["target", "add", target]))?;
        let clang = bin.join(format!("{target}{API}-clang{script}"));
        let name = target.replace('-', "_");
        build.args(["--target", target]);
        build.env(format!("CARGO_TARGET_{}_LINKER", name.to_uppercase()), &clang);
        build.env(format!("CC_{name}"), &clang).env(format!("AR_{name}"), bin.join(format!("llvm-ar{program}")));
    }
    if !release {
        // Much faster to build. A release takes minutes.
        build.env("CARGO_PROFILE_RELEASE_LTO", "off").env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "16");
    }
    run(&mut build)?;
    let mobile = root.join("mobile");
    let libraries = mobile.join("app/build/rust");
    if libraries.exists() {
        fs::remove_dir_all(&libraries)?;
    }
    for (target, folder) in machines {
        copy(&self::target(root).join(target).join("release/libdost_android.so"), &libraries.join(folder).join("libdost_android.so"))?;
    }
    let kind = if release { "release" } else { "debug" };
    let gradle = mobile.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    let tasks: &[&str] = if release { &[":app:assembleRelease"] } else { &[":app:assembleDebug", ":practice:assembleDebug"] };
    let version = format!("-PdostVersion={}", env!("CARGO_PKG_VERSION"));
    run(Command::new(gradle).current_dir(&mobile).args(["--quiet", "--console=plain", &version]).args(tasks))?;
    let name = format!("Dost-android-{kind}.apk");
    copy(&mobile.join(format!("app/build/outputs/apk/{kind}/app-{kind}.apk")), &root.join("dist").join(&name))?;
    println!("Built dist/{name}.");
    Ok(())
}

fn dist(root: &Path) -> Result {
    if !cfg!(windows) {
        return Err("The installer is made on Windows. GitHub does it for every tag.".into());
    }
    let version = env!("CARGO_PKG_VERSION");
    run(cargo().current_dir(root.join("crates/app")).args(["tauri", "build"]))?;
    let release = target(root).join("release");
    let out = root.join("dist");
    // The program is one file, so the portable version is the program itself.
    copy(&release.join("Dost.exe"), &out.join(format!("Dost-{version}-portable.exe")))?;
    copy(&release.join(format!("bundle/nsis/Dost_{version}_x64-setup.exe")), &out.join(format!("Dost-Setup-{version}.exe")))?;
    println!("Built dist/Dost-Setup-{version}.exe and dist/Dost-{version}-portable.exe.");
    Ok(())
}

#[cfg(not(feature = "icons"))]
fn icons(_: &Path) -> Result {
    Err("Run: cargo run -p xtask --features icons -- icons".into())
}

/// Draws the PNG icons from dost.svg, and puts the small ones in icon.ico for Windows.
#[cfg(feature = "icons")]
fn icons(root: &Path) -> Result {
    use resvg::{tiny_skia, usvg};
    let folder = root.join("crates/app/icons");
    let picture = usvg::Tree::from_str(&fs::read_to_string(folder.join("dost.svg"))?, &usvg::Options::default())?;
    let mut small = Vec::new();
    for size in [16_u32, 48, 128, 512] {
        let mut pixels = tiny_skia::Pixmap::new(size, size).ok_or("no picture")?;
        let scale = size as f32 / picture.size().width();
        resvg::render(&picture, tiny_skia::Transform::from_scale(scale, scale), &mut pixels.as_mut());
        let png = pixels.encode_png()?;
        fs::write(folder.join(format!("{size}.png")), &png)?;
        if size < 256 {
            small.push((size as u8, png));
        }
    }
    let mut ico = vec![0, 0, 1, 0, small.len() as u8, 0];
    let mut at = 6 + 16 * small.len() as u32;
    for (size, png) in &small {
        ico.extend([*size, *size, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend(at.to_le_bytes());
        at += png.len() as u32;
    }
    small.iter().for_each(|(_, png)| ico.extend(png));
    fs::write(folder.join("icon.ico"), ico)?;
    Ok(())
}
