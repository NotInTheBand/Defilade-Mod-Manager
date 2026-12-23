//! What was set to run later while mods ran: with the computer, at sign-in, or at some time.
//! A mod that does this stays after it was removed.
//!
//! Only places that a program can use without administrator rights. Other programs use them
//! too, such as a chat program that updates itself during a game. So this only tells what is
//! new and never who did it.

use crate::text::one_line;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

const MAX_READ: u64 = 1024 * 1024;
const MAX_FILES: usize = 2_000;
const MAX_TEXT: usize = 300;

/// What is in one place, by name. For a file, a fingerprint of what is in it.
type Found = BTreeMap<String, Entry>;

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    print: String,
    /// What it starts, where that can be said in a line.
    starts: Option<String>,
}

/// How it was before a game with mods.
pub(crate) struct Later(BTreeMap<String, Found>);

impl Later {
    pub fn take() -> Later {
        Later(look())
    }

    /// What is new or different, a line for each.
    pub fn changes(&self) -> Vec<String> {
        compare(&self.0, &look())
    }
}

fn compare(before: &BTreeMap<String, Found>, now: &BTreeMap<String, Found>) -> Vec<String> {
    let mut lines = vec![];
    for (place, now) in now {
        // One that couldn't be read before would make everything in it look new.
        let Some(before) = before.get(place) else {
            continue;
        };
        for (name, entry) in now {
            let what = match before.get(name) {
                Some(old) if old == entry => continue,
                Some(_) => " (changed)",
                None => "",
            };
            let starts = entry.starts.as_ref();
            let starts = starts.map(|s| format!(": {s}")).unwrap_or_default();
            let line = format!("{place}, {name}{what}{starts}");
            lines.push(one_line(&line, MAX_TEXT));
        }
    }
    lines
}

fn print_of(path: &Path) -> Option<String> {
    // What a link leads to can be changed without the link, so that is what counts. Only real
    // files, because reading something else may never end.
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let file = fs::File::open(path).ok()?;
    file.take(MAX_READ).read_to_end(&mut bytes).ok()?;
    let hash = Sha256::digest(&bytes);
    Some(hash.iter().map(|b| format!("{b:02x}")).collect())
}

/// The files in a folder and the folders in it. One that isn't there is empty.
fn files_in(dir: &Path) -> Option<Found> {
    let mut found = Found::new();
    let mut dirs = vec![(String::new(), dir.to_path_buf())];
    while let Some((at, dir)) = dirs.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // Only says how Windows shows the folder.
            if name.eq_ignore_ascii_case("desktop.ini") || found.len() >= MAX_FILES {
                continue;
            }
            if at.is_empty() && e.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push((format!("{name}/"), e.path()));
                continue;
            }
            let print = print_of(&e.path()).unwrap_or_default();
            let entry = Entry {
                print,
                starts: None,
            };
            found.insert(format!("{at}{name}"), entry);
        }
    }
    Some(found)
}

#[cfg(unix)]
fn look() -> BTreeMap<String, Found> {
    // Nowadays this does what one expects, and is no longer deprecated.
    std::env::home_dir().map_or_else(BTreeMap::new, |home| look_in(&home))
}

/// The same places on Mac and Linux. Those of the other system just aren't there.
#[cfg(unix)]
fn look_in(home: &Path) -> BTreeMap<String, Found> {
    const FOLDERS: [&str; 5] = [
        "Library/LaunchAgents",
        ".config/autostart",
        ".config/systemd/user",
        ".local/share/systemd/user",
        ".config/plasma-workspace/env",
    ];
    // Run whenever a terminal opens or someone signs in.
    const FILES: [&str; 8] = [
        ".profile",
        ".bash_profile",
        ".bash_login",
        ".bashrc",
        ".zshenv",
        ".zprofile",
        ".zshrc",
        ".xprofile",
    ];
    let mut all = BTreeMap::new();
    for folder in FOLDERS {
        if let Some(found) = files_in(&home.join(folder)) {
            all.insert(format!("~/{folder}"), found);
        }
    }
    let files = FILES.iter().filter_map(|name| {
        let print = print_of(&home.join(name))?;
        let entry = Entry {
            print,
            starts: None,
        };
        Some((name.to_string(), entry))
    });
    all.insert("Home folder".into(), files.collect());
    all
}

#[cfg(windows)]
fn look() -> BTreeMap<String, Found> {
    use winreg::{enums::*, RegKey};
    let own = RegKey::predef(HKEY_CURRENT_USER);
    let everyone = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut all = BTreeMap::new();
    let mut add = |place: &str, found: Option<Found>| {
        if let Some(found) = found {
            all.insert(place.to_string(), found);
        }
    };
    let version = r"Software\Microsoft\Windows\CurrentVersion";
    let nt = r"Software\Microsoft\Windows NT\CurrentVersion";
    let list = |key: &str| values(&own, &format!(r"{version}\{key}"), &[]);
    add("Starts with Windows", list("Run"));
    add("Starts once with Windows", list("RunOnce"));
    add(
        "Starts with Windows by a policy",
        list(r"Policies\Explorer\Run"),
    );
    add(
        "Starts with Windows for everyone",
        values(&everyone, &format!(r"{version}\Run"), &[]),
    );
    add(
        "Runs at sign-in",
        values(&own, "Environment", &["UserInitMprLogonScript"]),
    );
    add(
        "Starts in place of the desktop",
        values(&own, &format!(r"{nt}\Winlogon"), &["Shell"]),
    );
    add(
        "Starts at sign-in",
        values(&own, &format!(r"{nt}\Windows"), &["Load", "Run"]),
    );
    add(
        "Scheduled task",
        tasks(&everyone, &format!(r"{nt}\Schedule\TaskCache\Tree")),
    );
    for (place, base) in [
        ("Startup folder", "APPDATA"),
        ("Startup folder for everyone", "ProgramData"),
    ] {
        if let Some(base) = std::env::var_os(base) {
            let startup = r"Microsoft\Windows\Start Menu\Programs\Startup";
            add(place, files_in(&Path::new(&base).join(startup)));
        }
    }
    all
}

