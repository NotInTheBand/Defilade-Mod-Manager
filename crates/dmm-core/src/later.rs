//! What was set to run later while mods ran: with the computer, at sign-in, or at some time.
//! A mod that does this stays after it was removed.
//!
//! Only places that a program can use without administrator rights. Other programs use them
//! too, such as a chat program that updates itself during a game. So this only tells what is
//! new and never who did it.

use crate::{report::now, text::one_line};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::thread::JoinHandle;

const MAX_READ: u64 = 1024 * 1024;
const MAX_FILES: usize = 2_000;
const MAX_TEXT: usize = 300;

/// What is in one place, by name. For a file, a fingerprint of what is in it.
type Found = BTreeMap<String, Entry>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    print: String,
    /// What it starts, where that can be said in a line.
    starts: Option<String>,
}

/// By what the window calls each place. Nothing for one that can't be read.
type Places = BTreeMap<String, Option<Found>>;

/// What takes too long to look at after pressing Play, and when that was done, in seconds.
#[derive(Debug, Serialize, Deserialize)]
pub struct Slow {
    places: Places,
    done: u64,
}

impl Slow {
    /// Takes about a second on Windows.
    pub fn look() -> Slow {
        Slow {
            places: look_slowly(),
            done: now(),
        }
    }

    pub fn is_older_than(&self, seconds: u64) -> bool {
        now().saturating_sub(self.done) > seconds
    }

    /// If the look ended after the game started, a mod may have been faster.
    fn place(&self, name: &str, started: u64) -> Option<&Found> {
        let found = self.places.get(name)?.as_ref();
        found.filter(|_| self.done < started)
    }
}

/// How it was before a game with mods.
pub(crate) struct Later {
    places: Places,
    slow: JoinHandle<Slow>,
    /// From before Play was pressed, for a game that starts sooner than `slow` is done.
    early: Option<Slow>,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Changes {
    /// What is new or different, a line for each.
    pub lines: Vec<String>,
    /// Places that couldn't be compared.
    pub unread: Vec<String>,
}

impl Later {
    pub fn take(early: Option<Slow>) -> Later {
        Later {
            places: look(),
            slow: std::thread::spawn(Slow::look),
            early,
        }
    }

    /// `started` is when the game did, in seconds.
    pub fn changes(self, started: u64) -> Changes {
        let mut changes = compare(&self.places, &look());
        let slow = self.slow.join().ok();
        let slow = compare_slow(slow.as_ref(), self.early.as_ref(), &look_slowly(), started);
        changes.lines.extend(slow.lines);
        changes.unread.extend(slow.unread);
        changes
    }
}

fn compare_slow(slow: Option<&Slow>, early: Option<&Slow>, now: &Places, started: u64) -> Changes {
    let mut changes = Changes::default();
    for (name, now) in now {
        let from = |look: Option<&Slow>| look.and_then(|l| l.place(name, started)).cloned();
        let in_time = from(slow);
        let maybe_before = in_time.is_none();
        let before = in_time.or_else(|| from(early));
        let one = |found: Option<Found>| Places::from([(name.clone(), found)]);
        let mut found = compare(&one(before), &one(now.clone()));
        if maybe_before {
            for line in &mut found.lines {
                line.push_str(" (maybe from shortly before you played)");
            }
        }
        changes.lines.extend(found.lines);
        changes.unread.extend(found.unread);
    }
    changes
}

fn compare(before: &Places, now: &Places) -> Changes {
    let mut changes = Changes::default();
    for (place, now) in now {
        // One that couldn't be read before would make everything in it look new.
        let (Some(Some(before)), Some(now)) = (before.get(place), now) else {
            changes.unread.push(place.clone());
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
            changes.lines.push(one_line(&line, MAX_TEXT));
        }
    }
    changes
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
fn look() -> Places {
    // Nowadays this does what one expects, and is no longer deprecated.
    std::env::home_dir().map_or_else(BTreeMap::new, |home| look_in(&home))
}

/// The same places on Mac and Linux. Those of the other system just aren't there.
#[cfg(unix)]
fn look_in(home: &Path) -> Places {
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
        all.insert(format!("~/{folder}"), files_in(&home.join(folder)));
    }
    let files = FILES.iter().filter_map(|name| {
        let print = print_of(&home.join(name))?;
        let entry = Entry {
            print,
            starts: None,
        };
        Some((name.to_string(), entry))
    });
    all.insert("Home folder".into(), Some(files.collect()));
    all
}

#[cfg(unix)]
fn look_slowly() -> Places {
    Places::new()
}

#[cfg(windows)]
fn look() -> Places {
    use winreg::{enums::*, RegKey};
    let own = RegKey::predef(HKEY_CURRENT_USER);
    let everyone = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut all = BTreeMap::new();
    let mut add = |place: &str, found: Option<Found>| {
        all.insert(place.to_string(), found);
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

#[cfg(windows)]
fn look_slowly() -> Places {
    Places::from([("Scheduled task".to_string(), tasks())])
}

/// The names of the scheduled tasks that this person may see. Asks the program that comes with
/// Windows, because the registry shows them only to administrators. Takes about a second.
#[cfg(windows)]
fn tasks() -> Option<Found> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    const NO_WINDOW: u32 = 0x0800_0000;
    // By its full path, so nothing else of that name is started.
    let program = Path::new(&std::env::var_os("SystemRoot")?).join(r"System32\schtasks.exe");
    let mut child = Command::new(program)
        .args(["/query", "/fo", "csv", "/nh"])
        .creation_flags(NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        out.read_to_end(&mut bytes).map(|_| bytes)
    });
    let begun = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if begun.elapsed() < Duration::from_secs(20) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let bytes = reader.join().ok()?.ok()?;
    let found = task_names(&String::from_utf8_lossy(&bytes));
    // Windows always has some, so none means that this went wrong.
    (status.success() && !found.is_empty()).then_some(found)
}

/// From lines such as `"\Folder\Name","12/31/2026 1:00:00 PM","Ready"`. Only the name counts,
/// because the rest changes by itself.
#[cfg(any(windows, test))]
fn task_names(csv: &str) -> Found {
    let names = csv.lines().filter_map(|line| {
        let (name, _) = line.trim().strip_prefix("\"\\")?.split_once('"')?;
        let entry = Entry {
            print: String::new(),
            starts: None,
        };
        Some((name.to_string(), entry))
    });
    names.collect()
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
        assert_eq!(compare(&before, &look_in(t.path())), Changes::default());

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
        assert_eq!(compare(&before, &look_in(t.path())).lines, expected);
    }

