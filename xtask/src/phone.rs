//! `cargo xtask phone`: the app on a real phone or an emulator, that follows the code.
//! A change in the pages is there in a second, without a build. A change in Kotlin or Rust makes a new app and installs it.
use std::{
    collections::BTreeMap,
    env,
    ffi::OsStr,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread::sleep,
    time::{Duration, SystemTime},
};

use crate::{MACHINES, Result, android_app};

const APP: &str = "in.dost.mobile";
/// The folders of the pages have the same names in the app, except for `mobile/page`.
const PAGES: [(&str, &str); 2] = [("ui", "ui"), ("mobile/page", "page")];
const CODE: [&str; 7] =
    ["mobile/app/src", "mobile/app/build.gradle.kts", "crates/android/src", "crates/core/src", "crates/desktop/src", "crates/driver/src", "Cargo.lock"];

type Times = BTreeMap<PathBuf, SystemTime>;

struct Phone {
    adb: PathBuf,
    name: String,
}

impl Phone {
    fn adb(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&self.adb);
        command.args(["-s", &self.name]).args(args);
        command
    }

    fn shell(&self, command: &str) -> Result<String> {
        said(&self.adb(&["shell", command]).stdin(Stdio::null()).output()?)
    }

    /// Without a name there must be only one, so that Dost never goes to a phone that nobody meant.
    fn find(wanted: Option<String>) -> Result<Self> {
        let program = if cfg!(windows) { "adb.exe" } else { "adb" };
        let adb = env::var_os("ANDROID_HOME").map(|sdk| PathBuf::from(sdk).join("platform-tools").join(program)).filter(|p| p.exists());
        let adb = adb.unwrap_or_else(|| program.into());
        let list =
            said(&Command::new(&adb).arg("devices").output().map_err(|e| format!("adb: {e}. Install the platform-tools in Android Studio, SDK Manager."))?)?;
        let all: Vec<_> = list.lines().skip(1).filter_map(|line| line.split_once('\t')).collect();
        if let Some((name, _)) = all.iter().find(|(_, state)| *state == "unauthorized") {
            println!("{name} waits for you: unlock it and allow USB debugging.");
        }
        let ready: Vec<_> = all.iter().filter(|(_, state)| *state == "device").map(|(name, _)| *name).collect();
        let name = match (wanted, &ready[..]) {
            (Some(name), _) if ready.contains(&name.as_str()) => name,
            (Some(name), _) => return Err(format!("There is no phone {name}. These are ready: {}", ready.join(", ")).into()),
            (None, [name]) => (*name).to_owned(),
            (None, []) => return Err("No phone is ready. Turn on USB debugging (Settings, About phone, tap Build number 7 times, then Developer options), connect the cable, and allow it on the phone.".into()),
            (None, _) => return Err(format!("More than one phone is ready. Choose one: cargo xtask phone --device {}", ready.join(" | ")).into()),
        };
        Ok(Self { adb, name })
    }

    /// Makes the app only for this phone, puts it there and opens it. The settings and the chats stay.
    fn install(&self, root: &Path) -> Result {
        let machine = self.shell("getprop ro.product.cpu.abi")?;
        let machine = MACHINES.iter().find(|(_, name)| *name == machine.trim()).ok_or_else(|| format!("Dost has no engine for {}.", machine.trim()))?;
        println!("Building...");
        let app = android_app(root, false, &[*machine], &[":app:assembleDebug"])?;
        println!("Installing on {}...", self.name);
        let out = self.adb(&["install", "-r"]).arg(app).output()?;
        if let Err(error) = said(&out) {
            let error = error.to_string();
            return Err(if error.contains("UPDATE_INCOMPATIBLE") {
                format!("The Dost on this phone comes from another computer, so Android does not replace it. Remove it first, with its settings: adb -s {} uninstall {APP}", self.name)
            } else {
                error
            }
            .into());
        }
        self.shell(&format!("am start -n {APP}/.MainActivity"))?;
        Ok(())
    }

    /// The private folder of the app takes it. Android allows that only for a debug build.
    fn page(&self, from: &Path, to: &str) -> Result {
        let folder = to.rsplit_once('/').map_or("", |(folder, _)| folder);
        let script = format!("run-as {APP} sh -c 'mkdir -p files/live/{folder} && cat > files/live/{to}'");
        said(&self.adb(&["shell", "-T", &script]).stdin(File::open(from)?).output()?).map(drop)
    }

    /// The crashes of Dost, in this terminal.
    fn crashes(&self) -> Result<Child> {
        Ok(self.adb(&["logcat", "-b", "crash", "-T", "1", "-v", "raw"]).stdin(Stdio::null()).spawn()?)
    }
}

