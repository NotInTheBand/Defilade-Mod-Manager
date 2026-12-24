//! Looks through files and folders for mods, before anything is installed. Finds the same mod
//! more than once, and mods that are installed already, so the person can choose.

use crate::{
    changes::{self, Changes},
    check::{self, Finding},
    ctx,
    extender::{self, Status, EXTENDER_FOLDER},
    game::Game,
    install,
    mods::{self, sibling},
    nexus::{self, Source},
    share::same_version,
    unpack::{has_file, MAX_BYTES},
    Result,
};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{hash_map::DefaultHasher, HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const ARCHIVES: [&str; 3] = ["zip", "7z", "rar"];
/// What browsers call a file until it is complete.
const UNFINISHED: [&str; 5] = ["crdownload", "part", "partial", "opdownload", "download"];
const MAX_DEPTH: usize = 8;
/// Enough for any folder of mods, but stops at a whole drive.
const MAX_ENTRIES: usize = 50_000;
/// What still counts as a new download.
const RECENT: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// These are looked at without being asked, so it has to stay quick.
const MAX_DOWNLOADS: usize = 12;
const MAX_DOWNLOAD: u64 = 500 * 1024 * 1024;
/// The same for mods that the person is getting one after the other, so there can be many.
const MAX_LISTED: usize = 60;
/// Archives of any kind that are looked at to find those.
const MAX_ARCHIVES: usize = 300;
/// An unfinished file that is older was given up.
const STILL_COMING: Duration = Duration::from_secs(60 * 60);
/// A folder that is newer may still be filling up.
const UNPACKING: Duration = Duration::from_secs(4);
/// How long one look into them may take. The rest waits for the next one, because nothing else can
/// be done in the window meanwhile.
const LOOK: Duration = Duration::from_secs(2);
/// What one of them may take on the disk while it is looked at.
const MAX_UNPACKED: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Default, Serialize)]
pub struct Scan {
    /// Copies of the same mod follow each other.
    pub mods: Vec<Candidate>,
    /// Archives and folders that can't be installed.
    pub failed: Vec<Failed>,
    /// Files that aren't mods.
    pub other: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Candidate {
    /// The archive or unpacked folder it is in.
    pub path: PathBuf,
    /// The same, as shown to the person.
    pub file: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub state: State,
    /// Version of the copy that is installed now.
    pub installed: Option<String>,
    /// The same mod was found more than once.
    pub repeated: bool,
    /// Worth installing. At most one of the copies of a mod is.
    pub pick: bool,
    /// What it can do beyond the game.
    pub findings: Vec<Finding>,
    /// How it differs from the installed copy, if it would replace that.
    pub changes: Option<Changes>,
    /// The person accepted all of that before. Filled in by the caller, who knows.
    pub trusted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    New,
    /// Newer than the installed one.
    Newer,
    Older,
    /// The installed one, as far as we can tell.
    Same,
    /// Installed already, but it knows its Nexus Mods page and the installed copy doesn't.
    AddsPage,
    /// Another file than the installed one, and the versions don't say which is newer.
    Different,
}

#[derive(Debug, Serialize)]
pub struct Failed {
    pub file: String,
    pub problem: String,
}

pub fn scan(game: &Game, paths: &[PathBuf]) -> Result<Scan> {
    let mut walk = Walk {
        installed: (game.mod_roots.iter())
            .flat_map(|r| [r.clone(), sibling(r, "mods_disabled")])
            .filter_map(|d| d.canonicalize().ok())
            .collect(),
        ..Walk::default()
    };
    for path in paths {
        walk.start(path)?;
    }

    let mut out = Scan {
        other: walk.other,
        failed: walk.failed,
        ..Scan::default()
    };
    let installed = mods::list(game);
    for (path, file) in walk.items {
        match candidates(game, &installed, &path, &file, MAX_BYTES) {
            Ok(found) => out.mods.extend(found),
            Err(problem) => out.failed.push(Failed { file, problem }),
        }
    }
    flag_repeats(&mut out.mods);
    Ok(out)
}

/// The same look at one mod folder, for putting back what was removed.
pub(crate) fn one(game: &Game, path: &Path, file: &str) -> Result<Candidate> {
    let found = candidates(game, &mods::list(game), path, file, MAX_BYTES)?;
    found
        .into_iter()
        .next()
        .ok_or_else(|| "No mod found there".into())
}

/// A mod waiting in the downloads folder.
#[derive(Debug, Serialize)]
pub struct Download {
    #[serde(flatten)]
    pub found: Candidate,
    /// When it was saved there, in seconds since 1970.
    pub saved: u64,
}

/// Mods among the latest downloads that aren't installed yet, or are newer than the installed
/// copy. Newest first. Looks only at archives right in this folder, and says nothing about
/// what it can't read, because nobody asked about those files.
pub fn downloads(game: &Game, dir: &Path) -> Vec<Download> {
    let now = SystemTime::now();
    let mut files: Vec<(SystemTime, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| is_archive(&e.path()))
        .filter_map(|e| {
            // Of the link itself, if it is one, so that it doesn't count as a file.
            let about = e.metadata().ok()?;
            // A browser can give a file the date it has on the server.
            let saved = about.modified().ok().max(about.created().ok())?;
            let old = now.duration_since(saved).is_ok_and(|d| d > RECENT);
            let here = about.is_file() && !only_online(&about);
            (here && about.len() <= MAX_DOWNLOAD && !old).then(|| (saved, e.path()))
        })
        .collect();
    files.sort_by(|a, b| b.cmp(a));
    files.truncate(MAX_DOWNLOADS);
    // Most downloads aren't mods, and telling by the names inside is quick.
    let of_a_mod = |name: &str| {
        name.eq_ignore_ascii_case("mod.json") || name.to_ascii_lowercase().starts_with("libsentry")
    };
    files.retain(|(_, path)| has_file(path, &of_a_mod));

    let installed = mods::list(game);
    let mut mods: Vec<Candidate> = files
        .iter()
        .filter_map(|(_, path)| {
            candidates(game, &installed, path, &name_of(path), MAX_UNPACKED).ok()
        })
        .flatten()
        .collect();
    flag_repeats(&mut mods);
    mods.retain(|m| m.pick && m.state != State::AddsPage);
    let saved = |m: &Candidate| {
        let time = files.iter().find(|(_, path)| *path == m.path)?.0;
        Some(time.duration_since(UNIX_EPOCH).ok()?.as_secs())
    };
    let mut out: Vec<Download> = mods
        .into_iter()
        .map(|found| Download {
            saved: saved(&found).unwrap_or(0),
            found,
        })
        .collect();
    out.sort_by_key(|d| std::cmp::Reverse(d.saved));
    out
}

/// A mod somebody is looking for, such as one from a list.
#[derive(Debug, Clone, Deserialize)]
pub struct Wanted {
    pub id: String,
    /// Empty if any will do.
    pub version: String,
    /// The installed copy has the right version, but not the right files.
    #[serde(default)]
    pub other_files: bool,
}

/// What is in the downloads folder of the mods somebody is looking for.
#[derive(Debug, Serialize)]
pub struct InDownloads {
    /// Changes whenever something in the folder does.
    pub mark: String,
    /// None if nothing changed since the mark that was given.
    pub files: Option<Vec<DownloadedMod>>,
    /// Downloads that aren't complete yet, of whatever kind.
    pub unfinished: usize,
    /// The newest archive, if there is no mod in it or it can't be read.
    pub no_mod: Option<NoMod>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NoMod {
    pub name: String,
    /// In seconds since 1970.
    pub saved: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DownloadedMod {
    pub id: String,
    pub version: String,
    pub path: PathBuf,
    /// In seconds since 1970.
    pub saved: f64,
}

/// Ids and versions of the mods in each archive that was looked into, by its date, size and path.
/// Some take a second to open, and there can be many.
type Known = HashMap<(SystemTime, u64, PathBuf), Vec<(String, String)>>;
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

/// Files that OneDrive, iCloud and the like keep on the internet until somebody opens them. Looking
/// into one would download it, with the window waiting for that.
fn only_online(about: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        // Offline, recall on open, recall on data access.
        const AWAY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
        std::os::windows::fs::MetadataExt::file_attributes(about) & AWAY != 0
    }
    #[cfg(target_os = "macos")]
    {
        const DATALESS: u32 = 0x4000_0000;
        std::os::macos::fs::MetadataExt::st_flags(about) & DATALESS != 0
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = about;
        false
    }
}

fn seconds(time: SystemTime) -> f64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Looks in the downloads folder for mods that are wanted and not installed, or installed in
/// another version. The version that is wanted counts before a newer one. This is asked every few
/// seconds, so it only looks into files after something has changed. `dirs` are where downloads end
/// up, because some people have them saved elsewhere.
pub fn arrived(game: &Game, dirs: &[PathBuf], wanted: &[Wanted], seen: &str) -> InDownloads {
    arrived_within(game, dirs, wanted, seen, LOOK)
}

fn arrived_within(
    game: &Game,
    dirs: &[PathBuf],
    wanted: &[Wanted],
    seen: &str,
    time: Duration,
) -> InDownloads {
    let begun = Instant::now();
    let now = SystemTime::now();
    let (mut unfinished, mut files, mut folders) = (0, Vec::new(), Vec::new());
    let inside = |dir| fs::read_dir(dir).into_iter().flatten().flatten();
    for e in dirs.iter().flat_map(inside) {
        let Some(about) = e.metadata().ok().filter(|m| !m.is_symlink()) else {
            continue;
        };
        let Some(saved) = about.modified().ok().max(about.created().ok()) else {
            continue;
        };
        let path = e.path();
        if about.is_dir() {
            // Some browsers unpack downloads by themselves, and so do many people.
            if now.duration_since(saved).is_ok_and(|d| d > UNPACKING) {
                folders.push((saved, path));
            }
        } else if is_unfinished(&path) {
            let old = now.duration_since(saved).is_ok_and(|d| d > STILL_COMING);
            unfinished += usize::from(!old);
        } else if !only_online(&about)
            && is_archive(&path)
            && about.len() > 0
            && about.len() <= MAX_DOWNLOAD
        {
            files.push((saved, about.len(), path));
        }
    }
    files.sort_by(|a, b| b.cmp(a));
    files.truncate(MAX_ARCHIVES);
    folders.sort_by(|a, b| b.cmp(a));
    folders.truncate(MAX_ARCHIVES);
    let installed = mods::list(game);
    let have = |id: &str| installed.iter().find(|m| m.id == id && m.problem.is_none());
    let mut print = DefaultHasher::new();
    (&files, &folders).hash(&mut print);
    for w in wanted {
        (&w.id, &w.version, w.other_files).hash(&mut print);
        have(&w.id).map(|m| &m.version).hash(&mut print);
    }
    let mut mark = format!("{:016x}", print.finish());
    if mark == seen {
        return InDownloads {
            mark,
            files: None,
            unfinished,
            no_mod: None,
        };
    }
    let same = |a: &str, b: &str| b.is_empty() || same_version(a, b);
    let missing =
        |w: &&Wanted| w.other_files || have(&w.id).is_none_or(|m| !same(&m.version, &w.version));
    let missing: Vec<&Wanted> = wanted.iter().filter(missing).collect();
    let mut found: Vec<DownloadedMod> = Vec::new();
    let newest = files.first().cloned();
    let mut no_mod = None;
    if !missing.is_empty() {
        let is_mod = |name: &str| name.eq_ignore_ascii_case("mod.json");
        let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        let known = known.get_or_insert_default();
        let mut names = Vec::new();
        let mut opened = false;
        for file in files {
            if names.len() == MAX_LISTED {
                break;
            }
            if !known.contains_key(&file) {
                if opened && begun.elapsed() > time {
                    // So that the next look goes on from here.
                    mark = String::new();
                    break;
                }
                if fs::File::open(&file.2).is_err() {
                    // Such as while a virus scanner holds it. It gets another try.
                    mark = String::new();
                    continue;
                }
                opened = true;
                let inside = if has_file(&file.2, &is_mod) {
                    install::names_in(game, &file.2).unwrap_or_default()
                } else {
                    Vec::new()
                };
                known.insert(file.clone(), inside);
            }
            if !known[&file].is_empty() {
                names.push((Some(file.1), file.0, file.2.clone(), known[&file].clone()));
            }
        }
        no_mod = newest
            .filter(|file| known.get(file).is_some_and(Vec::is_empty))
            .map(|(saved, _, path)| NoMod {
                name: crate::text::one_line(&name_of(&path), 80),
                saved: seconds(saved) as u64,
            });
        for (saved, path) in folders {
            let inside = names_in_folder(&path);
            names.push((None, saved, path, inside));
        }
        for (size, saved, path, inside) in names {
            for (id, version) in inside {
                let Some(w) = missing.iter().find(|w| w.id == id) else {
                    continue;
                };
                let right = same(&version, &w.version);
                // Another version is only worth something if there is none at all. A third one is
                // told, so that nobody wonders why the download doesn't help.
                if !right && have(&id).is_some_and(|m| same(&version, &m.version)) {
                    continue;
                }
                // The very file that the installed copy came from.
                let from = have(&id).and_then(|m| m.source.as_ref());
                if w.other_files && size.is_some() && from.map(|s| s.size) == size {
                    continue;
                }
                let file = DownloadedMod {
                    id,
                    version,
                    path: path.clone(),
                    saved: seconds(saved),
                };
                match found.iter_mut().find(|f| f.id == file.id) {
                    Some(f) if right && !same(&f.version, &w.version) => *f = file,
                    Some(_) => {}
                    None => found.push(file),
                }
            }
        }
    }
    InDownloads {
        mark,
        files: Some(found),
        unfinished,
        no_mod,
    }
}

/// The same as `names_in` for a folder that somebody unpacked. It can be anything, such as a whole
/// project, so this only looks where a mod's archive has its `mod.json`.
fn names_in_folder(dir: &Path) -> Vec<(String, String)> {
    const MOST: usize = 50;
    let inside = |dir: &Path| -> Vec<PathBuf> {
        let all = fs::read_dir(dir).into_iter().flatten().flatten().take(MOST);
        let folders = all.filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
        folders.map(|e| e.path()).collect()
    };
    // A link could lead to another computer.
    let mut dirs = vec![dir.to_path_buf()];
    dirs.extend(inside(dir));
    let mods = dir.join("mods");
    if fs::symlink_metadata(&mods).is_ok_and(|m| m.is_dir()) {
        dirs.extend(inside(&mods));
    }
    dirs.retain(|d| fs::symlink_metadata(d.join("mod.json")).is_ok_and(|m| m.is_file()));
    let read = dirs.iter().filter_map(|d| mods::Manifest::read(d).ok());
    read.filter(|m| !m.id.is_empty())
        .map(|m| (m.id, m.version))
        .collect()
}

fn has_ending(path: &Path, endings: &[&str]) -> bool {
    path.extension()
        .is_some_and(|x| endings.iter().any(|e| x.eq_ignore_ascii_case(e)))
}

fn is_unfinished(path: &Path) -> bool {
    has_ending(path, &UNFINISHED)
}

fn is_archive(path: &Path) -> bool {
    has_ending(path, &ARCHIVES)
}

#[derive(Default)]
struct Walk {
    installed: Vec<PathBuf>,
    seen: HashSet<PathBuf>,
    entries: usize,
    items: Vec<(PathBuf, String)>,
    failed: Vec<Failed>,
    other: Vec<String>,
}

impl Walk {
    /// A path the person chose themselves, so it always gets an answer.
    fn start(&mut self, path: &Path) -> Result<()> {
        let file = name_of(path);
        let empty = |p: &Path| fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() == 0);
        // Firefox puts an empty file with the final name beside the one it is still filling.
        let coming = is_unfinished(path) || (is_archive(path) && empty(path));
        let problem = if coming {
            "This download isn't complete yet. Wait until your browser is done, then add it. If it doesn't get any further, download it again."
        } else if !path.is_dir() {
            self.file(path, file);
            return Ok(());
        } else if Game::at(path).is_some() {
            "This is the game's own folder. Choose the one your downloads are in."
        } else if self.is_installed(path) {
            "The mods in this folder are installed already."
        } else {
            return self.folder(path, path, 0);
        };
        self.failed.push(Failed {
            file,
            problem: problem.into(),
        });
        Ok(())
    }