/// The values of a key, or only those in `names` if there are any. A key that isn't there is
/// empty.
#[cfg(windows)]
fn values(root: &winreg::RegKey, key: &str, names: &[&str]) -> Option<Found> {
    let key = match root.open_subkey(key) {
        Ok(key) => key,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Found::new()),
        Err(_) => return None,
    };
    let wanted =
        |name: &str| names.is_empty() || names.iter().any(|n| n.eq_ignore_ascii_case(name));
    let values = key.enum_values().take(MAX_FILES).flatten();
    let found = values
        .filter(|(name, _)| wanted(name))
        .map(|(name, value)| {
            let text = value.to_string();
            let entry = Entry {
                print: text.clone(),
                starts: Some(text),
            };
            (name, entry)
        });
    Some(found.collect())
}

/// The names of all scheduled tasks. Windows doesn't let everyone read what they do.
#[cfg(windows)]
fn tasks(root: &winreg::RegKey, key: &str) -> Option<Found> {
    let mut found = Found::new();
    let mut keys = vec![(String::new(), root.open_subkey(key).ok()?)];
    while let Some((at, key)) = keys.pop() {
        for name in key.enum_keys().flatten() {
            // Not one that is new because it can only be read now.
            let Ok(inside) = key.open_subkey(&name) else {
                continue;
            };
            if found.len() >= MAX_FILES {
                return Some(found);
            }
            let path = format!("{at}{name}");
            // A folder of tasks has no id.
            if inside.get_raw_value("Id").is_ok() {
                let entry = Entry {
                    print: String::new(),
                    starts: None,
                };
                found.insert(path.clone(), entry);
            }
            keys.push((format!("{path}\\"), inside));
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn notices_what_would_run_later() {
        let t = tempfile::tempdir().unwrap();
        let put = |path: &str, text: &str| {
            let path = t.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        put(".bashrc", "one");
        put(".config/autostart/chat.desktop", "one");
        let before = look_in(t.path());
        put("notes.txt", "x");
        assert!(compare(&before, &look_in(t.path())).is_empty());

        put(".bashrc", "two");
        put(".zshenv", "new");
        put(".config/autostart/odd.desktop", "new");
        put(".config/systemd/user/default.target.wants/odd.service", "x");
        put("Library/LaunchAgents/odd.plist", "x");
        // Taking something away starts nothing.
        fs::remove_file(t.path().join(".config/autostart/chat.desktop")).unwrap();
        let expected = [
            "Home folder, .bashrc (changed)",
            "Home folder, .zshenv",
            "~/.config/autostart, odd.desktop",
            "~/.config/systemd/user, default.target.wants/odd.service",
            "~/Library/LaunchAgents, odd.plist",
        ];
        assert_eq!(compare(&before, &look_in(t.path())), expected);
    }

    #[test]
    fn a_place_it_could_not_read_before_says_nothing() {
        let entry = Entry {
            print: "x".into(),
            starts: Some("C:\\odd.exe".into()),
        };
        let found = Found::from([("odd".to_string(), entry)]);
        let now = BTreeMap::from([("Starts with Windows".to_string(), found)]);
        assert!(compare(&BTreeMap::new(), &now).is_empty());
        let before = BTreeMap::from([("Starts with Windows".to_string(), Found::new())]);
        let line = "Starts with Windows, odd: C:\\odd.exe";
        assert_eq!(compare(&before, &now), [line]);
    }

    /// Only looks at the real places, and writes to a key of its own.
    #[cfg(windows)]
    #[test]
    fn reads_the_registry() {
        use winreg::{enums::*, RegKey};
        let all = look();
        assert!(all.contains_key("Starts with Windows"));
        assert!(all.contains_key("Startup folder"));
        assert!(!all["Scheduled task"].is_empty());
        assert!(compare(&all, &all).is_empty());

        let own = RegKey::predef(HKEY_CURRENT_USER);
        let path = format!(r"Software\dmm-test-{}", std::process::id());
        let read = || {
            let found = values(&own, &path, &[]).unwrap();
            BTreeMap::from([("Test".to_string(), found)])
        };
        let before = read();
        let (key, _) = own.create_subkey(&path).unwrap();
        key.set_value("odd", &r"C:\odd.exe --quiet").unwrap();
        let now = read();
        let only = values(&own, &path, &["other"]);
        own.delete_subkey_all(&path).unwrap();
        assert_eq!(compare(&before, &now), [r"Test, odd: C:\odd.exe --quiet"]);
        assert!(only.unwrap().is_empty());
    }
}