fn said(out: &Output) -> Result<String> {
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() { Ok(text) } else { Err(format!("{text}{}", String::from_utf8_lossy(&out.stderr)).trim().into()) }
}

/// When each file changed. An editor can take a file away for a moment, so a missing one is no error.
fn times(path: &Path, into: &mut Times) {
    let hidden = path.file_name().and_then(OsStr::to_str).is_some_and(|name| name.starts_with('.') || name.ends_with('~'));
    if hidden {
    } else if let Ok(entries) = fs::read_dir(path) {
        entries.flatten().for_each(|entry| times(&entry.path(), into));
    } else if let Ok(time) = fs::metadata(path).and_then(|about| about.modified()) {
        into.insert(path.to_owned(), time);
    }
}

fn all<'a>(root: &Path, paths: impl IntoIterator<Item = &'a str>) -> Times {
    let mut found = Times::new();
    paths.into_iter().for_each(|path| times(&root.join(path), &mut found));
    found
}

/// The place of a page in the app: `mobile/page/phone.css` is `page/phone.css`.
fn place(root: &Path, file: &Path) -> Option<String> {
    PAGES.iter().find_map(|(from, to)| {
        let rest = file.strip_prefix(root.join(from)).ok()?;
        let parts: Vec<_> = rest.iter().map(OsStr::to_str).collect::<Option<_>>()?;
        // The name goes through a shell.
        parts.iter().all(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))).then(|| format!("{to}/{}", parts.join("/")))
    })
}

pub fn phone(root: &Path, wanted: Option<String>) -> Result {
    let phone = Phone::find(wanted)?;
    let pages = || all(root, PAGES.map(|(from, _)| from));
    let code = || all(root, CODE);
    let (mut old_pages, mut old_code) = (pages(), code());
    phone.install(root)?;
    let mut crashes = phone.crashes()?;
    println!("Dost is open on {}. Save a file and look at the phone. Ctrl+C ends this, and the app stays.", phone.name);
    loop {
        sleep(Duration::from_millis(400));
        let now = code();
        if now != old_code {
            sleep(Duration::from_millis(400)); // An editor can save more than one file.
            (old_code, old_pages) = (code(), pages());
            match phone.install(root) {
                Ok(()) => println!("The new app is open."),
                Err(error) => eprintln!("{error}\nThe old app is still there. Save again when it is repaired."),
            }
            continue;
        }
        let now = pages();
        let changed: Vec<_> =
            now.iter().filter(|(file, time)| old_pages.get(*file) != Some(time)).filter_map(|(file, _)| Some((file.clone(), place(root, file)?))).collect();
        old_pages = now;
        if !changed.is_empty() {
            let sent = changed.iter().try_for_each(|(file, to)| phone.page(file, to));
            match sent.and_then(|()| phone.shell(&format!("am broadcast -n {APP}/.TestReceiver --es do reload"))) {
                Ok(_) => println!("Shown: {}", changed.iter().map(|(_, to)| to.as_str()).collect::<Vec<_>>().join(", ")),
                Err(error) => eprintln!("{error}"),
            }
        }
        // The cable was out for a moment, so listen again.
        if crashes.try_wait()?.is_some() {
            crashes = phone.crashes()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_has_its_place_in_the_app() {
        let root = Path::new("/dost");
        assert_eq!(place(root, Path::new("/dost/ui/audio/mic.js")).as_deref(), Some("ui/audio/mic.js"));
        assert_eq!(place(root, Path::new("/dost/mobile/page/phone.css")).as_deref(), Some("page/phone.css"));
        assert_eq!(place(root, Path::new("/dost/ui/a'; rm b.js")), None);
        assert_eq!(place(root, Path::new("/dost/crates/core/src/lib.rs")), None);
    }
}
