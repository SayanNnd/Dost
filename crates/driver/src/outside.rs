//! The environment for programs that belong to the user and not to Dost. An AppImage brings its own libraries and themes and names them in
//! variables. Another program that gets these variables can fail to start.
use std::process::Command;

/// Variables that the start script of an AppImage sets without a path inside it.
const OWN: [&str; 6] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "GDK_BACKEND", "GTK_THEME"];

/// What to change: a new value, or None for a variable that goes away. Nothing when Dost does not run from an AppImage.
fn changes(vars: &[(String, String)]) -> Vec<(String, Option<String>)> {
    let Some((_, inside)) = vars.iter().find(|(name, value)| name == "APPDIR" && !value.is_empty()) else { return Vec::new() };
    let change = |(name, value): &(String, String)| {
        if OWN.contains(&name.as_str()) {
            return Some((name.clone(), None));
        }
        let rest = value.split(':').filter(|part| !part.starts_with(inside.as_str())).collect::<Vec<_>>().join(":");
        value.contains(inside.as_str()).then(|| (name.clone(), Some(rest).filter(|rest| !rest.is_empty())))
    };
    vars.iter().filter_map(change).collect()
}

/// Before the program starts.
pub fn clean(command: &mut Command) {
    let vars: Vec<_> = std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?))).collect();
    for (name, value) in changes(&vars) {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_out_only_what_the_appimage_added() {
        let vars = |all: &[(&str, &str)]| all.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect::<Vec<_>>();
        let found = changes(&vars(&[
            ("APPDIR", "/tmp/.mount_Dost"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_Dost/usr/lib:/tmp/.mount_Dost/lib"),
            ("PATH", "/tmp/.mount_Dost/usr/bin:/usr/bin:/bin"),
            ("GTK_THEME", "Adwaita:light"),
            ("HOME", "/home/asha"),
        ]));
        let expected = [("APPDIR", None), ("LD_LIBRARY_PATH", None), ("PATH", Some("/usr/bin:/bin")), ("GTK_THEME", None)];
        assert_eq!(found, expected.map(|(name, value)| (name.to_owned(), value.map(str::to_owned))));
        assert!(changes(&vars(&[("PATH", "/usr/bin")])).is_empty());
    }
}