    fn is_installed(&self, dir: &Path) -> bool {
        dir.canonicalize()
            .is_ok_and(|d| self.installed.iter().any(|i| d.starts_with(i)))
    }

    fn item(&mut self, path: &Path, file: String) {
        // Someone can choose a folder and also a file in it.
        let real = path.canonicalize().unwrap_or_else(|_| path.into());
        if self.seen.insert(real) {
            self.items.push((path.into(), file));
        }
    }

    fn file(&mut self, path: &Path, file: String) {
        if is_archive(path) {
            self.item(path, file);
        } else {
            self.other.push(file);
        }
    }

    fn folder(&mut self, top: &Path, dir: &Path, depth: usize) -> Result<()> {
        let shown = match dir.strip_prefix(top) {
            Ok(p) if !p.as_os_str().is_empty() => p.display().to_string(),
            _ => name_of(dir),
        };
        let mut entries = Vec::new();
        for e in ctx(fs::read_dir(dir), format!("Could not read \"{shown}\""))?.flatten() {
            self.entries += 1;
            if self.entries > MAX_ENTRIES {
                return Err("There is too much in that folder to look through. Choose one with only your mods in it.".into());
            }
            entries.push(e);
        }
        let holds_loader = entries.iter().any(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("libsentry")
        });
        if dir.join("mod.json").is_file() || holds_loader {
            self.item(dir, shown);
            return Ok(());
        }
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            let Ok(kind) = e.file_type() else { continue };
            let system = ["__MACOSX", "desktop.ini", "Thumbs.db"];
            if name.starts_with('.') || system.iter().any(|s| name.eq_ignore_ascii_case(s)) {
                continue;
            }
            let file = path
                .strip_prefix(top)
                .unwrap_or(&path)
                .display()
                .to_string();
            if kind.is_file() {
                self.file(&path, file);
            } else if !kind.is_dir() || depth == MAX_DEPTH {
                self.other.push(file);
            } else if Game::at(&path).is_none() && !self.is_installed(&path) {
                if let Err(problem) = self.folder(top, &path, depth + 1) {
                    if self.entries > MAX_ENTRIES {
                        return Err(problem);
                    }
                    self.failed.push(Failed { file, problem });
                }
            }
        }
        Ok(())
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn candidates(
    game: &Game,
    installed: &[mods::Mod],
    path: &Path,
    file: &str,
    max: u64,
) -> Result<Vec<Candidate>> {
    let size = fs::metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len());
    let make = |id: &str, name: &str, version: String, state, installed, findings| Candidate {
        path: path.into(),
        file: file.into(),
        id: id.into(),
        name: name.into(),
        version,
        state,
        installed,
        repeated: false,
        pick: !matches!(state, State::Same | State::Older),
        findings,
        changes: None,
        trusted: false,
    };
    install::look(game, path, max, |found| {
        if let Some((_, folder)) = &found.extender {
            let version = extender::version_in(folder).unwrap_or_default();
            let old = (extender::status(game) == Status::Installed)
                .then(|| extender::version(game).unwrap_or_default());
            let state = match &old {
                Some(old) => compare(&version, old, size, extender::installed_zip_size(game)),
                None => State::New,
            };
            return Ok(vec![make(
                EXTENDER_FOLDER,
                extender::NAME,
                version,
                state,
                old,
                found.check_extender(),
            )]);
        }
        let mods = found.mods.iter().map(|(dir, m)| {
            let old = mods::copy_of(installed, &m.id);
            let state = match old {
                None => State::New,
                // Whatever this is, it is better than a mod that won't load.
                Some(o) if o.problem.is_some() => State::Different,
                Some(o) => {
                    let known = o.source.as_ref().map(|s| s.size);
                    let state = compare(&m.version, &o.version, size, known);
                    let page = size.and_then(|_| Source::of(path, &m.version));
                    if state == State::Same && known.is_none() && page.is_some() {
                        State::AddsPage
                    } else {
                        state
                    }
                }
            };
            let name = if m.name.is_empty() { &m.id } else { &m.name };
            let mut findings = check::folder(dir);
            let replaces = !matches!(state, State::Same | State::AddsPage);
            let changes = old.filter(|_| replaces).map(|o| {
                let source = size.and_then(|_| Source::of(path, &m.version));
                changes::between(game, o, dir, source, &findings)
            });
            // After the comparison, because this can come from the other mods and not the update.
            let others = installed
                .iter()
                .filter(|o| !o.id.eq_ignore_ascii_case(&m.id));
            let others = others.map(|o| [o.id.as_str(), o.name.as_str()]);
            check::join(
                &mut findings,
                check::mistakable([&m.id, name], file, others),
            );
            let old = old.map(|o| o.version.clone());
            let version = m.version.clone();
            Candidate {
                changes,
                ..make(&m.id, name, version, state, old, findings)
            }
        });
        Ok(mods.collect())
    })
}

