//! The build scripts of Dost.
mod phone;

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
cargo xtask phone        puts the app on the phone at the cable (or the emulator), and shows each change of the code at once
cargo xtask dist         makes the Windows installer and the portable program in dist/, or on Linux the .deb and the AppImage.
                         Needs: cargo install tauri-cli";

fn main() -> Result {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no parent folder")?;
    match env::args().nth(1).as_deref() {
        Some("extension") => extension(root),
        Some("android") => android(root, env::args().any(|a| a == "--release")),
        Some("phone") => phone::phone(root, env::args().skip_while(|a| a != "--device").nth(1)),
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
    for file in [
        "bird.js",
        "birds.js",
        "devices.js",
        "guards.js",
        "look.css",
        "mascots.css",
        "mascots.js",
        "memory.js",
        "waiting.js",
        "fonts/jersey-10.woff2",
        "fonts/OFL.txt",
    ] {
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

/// Nearly every phone has the first one. The emulator has the second one.
const MACHINES: [(&str, &str); 2] = [("aarch64-linux-android", "arm64-v8a"), ("x86_64-linux-android", "x86_64")];

fn android(root: &Path, release: bool) -> Result {
    let (machines, tasks): (&[_], &[_]) =
        if release { (&MACHINES[..1], &[":app:assembleRelease"]) } else { (&MACHINES, &[":app:assembleDebug", ":practice:assembleDebug"]) };
    let app = android_app(root, release, machines, tasks)?;
    let name = format!("Dost-android-{}.apk", if release { "release" } else { "debug" });
    copy(&app, &root.join("dist").join(&name))?;
    println!("Built dist/{name}.");
    Ok(())
}

/// Compiles the engine for these machines, and then the Kotlin app around it. Returns the file of the app.
fn android_app(root: &Path, release: bool, machines: &[(&str, &str)], tasks: &[&str]) -> Result<PathBuf> {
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
    // The app has the same pages as on a computer, and mobile/page/ changes them for a phone.
    let pages = mobile.join("app/build/pages");
    if pages.exists() {
        fs::remove_dir_all(&pages)?;
    }
    copy(&root.join("ui"), &pages.join("ui"))?;
    copy(&mobile.join("page"), &pages.join("page"))?;
    let kind = if release { "release" } else { "debug" };
    let gradle = mobile.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    let version = format!("-PdostVersion={}", env!("CARGO_PKG_VERSION"));
    run(Command::new(gradle).current_dir(&mobile).args(["--quiet", "--console=plain", &version]).args(tasks))?;
    Ok(mobile.join(format!("app/build/outputs/apk/{kind}/app-{kind}.apk")))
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