    #[test]
    fn says_which_place_it_could_not_read() {
        let entry = Entry {
            print: "x".into(),
            starts: Some("C:\\odd.exe".into()),
        };
        let place = "Starts with Windows".to_string();
        let found = Found::from([("odd".to_string(), entry)]);
        let now = Places::from([(place.clone(), Some(found.clone()))]);
        let unread = Places::from([(place.clone(), None)]);
        let nothing_known = Changes {
            lines: vec![],
            unread: vec![place.clone()],
        };
        assert_eq!(compare(&Places::new(), &now), nothing_known);
        assert_eq!(compare(&unread, &now), nothing_known);
        assert_eq!(compare(&now, &unread), nothing_known);
        let before = Places::from([(place, Some(Found::new()))]);
        let changes = compare(&before, &now);
        assert_eq!(changes.lines, ["Starts with Windows, odd: C:\\odd.exe"]);
        assert!(changes.unread.is_empty());
    }

    #[test]
    fn a_game_that_starts_quickly_is_compared_with_an_earlier_look() {
        let places = |names: &str| Places::from([("Task".to_string(), Some(task_names(names)))]);
        let look = |names, done| Slow {
            places: places(names),
            done,
        };
        let (one, two) = ("\"\\one\"", "\"\\one\"\n\"\\two\"");
        let now = places("\"\\one\"\n\"\\two\"\n\"\\odd\"");
        let compared = |slow, early: Option<Slow>| {
            let early = early.map(|e| serde_json::to_vec(&e).unwrap());
            let early = early.map(|e| serde_json::from_slice::<Slow>(&e).unwrap());
            let changes = compare_slow(Some(&slow), early.as_ref(), &now, 10);
            (changes.lines, changes.unread.len())
        };
        let sure = vec!["Task, odd".to_string()];
        assert_eq!(compared(look(two, 9), Some(look(one, 1))), (sure, 0));
        let unsure =
            ["odd", "two"].map(|n| format!("Task, {n} (maybe from shortly before you played)"));
        assert_eq!(
            compared(look(two, 10), Some(look(one, 1))),
            (unsure.to_vec(), 0)
        );
        assert_eq!(compared(look(two, 10), None), (vec![], 1));
        assert_eq!(compared(look(two, 11), Some(look(one, 10))), (vec![], 1));
    }

    #[test]
    fn reads_the_names_of_tasks() {
        let csv = "\"\\Chat update\",\"N/A\",\"Ready\"\r\n\"\\Microsoft\\Windows\\Defrag\\Go\",\"12/31/2026 1:00:00 PM\",\"Ready\"\r\n\r\nINFO: nothing\r\n";
        let names: Vec<_> = task_names(csv).into_keys().collect();
        assert_eq!(names, ["Chat update", r"Microsoft\Windows\Defrag\Go"]);
    }

    /// Only looks at the real places, and writes to a key of its own.
    #[cfg(windows)]
    #[test]
    fn reads_the_registry() {
        use winreg::{enums::*, RegKey};
        let mut all = look();
        all.extend(look_slowly());
        // Has to work without administrator rights, which GitHub's computers don't show.
        let unread: Vec<_> = all.iter().filter(|(_, f)| f.is_none()).collect();
        assert!(unread.is_empty(), "{unread:?}");
        assert!(all.contains_key("Startup folder"));
        assert!(all["Scheduled task"]
            .as_ref()
            .is_some_and(|t| !t.is_empty()));
        assert_eq!(compare(&all, &all), Changes::default());

        let own = RegKey::predef(HKEY_CURRENT_USER);
        let path = format!(r"Software\dmm-test-{}", std::process::id());
        let read = || Places::from([("Test".to_string(), values(&own, &path, &[]))]);
        let before = read();
        let (key, _) = own.create_subkey(&path).unwrap();
        key.set_value("odd", &r"C:\odd.exe --quiet").unwrap();
        let now = read();
        let only = values(&own, &path, &["other"]);
        own.delete_subkey_all(&path).unwrap();
        assert_eq!(
            compare(&before, &now).lines,
            [r"Test, odd: C:\odd.exe --quiet"]
        );
        assert!(only.unwrap().is_empty());
    }
}