/// Authors don't always change the version, so a different size also counts as a change.
fn compare(new: &str, old: &str, new_size: Option<u64>, old_size: Option<u64>) -> State {
    match compare_versions(new, old) {
        Some(Ordering::Greater) => State::Newer,
        Some(Ordering::Less) => State::Older,
        Some(Ordering::Equal) => match (new_size, old_size) {
            (Some(a), Some(b)) if a != b => State::Different,
            _ => State::Same,
        },
        None => State::Different,
    }
}

/// None if they aren't plain numbers with dots, because then only a person can tell.
fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (a.trim(), b.trim());
    if a.eq_ignore_ascii_case(b) {
        return Some(Ordering::Equal);
    }
    let numbers = |v: &str| -> Option<Vec<u64>> {
        let v = v.trim_start_matches(['v', 'V']);
        let mut n: Vec<u64> = v
            .split('.')
            .map(|p| p.parse().ok())
            .collect::<Option<_>>()?;
        while n.last() == Some(&0) {
            n.pop();
        }
        Some(n)
    };
    Some(numbers(a)?.cmp(&numbers(b)?))
}

/// Puts copies of a mod together, newest first, and leaves only that one picked.
fn flag_repeats(mods: &mut Vec<Candidate>) {
    let mut groups: Vec<Vec<Candidate>> = Vec::new();
    for m in mods.drain(..) {
        match groups
            .iter_mut()
            .find(|g| g[0].id.eq_ignore_ascii_case(&m.id))
        {
            Some(group) => group.push(m),
            None => groups.push(vec![m]),
        }
    }
    for group in &mut groups {
        let mut best = 0;
        for i in 1..group.len() {
            if newer(&group[i], &group[best]) == Ordering::Greater {
                best = i;
            }
        }
        group[..=best].rotate_right(1);
        let repeated = group.len() > 1;
        for (i, m) in group.iter_mut().enumerate() {
            m.repeated = repeated;
            m.pick &= i == 0;
        }
    }
    groups.sort_by_cached_key(|g| g[0].name.to_lowercase());
    mods.extend(groups.into_iter().flatten());
}

fn newer(a: &Candidate, b: &Candidate) -> Ordering {
    let uploads = || Some(nexus::uploaded(&a.path)?.cmp(&nexus::uploaded(&b.path)?));
    // A download with its own name can be checked for updates later.
    let kept_name = |c: &Candidate| c.path.is_file() && nexus::uploaded(&c.path).is_some();
    let saved =
        |c: &Candidate| -> Option<SystemTime> { fs::metadata(&c.path).ok()?.modified().ok() };
    compare_versions(&a.version, &b.version)
        .unwrap_or(Ordering::Equal)
        .then_with(|| uploads().unwrap_or(Ordering::Equal))
        .then_with(|| kept_name(a).cmp(&kept_name(b)))
        .then_with(|| saved(a).cmp(&saved(b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Trusted;
    use crate::install::tests::make_zip;
    use crate::mods::tests::game;
    use crate::unpack::tests::{make_7z, make_rar};

    fn add(g: &Game, item: &Path, only: Option<&[String]>) -> Result<Vec<String>> {
        let mut trusted = Trusted::default();
        for m in scan(g, &[item.into()])?.mods {
            trusted.trust(&m.id, &m.findings);
        }
        install::add(g, item, only, &trusted)
    }

    fn json(id: &str, version: &str) -> String {
        format!(r#"{{"id":"{id}","name":"{id}","version":"{version}"}}"#)
    }

    fn zip(path: &Path, id: &str, version: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        make_zip(
            path,
            &[
                (&format!("{id}/mod.json"), &json(id, version)),
                (&format!("{id}/main.gd"), "x"),
            ],
        );
    }

    /// (id, version, state, repeated, pick) of everything found.
    fn summary(s: &Scan) -> Vec<(&str, &str, State, bool, bool)> {
        s.mods
            .iter()
            .map(|m| {
                (
                    m.id.as_str(),
                    m.version.as_str(),
                    m.state,
                    m.repeated,
                    m.pick,
                )
            })
            .collect()
    }

    #[test]
    fn finds_everything_in_a_folder_and_changes_nothing() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let d = t.path().join("downloads");
        zip(&d.join("a.zip"), "a", "1");
        zip(&d.join("deeper/b.ZIP"), "b", "1");
        make_7z(
            &d.join("c.7z"),
            &[
                ("c/big.pck", &[7; 5000]),
                ("c/mod.json", json("c", "1").as_bytes()),
            ],
            0,
        );
        make_rar(
            &d.join("d.rar"),
            rars::ArchiveVersion::Rar50,
            &[
                ("d/big.pck", &[7; 5000]),
                ("d/mod.json", json("d", "1").as_bytes()),
            ],
        );
        crate::mods::tests::add(&d.join("unpacked"), "e", "");
        fs::write(d.join("unpacked/e/inner.zip"), "part of the mod").unwrap();
        fs::write(d.join("Setup.exe"), "x").unwrap();
        fs::write(d.join("desktop.ini"), "x").unwrap();
        fs::write(d.join("broken.zip"), "x").unwrap();
        make_zip(&d.join("pictures.zip"), &[("a.png", "x")]);

        let s = scan(&g, &[d.clone(), d.join("a.zip")]).unwrap();
        let ids: Vec<&str> = s.mods.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d", "e"]);
        assert!(s.mods.iter().all(|m| m.pick && m.state == State::New));
        let failed: Vec<&str> = s.failed.iter().map(|f| f.file.as_str()).collect();
        assert_eq!(failed, ["broken.zip", "pictures.zip"]);
        assert_eq!(s.other, ["Setup.exe"]);
        assert!(mods::list(&g).is_empty());
        assert_eq!(fs::read_dir(&g.dir).unwrap().count(), 0);

        for m in &s.mods {
            add(&g, &m.path, Some(std::slice::from_ref(&m.id))).unwrap();
        }
        assert_eq!(mods::list(&g).len(), 5);
        assert!(g.dir.join("mods_disabled/c/big.pck").is_file());
        assert!(d.join("unpacked/e/mod.json").is_file());
    }

    #[test]
    fn picks_the_newest_of_several_copies() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let d = t.path().join("downloads");
        zip(&d.join("1.zip"), "cool", "1.9");
        zip(&d.join("2.zip"), "cool", "1.10");
        zip(&d.join("3.zip"), "cool", "v1.2");
        // The version stayed the same, so the upload time decides.
        zip(&d.join("Z 5 1 2026-12-01T00-00Z aaa.zip"), "same", "1");
        zip(&d.join("A 5 2 2026-12-02T00-00Z bbb.zip"), "same", "1");
        // Unpacked beside its own download.
        zip(&d.join("Both 7 1 2026-12-02T00-00Z ccc.zip"), "tidy", "1");
        fs::create_dir_all(d.join("tidy")).unwrap();
        fs::write(d.join("tidy/mod.json"), json("tidy", "1")).unwrap();

        let s = scan(&g, &[d]).unwrap();
        let picked: Vec<(&str, bool, bool)> = s
            .mods
            .iter()
            .map(|m| (m.file.as_str(), m.repeated, m.pick))
            .collect();
        assert_eq!(
            picked,
            [
                ("2.zip", true, true),
                ("1.zip", true, false),
                ("3.zip", true, false),
                ("A 5 2 2026-12-02T00-00Z bbb.zip", true, true),
                ("Z 5 1 2026-12-01T00-00Z aaa.zip", true, false),
                ("Both 7 1 2026-12-02T00-00Z ccc.zip", true, true),
                ("tidy", true, false),
            ]
        );
    }

    #[test]
    fn compares_with_what_is_installed() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let old = t.path().join("old");
        for id in ["newer", "older", "same", "page", "odd"] {
            zip(&old.join(format!("{id}.zip")), id, "2.0");
            add(&g, &old.join(format!("{id}.zip")), None).unwrap();
        }
        let d = t.path().join("downloads");
        zip(&d.join("newer.zip"), "newer", "2.1");
        zip(&d.join("older.zip"), "older", "1");
        zip(&d.join("same.zip"), "same", "2");
        let known = d.join("Page 5 9 2026-12-02T00-00Z bbb.zip");
        zip(&known, "page", "2.0");
        zip(&d.join("odd.zip"), "odd", "2.0-beta");
        let s = scan(&g, std::slice::from_ref(&d)).unwrap();
        assert_eq!(
            summary(&s),
            [
                ("newer", "2.1", State::Newer, false, true),
                ("odd", "2.0-beta", State::Different, false, true),
                ("older", "1", State::Older, false, false),
                ("page", "2.0", State::AddsPage, false, true),
                ("same", "2", State::Same, false, false),
            ]
        );
        assert_eq!(s.mods[0].installed.as_deref(), Some("2.0"));

        // Once the page is known, the same file is just a duplicate, and another one isn't.
        add(&g, &known, None).unwrap();
        assert_eq!(scan(&g, &[known]).unwrap().mods[0].state, State::Same);
        let other = d.join("Page 5 10 2026-12-03T00-00Z ccc.zip");
        let files = [("mod.json", json("page", "2.0")), ("more.gd", "x".into())];
        make_zip(&other, &files.each_ref().map(|(n, b)| (*n, b.as_str())));
        assert_eq!(scan(&g, &[other]).unwrap().mods[0].state, State::Different);
    }

    #[test]
    fn a_download_that_is_not_complete_is_no_mod_yet() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        for file in [
            "Unconfirmed 81.crdownload",
            "a.zip.part",
            "a.zip",
            "b.zip.CRDOWNLOAD",
        ] {
            let path = t.path().join(file);
            fs::write(&path, if file == "a.zip" { "" } else { "x" }).unwrap();
            let s = scan(&g, &[path]).unwrap();
            assert!(s.other.is_empty(), "{file}");
            assert!(s.failed[0].problem.contains("isn't complete"), "{file}");
        }
    }

    #[test]
    fn finds_listed_mods_among_the_downloads() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let d = t.path().join("downloads");
        zip(&t.path().join("have.zip"), "have", "1");
        add(&g, &t.path().join("have.zip"), None).unwrap();
        zip(&t.path().join("other.zip"), "other", "2");
        add(&g, &t.path().join("other.zip"), None).unwrap();
        // The version on the list, and a newer one.
        zip(&d.join("a 1.zip"), "a", "v1.0");
        zip(&d.join("a 2.zip"), "a", "2.0");
        zip(&d.join("b.zip"), "b", "3");
        zip(&d.join("have.zip"), "have", "1");
        zip(&d.join("other 1.zip"), "other", "1");
        zip(&d.join("other 3.zip"), "other", "3");
        zip(&d.join("nobody.zip"), "nobody", "1");
        fs::write(d.join("c.zip"), "").unwrap();
        fs::write(d.join("c.zip.part"), "x").unwrap();
        fs::write(d.join("broken.zip"), "x").unwrap();
        let newest = |name: &str, seconds| {
            let file = fs::File::options().append(true).open(d.join(name)).unwrap();
            let later = SystemTime::now() + Duration::from_secs(seconds);
            file.set_modified(later).unwrap();
        };
        newest("broken.zip", 60);
        let want = |id: &str, version: &str| Wanted {
            id: id.into(),
            version: version.into(),
            other_files: false,
        };
        let list = [
            want("a", "1.0"),
            want("b", "4"),
            want("c", "1"),
            want("have", "1"),
            want("other", "1"),
        ];
        let dirs = [d.clone()];
        let first = arrived(&g, &dirs, &list, "");
        let mut files: Vec<(String, String)> = first
            .files
            .unwrap()
            .into_iter()
            .map(|f| (f.id, f.version))
            .collect();
        files.sort();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            files,
            [pair("a", "v1.0"), pair("b", "3"), pair("other", "1")]
        );
        assert_eq!(first.unfinished, 1);
        assert_eq!(first.no_mod.unwrap().name, "broken.zip");

        // Nothing is opened again until something changes.
        let again = arrived(&g, &dirs, &list, &first.mark);
        assert_eq!((again.files, again.unfinished), (None, 1));
        zip(&d.join("c.zip"), "c", "1");
        fs::remove_file(d.join("c.zip.part")).unwrap();
        let done = arrived(&g, &dirs, &list, &first.mark);
        assert_eq!((done.files.unwrap().len(), done.unfinished), (4, 0));
        let done = arrived(&g, &dirs, &list, &first.mark).mark;
        add(&g, &d.join("b.zip"), None).unwrap();
        assert_ne!(
            arrived(&g, &dirs, &list, &done).mark,
            done,
            "after adding one"
        );

        // A browser can save them somewhere else.
        let other = t.path().join("elsewhere");
        fs::create_dir(&other).unwrap();
        zip(&other.join("far.zip"), "far", "1");
        let both = [d.clone(), other];
        let far = arrived(&g, &both, &[want("far", "1")], "");
        assert_eq!(far.files.unwrap()[0].id, "far");

        // Neither the installed version nor the one on the list.
        zip(&d.join("third.zip"), "have", "3");
        newest("third.zip", 120);
        let third = arrived(&g, &dirs, &[want("have", "2")], "");
        assert_eq!(third.files.unwrap()[0].version, "3");
        assert_eq!(third.no_mod, None, "the newest one has a mod");
        fs::remove_file(d.join("third.zip")).unwrap();

        // The right version with the wrong files: any other copy may be the right one.
        let paths = |list: &[Wanted]| -> Vec<String> {
            let files = arrived(&g, &dirs, list, "").files.unwrap();
            files.iter().map(|f| name_of(&f.path)).collect()
        };
        // A folder full of big ones is gone through in several looks, which all get further.
        let more = |seen: &str| arrived_within(&g, &dirs, &list, seen, Duration::ZERO);
        for i in 0..3 {
            zip(&d.join(format!("late{i}.zip")), "late", &i.to_string());
        }
        let mut looks = 0;
        let mut now = more("");
        while now.mark.is_empty() {
            looks += 1;
            assert!(looks < 10, "it has to come to an end");
            now = more(&now.mark);
        }
        assert!(looks > 1);
        assert_eq!(now.mark, arrived(&g, &dirs, &list, "").mark);

        let mut have = want("have", "1");
        have.other_files = true;
        assert_eq!(paths(&[have.clone()]), ["have.zip"]);

        // Unpacked by the browser or the player, with or without a folder of its own.
        for (dir, id) in [
            ("x", "x"),
            ("y (1)/y", "y"),
            ("z/mods/z", "z"),
            ("no/a/b", "n"),
        ] {
            fs::create_dir_all(d.join(dir)).unwrap();
            fs::write(d.join(dir).join("mod.json"), json(id, "1")).unwrap();
        }
        let list = ["x", "y", "z", "n"].map(|id| want(id, "1"));
        assert!(paths(&list).is_empty(), "they may still be filling up");
        std::thread::sleep(UNPACKING + Duration::from_millis(200));
        assert_eq!(paths(&list).len(), 3);
        let all = scan(&g, &[d.join("y (1)")]).unwrap();
        assert_eq!(all.mods[0].id, "y", "adding it finds the same mod");
    }

    #[test]
    fn tells_what_an_update_changes() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let (one, two) = (json("a", "1"), json("a", "2"));
        let old = t.path().join("A 5 1 2026-12-01T00-00Z aaa.zip");
        make_zip(
            &old,
            &[
                ("a/mod.json", &one),
                ("a/main.gd", "x"),
                ("a/Same.gd", "same"),
                ("a/gone.gd", "x"),
            ],
        );
        add(&g, &old, None).unwrap();
        // Written by the mod itself, so not part of what changes.
        let dir = mods::path_of(&g, &mods::list(&g)[0]);
        fs::write(dir.join("settings.json"), "{}").unwrap();

        let new = t.path().join("A 6 2 2026-12-02T00-00Z bbb.zip");
        make_zip(
            &new,
            &[
                ("a/mod.json", &two),
                ("a/main.gd", "y"),
                ("a/same.gd", "same"),
                ("a/net.gd", "var h := HTTPRequest.new()"),
                ("a/icon.png", "x"),
            ],
        );
        let s = scan(&g, &[new, old]).unwrap();
        let changes = Changes {
            changed: 1,
            added: 1,
            gone: 1,
            new_kinds: vec![check::Kind::Internet],
            new_details: vec![],
            pages: Some((5, 6)),
        };
        assert_eq!(s.mods[0].changes, Some(changes));
        // The installed one itself has nothing to tell.
        assert_eq!((s.mods[1].state, &s.mods[1].changes), (State::Same, &None));
    }

    #[test]
    fn tells_where_an_update_reaches_now() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let zip = |name: &str, version: &str, servers: &str| {
            let file = t.path().join(name);
            let code = format!(
                "func _mod_init(_api):\n\tfor s in [{servers}]:\n\t\tHTTPRequest.new().request(\"https://\" + s)"
            );
            make_zip(
                &file,
                &[("a/mod.json", &json("a", version)), ("a/main.gd", &code)],
            );
            file
        };
        let old = zip("1.zip", "1", "'a.example'");
        let new = zip("2.zip", "2", "'a.example', 'b.' + 'example'");
        add(&g, &old, None).unwrap();
        let s = scan(&g, &[new]).unwrap();
        let changes = s.mods[0].changes.as_ref().unwrap();
        assert_eq!(changes.new_kinds, []);
        let what = (check::Kind::Internet, "b.example".to_string());
        assert_eq!(changes.new_details, [what]);
    }

    #[test]
    fn warns_about_names_in_other_letters() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let zip = |file: &str, id: &str, name: &str| {
            let file = t.path().join(file);
            let json = format!(r#"{{"id":"{id}","name":"{name}"}}"#);
            let id = format!("{id}/");
            make_zip(
                &file,
                &[
                    (&(id.clone() + "mod.json"), &json),
                    (&(id + "main.gd"), "extends Node"),
                ],
            );
            file
        };
        let told = |file: PathBuf| {
            let mut found = scan(&g, &[file]).unwrap().mods.remove(0).findings;
            assert!(found.len() < 2 && found.iter().all(|f| f.asks));
            found.pop().map(|f| (f.kind, f.places, f.details))
        };
        let glass = zip("1.zip", "glass_ui", "Glass UI");
        assert_eq!(told(glass.clone()), None);
        add(&g, &glass, None).unwrap();
        // The mod itself and its next version aren't another mod.
        assert_eq!(told(glass), None);
        assert_eq!(told(zip("2.zip", "glass_ui", "GIass UI")), None);

        let (kind, places, details) = told(zip("3.zip", "other", "GIass UI")).unwrap();
        assert_eq!(
            (kind, places),
            (check::Kind::Imitates, vec!["mod.json".into()])
        );
        let what = r#""GIass UI" looks like "Glass UI", with a capital i"#;
        assert_eq!(details, [what]);

        let (_, places, details) = told(zip("DefiIade 1 2.zip", "x", "DefiIade")).unwrap();
        assert_eq!(places, ["mod.json", "name of the file"]);
        assert_eq!(details.len(), 2);
        // Nothing gets in without the person knowing.
        let fake = zip("4.zip", "x", "DefiIade");
        let e = install::add(&g, &fake, None, &Trusted::default()).unwrap_err();
        assert!(e.contains("easy to mistake"), "{e}");
    }

    #[test]
    fn leaves_the_game_and_its_mods_alone() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        crate::mods::tests::add(&g.mod_roots[0], "a", "");
        fs::write(g.dir.join("Defilade.exe"), "").unwrap();
        fs::write(g.dir.join("Defilade.pck"), "").unwrap();
        for dir in [
            g.dir.clone(),
            g.mod_roots[0].clone(),
            g.mod_roots[0].join("a"),
        ] {
            let s = scan(&g, &[dir]).unwrap();
            assert_eq!((s.mods.len(), s.failed.len()), (0, 1));
        }
        let s = scan(&g, &[t.path().into()]).unwrap();
        assert_eq!((s.mods.len(), s.failed.len(), s.other.len()), (0, 0, 0));
    }

    #[test]
    fn knows_the_extender_packed_or_unpacked() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        fs::create_dir_all(&g.dir).unwrap();
        fs::write(g.dir.join(extender::DLL), "game").unwrap();
        let d = t.path().join("downloads");
        let script = "const SE_VERSION := \"1.2\"";
        let files = [
            (extender::DLL, "DefiladeSE -> libsentry_orig.dll"),
            ("mods/DefiladeSE/core/DefiladeSE.gd", script),
            ("mods/example/mod.json", r#"{"id":"example"}"#),
        ];
        for (name, body) in files {
            let path = d.join("SE").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }
        make_zip(&d.join("SE 3 6 2026-12-02T00-00Z bbb.zip"), &files);
        let s = scan(&g, std::slice::from_ref(&d)).unwrap();
        assert_eq!(
            summary(&s),
            [
                (EXTENDER_FOLDER, "1.2", State::New, true, true),
                (EXTENDER_FOLDER, "1.2", State::New, true, false),
            ]
        );
        for m in s.mods.iter().rev() {
            add(&g, &m.path, Some(std::slice::from_ref(&m.id))).unwrap();
            assert_eq!(extender::status(&g), Status::Installed);
            let size = fs::metadata(&m.path).ok().filter(|m| m.is_file());
            assert_eq!(extender::installed_zip_size(&g), size.map(|m| m.len()));
        }
        assert!(mods::list(&g).is_empty());
        let s = scan(&g, &[d]).unwrap();
        assert!(s.mods.iter().all(|m| m.state == State::Same && !m.pick));
    }

    #[test]
    #[cfg(unix)]
    fn refuses_links_in_an_unpacked_mod() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let d = t.path().join("downloads");
        crate::mods::tests::add(&d, "a", "");
        std::os::unix::fs::symlink("/etc/passwd", d.join("a/data.json")).unwrap();
        assert!(add(&g, &d.join("a"), None).unwrap_err().contains("links"));
        assert!(mods::list(&g).is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn a_folder_of_mods_behind_a_link_is_left_alone() {
        let t = tempfile::tempdir().unwrap();
        crate::mods::tests::add(&t.path().join("real/mods"), "a", "");
        assert_eq!(names_in_folder(&t.path().join("real")).len(), 1);
        fs::create_dir(t.path().join("pack")).unwrap();
        std::os::unix::fs::symlink(t.path().join("real/mods"), t.path().join("pack/mods")).unwrap();
        assert!(names_in_folder(&t.path().join("pack")).is_empty());
    }

    #[test]
    fn offers_only_new_downloads() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let d = t.path().join("downloads");
        for (file, id, version) in [
            ("have.zip", "have", "1"),
            ("update.zip", "update", "1"),
            ("back.zip", "back", "2"),
        ] {
            zip(&d.join(file), id, version);
            add(&g, &d.join(file), None).unwrap();
        }
        zip(&d.join("update-2.zip"), "update", "2");
        zip(&d.join("back.zip"), "back", "1");
        zip(&d.join("fresh.ZIP"), "fresh", "1");
        zip(&d.join("older/deeper.zip"), "deeper", "1");
        make_7z(
            &d.join("seven.7z"),
            &[("s/mod.json", json("seven", "1").as_bytes())],
            0,
        );
        make_rar(
            &d.join("rar.rar"),
            rars::ArchiveVersion::Rar50,
            &[("r/mod.json", json("rar", "1").as_bytes())],
        );
        make_zip(&d.join("photos.zip"), &[("a.png", "x")]);
        fs::write(d.join("broken.zip"), "no").unwrap();
        fs::write(d.join("setup.exe"), "no").unwrap();
        zip(&d.join("old.zip"), "old", "1");
        let long_ago = SystemTime::now() - Duration::from_secs(30 * 24 * 60 * 60);
        let old = fs::File::options()
            .write(true)
            .open(d.join("old.zip"))
            .unwrap();
        old.set_modified(long_ago).unwrap();

        let found = downloads(&g, &d);
        let mut ids: Vec<_> = found.iter().map(|f| f.found.id.as_str()).collect();
        ids.sort();
        // Just made, so systems that keep that date still call the old one new.
        ids.retain(|id| *id != "old");
        assert_eq!(ids, ["fresh", "rar", "seven", "update"]);
        assert!(found.iter().all(|f| f.saved > 0));
        assert!(found.windows(2).all(|w| w[0].saved >= w[1].saved));
        assert!(downloads(&g, &t.path().join("nowhere")).is_empty());
    }

    #[test]
    fn a_small_download_cannot_fill_the_disk() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let body = "x".repeat(5000);
        let files = [("a/mod.json", json("a", "1")), ("a/big.pck", body)];
        let files = files.each_ref().map(|(n, b)| (*n, b.as_bytes()));
        let texts = files.map(|(n, b)| (n, std::str::from_utf8(b).unwrap()));
        let archive = t.path().join("a.zip");
        for kind in 0..3 {
            match kind {
                0 => make_zip(&archive, &texts),
                1 => make_7z(&archive, &files, 0),
                _ => make_rar(&archive, rars::ArchiveVersion::Rar50, &files),
            }
            assert!(candidates(&g, &[], &archive, "a", 4000).is_err());
            assert!(candidates(&g, &[], &archive, "a", 6000).is_ok());
        }
    }
}
