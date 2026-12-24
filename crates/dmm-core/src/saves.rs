//! Copies the player's campaign, saved battles and game settings before each game with mods, and
//! puts them back when asked.
//!
//! In `saves_backup`, each copy is a list (`<time>-play.json`) of files by their SHA-256. The
//! files themselves are in `files`, so one that hasn't changed is stored once for all copies.
//! Every stored file is checked before it is relied on.
//!
//! A restore never throws anything away: what is there at that moment becomes a copy too.

use crate::{
    ctx, files::replace, game::Game, install, mods::sibling, scenarios, session, snapshots, Result,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FOLDER: &str = "saves_backup";
const STORE: &str = "files";
/// Each copy is a different state. Without saved battles, one is about 0.2 MB.
const KEEP: usize = 20;
/// The year 3000, in milliseconds. A later copy isn't ours, and would stay the newest forever.
const LATEST: u64 = 32_503_680_000_000;
/// For saved battles in all copies together. One battle was 22 MB in
/// December 2026.
const MAX_BYTES: u64 = 500 << 20;
/// Unknown files get this part of it on top, so a mod that writes a lot can't push out battles.
const OTHER_PART: u64 = 5;
/// From this size on, a file with the same size and time as in the newest copy isn't read again.
const LARGE: u64 = 1 << 20;
/// Stands for the contents of a file that couldn't be read.
const UNREAD: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const CAMPAIGNS: &str = "campaigns";
const BATTLES: &str = "saved_games";
/// What else is in Defilade's user folder: recordings and caches the game makes again, the
/// messages between its menu and its battles (`solo_split`), and what belongs to mods.
const SKIP: [&str; 15] = [
    snapshots::FOLDER,
    "defiladese_config.json",
    "defiladese_config.json.tmp",
    "defiladese_runtime.log",
    "defiladese_battle.log",
    "logs",
    "mods",
    "mods_disabled",
    "mods_removed",
    "play_logs",
    "sentry",
    "sentry.dat",
    "shader_cache",
    "solo_split",
    "vulkan",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    /// Before a game with mods.
    Play,
    /// Before older saves were put back.
    Restore,
}

/// What a file in the user folder belongs to. The player chooses each of these separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Campaign,
    Battles,
    Settings,
    /// Anything we don't recognise, such as saves of a newer Defilade or of a mod. Never put back
    /// without naming it.
    Other,
}

impl Kind {
    fn of(path: &str) -> Kind {
        match path.split_once('/') {
            Some((CAMPAIGNS, _)) => Kind::Campaign,
            Some((BATTLES, _)) => Kind::Battles,
            Some((top, _)) if top.ends_with("_presets") => Kind::Settings,
            None if path.ends_with(".cfg") => Kind::Settings,
            _ => Kind::Other,
        }
    }

    /// Whether files of this kind can take so much space that some may have to be left out.
    fn limited(self) -> bool {
        matches!(self, Kind::Battles | Kind::Other)
    }
}

/// What putting back one part of a copy would do.
#[derive(Debug, Serialize)]
pub struct Part {
    /// Files that would be replaced, added or taken out.
    pub changes: usize,
    /// The files and folders at the top of the user folder that those are in.
    pub names: BTreeSet<String>,
    /// Files that differ but can't be put back, because they were left out, can't be read or
    /// their copy is gone. A restore leaves these as they are.
    pub missing: usize,
    /// When the newest file was saved, in seconds. None if there are no files.
    pub now: Option<u64>,
    pub then: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Copy {
    pub id: String,
    pub made: u64,
    pub reason: Reason,
    pub campaign: Part,
    pub battles: Part,
    pub settings: Part,
    pub other: Part,
}

#[derive(Debug, Serialize)]
pub struct Saves {
    /// Newest first.
    pub copies: Vec<Copy>,
    /// Stands for the saves as they are now. `restore` wants it back, so that it can't undo
    /// something the player wasn't shown.
    pub seen: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct File {
    size: u64,
    modified: SystemTime,
    sha256: String,
    /// False if it was there but left out of the copy, to save space or because it couldn't be
    /// read.
    kept: bool,
}

impl File {
    /// Something is there, but we can't tell what.
    fn unread() -> File {
        File {
            size: 0,
            modified: UNIX_EPOCH,
            sha256: UNREAD.into(),
            kept: false,
        }
    }
}

/// What the copy before a game doesn't have.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct LeftOut {
    /// Number of saved battles that would take too much space.
    pub battles: usize,
    /// Files and folders that we don't recognise and couldn't read.
    pub unread: Vec<String>,
}

/// By path inside the user folder, with `/` between the parts.
type Files = BTreeMap<String, File>;

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What is never copied or changed.
fn skipped(path: &str) -> bool {
    // Defilade makes no such names, and only some systems see one name in them.
    if path.contains('\\') {
        return true;
    }
    let top = path.split('/').next().unwrap_or_default();
    // Windows and Mac see `Mods` as `mods`, and Windows also `mods.` and `mods::$DATA`.
    let top = top.split(':').next().unwrap_or_default();
    let top = top.trim_end_matches(['.', ' ']);
    let is = |known: &str| top.eq_ignore_ascii_case(known);
    let name = path.rsplit('/').next().unwrap_or_default();
    // The game marks a saved battle as in use with a small file called "lock" beside it.
    let lock = Kind::of(path) == Kind::Battles && (name == "lock" || name.ends_with(".lock"));
    // Notes between us and The Scenario Box, which only count for minutes.
    let notes = Path::new(path).starts_with(scenarios::SHARED);
    is(FOLDER) || top.starts_with(install::STAGING) || SKIP.iter().any(|s| is(s)) || lock || notes
}

/// Copies everything and returns its SHA-256.
fn copy_and_hash(mut from: impl Read, mut to: impl Write) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 17];
    loop {
        let n = from.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        to.write_all(&buffer[..n])?;
    }
    let hash = hasher.finalize();
    Ok(hash.iter().map(|b| format!("{b:02x}")).collect())
}

fn hash(path: &Path) -> io::Result<String> {
    copy_and_hash(fs::File::open(path)?, io::sink())
}

/// The files to look after. `known` is the newest copy, which saves reading large files again.
fn list(root: &Path, known: &Files) -> Result<Files> {
    fn walk(root: &Path, at: &str, known: &Files, out: &mut Files) -> Result<()> {
        let unreadable = |path: &str| format!("Could not read your saves ({path})");
        for entry in ctx(fs::read_dir(root.join(at)), unreadable(at))? {
            let entry = ctx(entry, unreadable(at))?;
            // The game doesn't make names that aren't text, so one is left alone.
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let path = if at.is_empty() {
                name
            } else {
                format!("{at}/{name}")
            };
            if skipped(&path) {
                continue;
            }
            // Saves we know have to be copied. Something else that can't be read shouldn't keep
            // the player from the game, but it is written down and never changed.
            let unread = |out: &mut Files, e: String| {
                if Kind::of(&path) != Kind::Other {
                    return Err(e);
                }
                out.insert(path.clone(), File::unread());
                Ok(())
            };
            // Doesn't follow links, so a mod can't point this at some other folder.
            let meta = match ctx(entry.metadata(), unreadable(&path)) {
                Ok(meta) => meta,
                Err(e) => {
                    unread(out, e)?;
                    continue;
                }
            };
            if meta.is_dir() {
                // A folder of known saves has a kind of its own only with a file name behind it.
                let known_saves = Kind::of(&format!("{path}/x")) != Kind::Other;
                match walk(root, &path, known, out) {
                    Err(e) if known_saves => return Err(e),
                    Err(e) => unread(out, e)?,
                    Ok(()) => {}
                }
            } else if meta.is_file() {
                match look(&entry.path(), &meta, known.get(&path)) {
                    Ok(file) => {
                        out.insert(path, file);
                    }
                    Err(e) => unread(out, format!("{}: {e}", unreadable(&path)))?,
                }
            }
        }
        Ok(())
    }
    fn look(at: &Path, meta: &fs::Metadata, known: Option<&File>) -> io::Result<File> {
        let size = meta.len();
        // A list can't hold a date before 1970, which Windows gives a file without one.
        let modified = meta.modified()?.max(UNIX_EPOCH);
        let same = |f: &&File| {
            size >= LARGE && f.size == size && f.modified == modified && f.sha256 != UNREAD
        };
        let sha256 = match known.filter(same) {
            Some(file) => file.sha256.clone(),
            None => hash(at)?,
        };
        Ok(File {
            size,
            modified,
            sha256,
            kept: true,
        })
    }
    let mut out = Files::new();
    if root.is_dir() {
        walk(root, "", known, &mut out)?;
    }
    Ok(out)
}

/// True if this file, or a folder it is in, was there but couldn't be read.
fn is_unread(files: &Files, path: &str) -> bool {
    let folders = path.match_indices('/').map(|(i, _)| &path[..i]);
    let mut all = folders.chain([path]);
    all.any(|p| files.get(p).is_some_and(|f| f.sha256 == UNREAD))
}

fn fingerprint(files: &Files) -> String {
    let mut hasher = DefaultHasher::new();
    files.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

/// The files that differ between two states.
fn differences<'a>(a: &'a Files, b: &'a Files) -> Vec<&'a str> {
    let same = |path: &str, file: &File| b.get(path).is_some_and(|f| f.sha256 == file.sha256);
    let changed = a.iter().filter(|(path, file)| !same(path, file));
    let extra = b.iter().filter(|(path, _)| !a.contains_key(*path));
    changed.chain(extra).map(|(p, _)| p.as_str()).collect()
}

fn user_data(game: &Game) -> Option<&Path> {
    game.loader_config.as_deref()?.parent()
}

fn folder(game: &Game) -> Option<PathBuf> {
    game.mod_roots.first().map(|r| sibling(r, FOLDER))
}

/// The time and reason in a copy's name, such as `1797900000000-play`.
fn parse(id: &str) -> Option<(u64, Reason)> {
    let (time, reason) = id.split_once('-')?;
    let reason = match reason {
        "play" => Reason::Play,
        "restore" => Reason::Restore,
        _ => return None,
    };
    // Only digits, because this is also what keeps an id from leading to another folder.
    let digits = !time.is_empty() && time.bytes().all(|b| b.is_ascii_digit());
    let time = digits.then(|| time.parse().ok())??;
    (time < LATEST).then_some((time, reason))
}

/// Names of the copies, newest first.
fn ids(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut ids: Vec<_> = entries
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".json")?.to_string()))
        .filter_map(|id| Some((parse(&id)?.0, id)))
        .collect();
    ids.sort_by(|a, b| b.cmp(a));
    ids.into_iter().map(|(_, id)| id).collect()
}

fn list_file(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.json"))
}

/// Reads the list of a copy. A mod could have changed it, so nothing in it is trusted.
fn read(folder: &Path, id: &str) -> io::Result<Files> {
    let mut files: Files = serde_json::from_slice(&fs::read(list_file(folder, id))?)?;
    files.retain(|path, file| {
        let hash = &file.sha256;
        !skipped(path) && is_hash(hash)
    });
    Ok(files)
}

fn is_hash(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn stored(folder: &Path, file: &File) -> PathBuf {
    folder.join(STORE).join(&file.sha256)
}

/// Reads the whole stored file to see that it is still what was copied.
fn intact(folder: &Path, file: &File) -> bool {
    hash(&stored(folder, file)).is_ok_and(|h| h == file.sha256)
}

/// Copies one file with the time it was saved, but only if it is the one we expect.
fn put(from: &Path, to: &Path, file: &File) -> io::Result<()> {
    replace(to, |out| {
        if copy_and_hash(fs::File::open(from)?, &mut *out)? != file.sha256 {
            return Err(io::Error::other("the file changed or is damaged"));
        }
        out.set_modified(file.modified)
    })
}

fn write(folder: &Path, id: &str, files: &Files) -> io::Result<()> {
    let bytes = serde_json::to_vec(files)?;
    replace(&list_file(folder, id), |out| out.write_all(&bytes))
}

/// Shares out the space for large files. The same file in several copies takes its space once.
struct Space {
    counted: BTreeSet<String>,
    battles: u64,
    other: u64,
}

impl Space {
    fn new(max: u64) -> Self {
        Space {
            counted: BTreeSet::new(),
            battles: max,
            other: max / OTHER_PART,
        }
    }

    /// Marks what doesn't fit as not kept. The files saved last go first. `needed` always fits.
    fn choose(&mut self, files: &mut Files, needed: &[String]) {
        let limited = files
            .iter_mut()
            .filter(|(p, f)| Kind::of(p).limited() && f.kept);
        let mut limited: Vec<_> = limited.collect();
        limited.sort_by_key(|(p, f)| (!needed.contains(p), std::cmp::Reverse(f.modified)));
        for (path, file) in limited {
            if self.counted.contains(&file.sha256) {
                continue;
            }
            let left = match Kind::of(path) {
                Kind::Battles => &mut self.battles,
                _ => &mut self.other,
            };
            file.kept = file.size <= *left || needed.contains(path);
            if file.kept {
                *left = left.saturating_sub(file.size);
                self.counted.insert(file.sha256.clone());
            }
        }
    }
}

/// Makes a copy. `needed` are paths that must be in it whatever space they take.
fn copy_all(
    root: &Path,
    mut files: Files,
    folder: &Path,
    reason: Reason,
    needed: &[String],
    max: u64,
) -> Result<(String, Files)> {
    Space::new(max).choose(&mut files, needed);
    for (path, file) in files.iter_mut().filter(|(_, f)| f.kept) {
        // A damaged one is replaced here, which mends the older copies as well.
        if intact(folder, file) {
            continue;
        }
        let from = root.join(path);
        if let Err(e) = put(&from, &stored(folder, file), file) {
            // If the file itself is the trouble, such as one that some program is writing.
            let at_fault = hash(&from).map_or(true, |h| h != file.sha256);
            if !at_fault || Kind::of(path) != Kind::Other || needed.contains(path) {
                return ctx(Err(e), format!("Could not copy your saves ({path})"));
            }
            *file = File::unread();
        }
    }
    // Always newer than the others, even if the computer's clock was set back.
    let newest = ids(folder).first().and_then(|id| parse(id)).map(|p| p.0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let made = now.max(newest.map_or(0, |n| n + 1));
    let reason = match reason {
        Reason::Play => "play",
        Reason::Restore => "restore",
    };
    let id = format!("{made}-{reason}");
    ctx(write(folder, &id, &files), "Could not copy your saves")?;
    Ok((id, files))
}

/// Removes the oldest copies, then the oldest large files, then what no copy needs any more.
fn clean(folder: &Path, max: u64) -> io::Result<()> {
    use io::ErrorKind::{InvalidData, UnexpectedEof};
    let ids = ids(folder);
    for id in ids.iter().skip(KEEP) {
        fs::remove_file(list_file(folder, id))?;
    }
    let mut space = Space::new(max);
    let mut used = BTreeSet::new();
    for id in ids.iter().take(KEEP) {
        let mut files = match read(folder, id) {
            Ok(files) => files,
            // Its list is damaged, so nothing can be put back from it.
            Err(e) if matches!(e.kind(), InvalidData | UnexpectedEof) => continue,
            // It may be readable later, so its files have to stay.
            Err(e) => return Err(e),
        };
        let before = files.clone();
        space.choose(&mut files, &[]);
        if files != before {
            write(folder, id, &files)?;
        }
        used.extend(files.into_values().filter(|f| f.kept).map(|f| f.sha256));
    }
    for entry in fs::read_dir(folder.join(STORE))? {
        let entry = entry?;
        let name = entry.file_name().into_string().unwrap_or_default();
        // Only what we put there, in case this leads to some other folder.
        let ours = is_hash(name.strip_suffix(".dmm-tmp").unwrap_or(&name));
        if ours && !used.contains(&name) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

fn newest(folder: &Path) -> Option<(String, Files)> {
    let id = ids(folder).into_iter().next()?;
    let files = read(folder, &id).ok()?;
    Some((id, files))
}

/// Called before a game with mods. The same saves aren't kept twice in a row.
pub(crate) fn keep(game: &Game) -> Result<LeftOut> {
    let (Some(root), Some(folder)) = (user_data(game), folder(game)) else {
        return Ok(LeftOut::default());
    };
    let before = newest(&folder);
    let known = before.as_ref().map(|(_, files)| files.clone());
    let copy = |known: &Files| {
        let now = list(root, known)?;
        if now.is_empty() {
            return Ok(None);
        }
        copy_all(root, now, &folder, Reason::Play, &[], MAX_BYTES).map(Some)
    };
    // If the newest list is wrong about a large file, reading everything again helps.
    let made = copy(&known.unwrap_or_default()).or_else(|_| copy(&Files::new()))?;
    let Some((_, now)) = made else {
        return Ok(LeftOut::default());
    };
    // From here on there is a copy, so a failure to clean up shouldn't stop the game.
    if let Some((id, old)) = before {
        if differences(&now, &old).is_empty() {
            let _ = fs::remove_file(list_file(&folder, &id));
        }
    }
    let _ = clean(&folder, MAX_BYTES);
    let left_out = |(path, file): &(&String, &File)| !file.kept && Kind::of(path) == Kind::Battles;
    let unread = now.iter().filter(|(_, file)| file.sha256 == UNREAD);
    Ok(LeftOut {
        battles: now.iter().filter(left_out).count(),
        unread: unread.map(|(path, _)| path.clone()).collect(),
    })
}

pub fn view(game: &Game) -> Result<Saves> {
    let (Some(root), Some(folder)) = (user_data(game), folder(game)) else {
        return Err("Defilade's saves weren't found".into());
    };
    let now = list(root, &newest(&folder).unwrap_or_default().1)?;
    let mut copies = vec![];
    for id in ids(&folder) {
        let (Some((made, reason)), Ok(then)) = (parse(&id), read(&folder, &id)) else {
            continue;
        };
        // Only a quick look. `restore` reads the files themselves.
        let there = |path: &&str| match then.get(*path) {
            _ if is_unread(&now, path) || is_unread(&then, path) => false,
            Some(file) => {
                let meta = fs::metadata(stored(&folder, file));
                file.kept && meta.is_ok_and(|m| m.len() == file.size)
            }
            None => true, // It would be taken out.
        };
        let (changed, missing): (Vec<_>, Vec<_>) =
            differences(&now, &then).into_iter().partition(there);
        let part = |kind: Kind| {
            let newest = |files: &Files| {
                let files = files.iter().filter(|(p, _)| Kind::of(p) == kind);
                files.map(|(_, f)| seconds(f.modified)).max()
            };
            let changed: Vec<_> = changed.iter().filter(|p| Kind::of(p) == kind).collect();
            let top = |p: &&&str| p.split('/').next().map(String::from);
            Part {
                changes: changed.len(),
                names: changed.iter().filter_map(top).collect(),
                missing: missing.iter().filter(|p| Kind::of(p) == kind).count(),
                now: newest(&now),
                then: newest(&then),
            }
        };
        copies.push(Copy {
            made: Duration::from_millis(made).as_secs(),
            reason,
            campaign: part(Kind::Campaign),
            battles: part(Kind::Battles),
            settings: part(Kind::Settings),
            other: part(Kind::Other),
            id,
        });
    }
    Ok(Saves {
        copies,
        seen: fingerprint(&now),
    })
}

/// Refuses a path that leads through a link, or to something that isn't a file.
fn check_target(root: &Path, path: &Path) -> Result<()> {
    // All of it first, because a later part can matter even if an earlier one isn't there yet.
    if !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("{} isn't a normal file", path.display()));
    }
    let mut at = root.to_path_buf();
    let mut parts = path.components().peekable();
    while let Some(part) = parts.next() {
        at.push(part);
        let Ok(meta) = fs::symlink_metadata(&at) else {
            at.pop();
            break; // Not there yet.
        };
        let fine = match parts.peek() {
            Some(_) => meta.is_dir(),
            None => meta.is_file(),
        };
        if !fine {
            return Err(format!(
                "{} is a link or isn't a normal file, so nothing was changed",
                at.display()
            ));
        }
    }
    if !root.exists() {
        return Ok(()); // The game's folder is made anew.
    }
    // A folder can have more than one name, so ask for the real one.
    let real = root
        .canonicalize()
        .and_then(|r| Ok((at.canonicalize()?, r)));
    let (real, root) = ctx(real, format!("Could not read {}", at.display()))?;
    let name = real.strip_prefix(root).unwrap_or(&real).to_string_lossy();
    if skipped(&name.replace('\\', "/")) {
        return Err(format!(
            "{} isn't part of your saves, so nothing was changed",
            at.display()
        ));
    }
    Ok(())
}

/// What goes comes first. Windows and Mac don't tell `Front.json` from `front.json`, so taking
/// out one after writing the other would leave neither.
fn in_order<'a>(then: &Files, paths: &'a [String]) -> Vec<&'a String> {
    let mut paths: Vec<_> = paths.iter().collect();
    paths.sort_by_key(|p| then.contains_key(*p));
    paths
}

/// Makes these files the same as in the copy.
fn apply(root: &Path, folder: &Path, then: &Files, paths: &[String]) -> Result<()> {
    for path in paths {
        check_target(root, Path::new(path))?;
    }
    for path in in_order(then, paths) {
        let to = root.join(path);
        let done = match then.get(path) {
            Some(file) => put(&stored(folder, file), &to, file),
            None if to.exists() => fs::remove_file(&to),
            None => Ok(()),
        };
        ctx(done, format!("Could not put back {path}"))?;
    }
    Ok(())
}

/// Puts back the chosen kinds of files and leaves the rest alone. `seen` is from the `view` the
/// player decided on. Returns the files that stay as they are because the copy doesn't have
/// them, or has them damaged.
pub fn restore(game: &Game, id: &str, kinds: &[Kind], seen: &str) -> Result<Vec<String>> {
    // Also covers the time between Play and the game's start.
    if session::active(game) {
        return Err("Defilade is running, or has only just closed. Try again when it has been closed for a few seconds.".into());
    }
    let (Some(root), Some(folder)) = (user_data(game), folder(game)) else {
        return Err("Defilade's saves weren't found".into());
    };
    if !ids(&folder).iter().any(|i| i == id) {
        return Err("That copy is no longer there".into());
    }
    let then = ctx(read(&folder, id), "Could not read that copy")?;
    let now = list(root, &newest(&folder).unwrap_or_default().1)?;
    if fingerprint(&now) != seen {
        return Err("Your saves have changed since you opened that window, so nothing was put back. Open it again to see the newer ones.".into());
    }
    let chosen = differences(&now, &then).into_iter();
    let chosen = chosen.filter(|p| kinds.contains(&Kind::of(p)));
    let usable = |p: &String| {
        !is_unread(&now, p)
            && !is_unread(&then, p)
            && then.get(p).is_none_or(|f| f.kept && intact(&folder, f))
    };
    let (paths, missing): (Vec<_>, Vec<_>) = chosen.map(String::from).partition(usable);
    if paths.is_empty() && !missing.is_empty() {
        return Err("The files in that copy are damaged, missing or couldn't be read, so nothing was changed. Try another copy.".into());
    }
    let (kept, before) = copy_all(root, now, &folder, Reason::Restore, &paths, MAX_BYTES)?;
    apply(root, &folder, &then, &paths).map_err(|e| {
        let e = e.trim_end_matches('.');
        // Don't leave a mix of old and new files.
        match apply(root, &folder, &before, &paths) {
            Ok(()) => format!("{e}. Your saves are as they were."),
            Err(_) => format!(
                "{e}. What you had is in the copy {kept}, in {}",
                folder.display()
            ),
        }
    })?;
    Ok(missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{game, mac_game};

    const CAMPAIGN: &str = "campaigns/front.json";
    const BATTLE: &str = "saved_games/game/0123456789abcdef/g1.dsav";
    const ALL: &[Kind] = &[Kind::Campaign, Kind::Battles, Kind::Settings, Kind::Other];

    fn save(g: &Game, path: &str, text: &str) {
        let to = user_data(g).unwrap().join(path);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, text).unwrap();
    }

    fn text(g: &Game, path: &str) -> Option<String> {
        fs::read_to_string(user_data(g).unwrap().join(path)).ok()
    }

    fn player(g: &Game) {
        save(g, CAMPAIGN, "day 1");
        save(g, "display.cfg", "low");
        save(g, "help.cfg", "seen");
    }

    fn put_back(g: &Game, copy: usize, kinds: &[Kind]) -> Result<Vec<String>> {
        let v = view(g).unwrap();
        restore(g, &v.copies[copy].id, kinds, &v.seen)
    }

    #[test]
    fn puts_back_only_what_was_chosen() {
        let t = tempfile::tempdir().unwrap();
        for g in [game(&t.path().join("a")), mac_game(&t.path().join("b"))] {
            player(&g);
            let old = SystemTime::now() - Duration::from_secs(86400);
            let path = user_data(&g).unwrap().join(CAMPAIGN);
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(old).unwrap();
            drop(file);
            keep(&g).unwrap();

            save(&g, CAMPAIGN, "broken by a mod");
            save(&g, "campaigns/extra.json", "from a mod");
            save(&g, "display.cfg", "high");
            fs::remove_file(user_data(&g).unwrap().join("help.cfg")).unwrap();
            let v = view(&g).unwrap();
            assert_eq!(v.copies.len(), 1);
            let c = &v.copies[0];
            assert_eq!((c.campaign.changes, c.settings.changes), (2, 2));
            assert_eq!(c.campaign.then, Some(seconds(old)));
            assert!(c.campaign.now > c.campaign.then);

            put_back(&g, 0, &[Kind::Campaign]).unwrap();
            assert_eq!(text(&g, CAMPAIGN).as_deref(), Some("day 1"));
            assert_eq!(text(&g, "campaigns/extra.json"), None);
            assert_eq!(text(&g, "display.cfg").as_deref(), Some("high"));
            assert_eq!(text(&g, "help.cfg"), None);
            let modified = fs::metadata(&path).unwrap().modified().unwrap();
            assert_eq!(seconds(modified), seconds(old));

            // The undo can be undone.
            let v = view(&g).unwrap();
            assert_eq!(v.copies[0].reason, Reason::Restore);
            put_back(&g, 0, ALL).unwrap();
            assert_eq!(text(&g, CAMPAIGN).as_deref(), Some("broken by a mod"));
            assert_eq!(
                text(&g, "campaigns/extra.json").as_deref(),
                Some("from a mod")
            );
        }
    }

    #[test]
    fn saved_battles_and_unknown_files_are_only_put_back_when_chosen() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        save(&g, "ui_presets/mine.json", "small");
        save(&g, BATTLE, "turn 1");
        save(&g, "new_in_2027/a.sav", "old");
        save(&g, "saved_games/game/0123456789abcdef/lock", "1");
        keep(&g).unwrap();
        let later = "saved_games/game/fedcba9876543210/g1.dsav";
        save(&g, CAMPAIGN, "day 2");
        save(&g, "display.cfg", "high");
        save(&g, "ui_presets/mine.json", "large");
        save(&g, BATTLE, "turn 9");
        save(&g, later, "saved since");
        save(&g, "new_in_2027/a.sav", "new");
        save(&g, "mod_save.json", "from a mod");

        let v = view(&g).unwrap();
        let c = &v.copies[0];
        assert_eq!((c.campaign.changes, c.battles.changes), (1, 2));
        assert_eq!((c.settings.changes, c.other.changes), (2, 2));
        let names: Vec<_> = c.other.names.iter().map(String::as_str).collect();
        assert_eq!(names, ["mod_save.json", "new_in_2027"]);

        put_back(&g, 0, &[Kind::Campaign, Kind::Settings]).unwrap();
        assert_eq!(text(&g, CAMPAIGN).as_deref(), Some("day 1"));
        assert_eq!(text(&g, "ui_presets/mine.json").as_deref(), Some("small"));
        assert_eq!(text(&g, BATTLE).as_deref(), Some("turn 9"));
        assert_eq!(text(&g, later).as_deref(), Some("saved since"));
        assert_eq!(text(&g, "new_in_2027/a.sav").as_deref(), Some("new"));
        assert_eq!(text(&g, "mod_save.json").as_deref(), Some("from a mod"));

        put_back(&g, 1, &[Kind::Battles]).unwrap();
        assert_eq!(text(&g, BATTLE).as_deref(), Some("turn 1"));
        assert_eq!(text(&g, later), None);
        assert_eq!(text(&g, "new_in_2027/a.sav").as_deref(), Some("new"));

        // The battle saved since is in the copy made on the way.
        put_back(&g, 0, &[Kind::Battles]).unwrap();
        assert_eq!(text(&g, later).as_deref(), Some("saved since"));
        put_back(&g, 3, &[Kind::Other]).unwrap();
        assert_eq!(text(&g, "new_in_2027/a.sav").as_deref(), Some("old"));
        assert_eq!(text(&g, "mod_save.json"), None);
    }

    fn stored_files(g: &Game) -> Vec<PathBuf> {
        let files = fs::read_dir(folder(g).unwrap().join(STORE)).unwrap();
        files.map(|f| f.unwrap().path()).collect()
    }

    #[test]
    fn an_unchanged_battle_is_stored_once() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        save(&g, BATTLE, "a long battle");
        for day in 1..=6 {
            save(&g, CAMPAIGN, &format!("day {day}"));
            assert_eq!(keep(&g).unwrap(), LeftOut::default());
        }
        assert_eq!(view(&g).unwrap().copies.len(), 6);
        assert_eq!(stored_files(&g).len(), 7);
        // Files go when no copy needs them any more.
        for day in 7..7 + KEEP {
            save(&g, CAMPAIGN, &format!("day {day}"));
            save(&g, BATTLE, "another battle");
            keep(&g).unwrap();
        }
        assert_eq!(stored_files(&g).len(), KEEP + 1);
    }

    #[test]
    fn battles_left_out_to_save_space_are_never_taken_from_the_player() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let (root, dir) = (user_data(&g).unwrap(), folder(&g).unwrap());
        let battle = |n: u64, text: &str| {
            let path = format!("saved_games/game/{n:016x}/g1.dsav");
            save(&g, &path, text);
            let file = fs::File::options().write(true).open(root.join(&path));
            let time = UNIX_EPOCH + Duration::from_secs(1_000_000 + n);
            file.unwrap().set_modified(time).unwrap();
            path
        };
        player(&g);
        let (old, new) = (battle(1, "0123456789"), battle(2, "abcdefghij"));
        let copy = |max| {
            let now = list(root, &Files::new()).unwrap();
            let made = copy_all(root, now, &dir, Reason::Play, &[], max).unwrap();
            clean(&dir, max).unwrap();
            made.1
        };
        // Room for one of the two, so the one saved last is kept.
        let files = copy(15);
        assert!(files[&new].kept && !files[&old].kept && files[CAMPAIGN].kept);

        battle(1, "played on");
        battle(2, "played on too");
        let v = view(&g).unwrap();
        assert_eq!(
            (v.copies[0].battles.changes, v.copies[0].battles.missing),
            (1, 1)
        );
        assert_eq!(put_back(&g, 0, ALL).unwrap(), [old.as_str()]);
        assert_eq!(text(&g, &old).as_deref(), Some("played on"));
        assert_eq!(text(&g, &new).as_deref(), Some("abcdefghij"));

        // A newer copy takes the space of an older one, which keeps its campaign.
        battle(2, "klmnopqrst");
        fs::remove_file(root.join(&old)).unwrap();
        copy(15);
        let v = view(&g).unwrap();
        let first = read(&dir, &v.copies.last().unwrap().id).unwrap();
        assert!(!first[&new].kept && first[CAMPAIGN].kept);
        assert!(newest(&dir).unwrap().1[&new].kept);
    }

    #[test]
    fn what_a_restore_replaces_is_copied_whatever_its_size() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        save(&g, BATTLE, "0123456789");
        let (root, dir) = (user_data(&g).unwrap(), folder(&g).unwrap());
        let now = list(root, &Files::new()).unwrap();
        let needed = [BATTLE.to_string()];
        let made = copy_all(root, now, &dir, Reason::Restore, &needed, 0).unwrap();
        assert!(made.1[BATTLE].kept);
    }

    #[test]
    fn a_damaged_or_missing_file_is_noticed_and_mended() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        save(&g, BATTLE, "turn 1");
        keep(&g).unwrap();
        let dir = folder(&g).unwrap();
        let battle = stored(&dir, &newest(&dir).unwrap().1[BATTLE]);

        for damage in [Some("turn X"), Some("cut"), None] {
            match damage {
                Some(text) => fs::write(&battle, text).unwrap(),
                None => fs::remove_file(&battle).unwrap(),
            }
            save(&g, CAMPAIGN, "day 2");
            save(&g, BATTLE, "turn 9");
            let last = view(&g).unwrap().copies.len() - 1;
            // On its own it can't be put back. With others, those still are.
            assert!(put_back(&g, last, &[Kind::Battles]).is_err());
            assert_eq!(put_back(&g, last, ALL).unwrap(), [BATTLE]);
            assert_eq!(text(&g, BATTLE).as_deref(), Some("turn 9"));
            assert_eq!(text(&g, CAMPAIGN).as_deref(), Some("day 1"));
        }

        // The next copy of the same battle stores it again, for the old copies too.
        save(&g, BATTLE, "turn 1");
        keep(&g).unwrap();
        save(&g, BATTLE, "turn 9");
        let last = view(&g).unwrap().copies.len() - 1;
        assert!(put_back(&g, last, &[Kind::Battles]).unwrap().is_empty());
        assert_eq!(text(&g, BATTLE).as_deref(), Some("turn 1"));
    }

    #[test]
    fn a_changed_list_cannot_reach_other_files() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        keep(&g).unwrap();
        let dir = folder(&g).unwrap();
        let (id, files) = newest(&dir).unwrap();
        for bad in ["../../outside.txt", "/outside.txt", "a/../../outside.txt"] {
            let mut files = files.clone();
            files.insert(bad.into(), files[CAMPAIGN].clone());
            super::write(&dir, &id, &files).unwrap();
            let e = put_back(&g, 0, &[Kind::Other]).unwrap_err();
            assert!(e.contains("normal file"), "{e}");
            fs::remove_file(list_file(&dir, &ids(&dir)[0])).unwrap();
        }
        let mut other = files.clone();
        other.insert("mods/x/main.gd".into(), files[CAMPAIGN].clone());
        super::write(&dir, &id, &other).unwrap();
        assert_eq!(read(&dir, &id).unwrap(), files);
        // A list that can't be read is left out, and doesn't get in the way.
        fs::write(list_file(&dir, &id), "{").unwrap();
        assert!(view(&g).unwrap().copies.is_empty());
        keep(&g).unwrap();
        assert_eq!(view(&g).unwrap().copies.len(), 1);
    }

    #[test]
    fn refuses_when_there_is_progress_the_player_was_not_shown() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        keep(&g).unwrap();
        save(&g, CAMPAIGN, "day 2");
        let v = view(&g).unwrap();
        save(&g, CAMPAIGN, "day 30, much later");
        let e = restore(&g, &v.copies[0].id, ALL, &v.seen).unwrap_err();
        assert!(e.contains("changed since"), "{e}");
        assert_eq!(text(&g, CAMPAIGN).as_deref(), Some("day 30, much later"));
        assert_eq!(view(&g).unwrap().copies.len(), 1);
    }

    #[test]
    fn leaves_out_recordings_mods_and_their_settings() {
        let t = tempfile::tempdir().unwrap();
        // On Mac the copies are in the user folder themselves.
        let g = mac_game(t.path());
        player(&g);
        for skipped in SKIP {
            save(&g, skipped, "x");
        }
        keep(&g).unwrap();
        for skipped in SKIP {
            save(&g, skipped, "changed");
        }
        save(&g, CAMPAIGN, "day 2");
        keep(&g).unwrap();
        let copies = folder(&g).unwrap();
        assert_eq!(newest(&copies).unwrap().1.len(), 3);
        put_back(&g, 1, ALL).unwrap();
        for skipped in SKIP {
            assert_eq!(text(&g, skipped).as_deref(), Some("changed"));
        }
    }

    #[test]
    fn keeps_a_limited_number_of_different_copies() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        keep(&g).unwrap();
        assert!(view(&g).unwrap().copies.is_empty());
        player(&g);
        keep(&g).unwrap();
        keep(&g).unwrap();
        assert_eq!(view(&g).unwrap().copies.len(), 1);
        for day in 0..KEEP + 5 {
            save(&g, CAMPAIGN, &format!("day {day}"));
            keep(&g).unwrap();
        }
        let v = view(&g).unwrap();
        assert_eq!(v.copies.len(), KEEP);
        assert_eq!(v.copies[0].campaign.changes, 0);
        assert_eq!(v.copies[1].campaign.changes, 1);
    }

    #[test]
    fn only_takes_the_id_of_a_copy() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        keep(&g).unwrap();
        let seen = view(&g).unwrap().seen;
        for bad in ["", "files", "../mods", "+1-play", "1-play/../..", "1-play"] {
            assert!(restore(&g, bad, ALL, &seen).is_err(), "{bad}");
        }
        assert_eq!(text(&g, CAMPAIGN).as_deref(), Some("day 1"));
    }

    #[cfg(unix)]
    #[test]
    fn never_writes_through_a_link() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        player(&g);
        keep(&g).unwrap();
        let outside = t.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("front.json"), "private").unwrap();
        let campaigns = user_data(&g).unwrap().join(CAMPAIGNS);
        fs::remove_dir_all(&campaigns).unwrap();
        std::os::unix::fs::symlink(&outside, &campaigns).unwrap();
        save(&g, "display.cfg", "high");

        assert!(put_back(&g, 0, ALL).is_err());
        let kept = fs::read_to_string(outside.join("front.json")).unwrap();
        assert_eq!(kept, "private");
        assert_eq!(text(&g, "display.cfg").as_deref(), Some("high"));
        put_back(&g, 1, &[Kind::Settings]).unwrap();
        assert_eq!(text(&g, "display.cfg").as_deref(), Some("low"));
    }

    #[test]
    fn unknown_files_never_push_out_saved_battles() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let (root, dir) = (user_data(&g).unwrap(), folder(&g).unwrap());
        let copy = || {
            let now = list(root, &Files::new()).unwrap();
            copy_all(root, now, &dir, Reason::Play, &[], 15).unwrap();
            clean(&dir, 15).unwrap();
        };
        save(&g, BATTLE, "0123456789");
        copy();
        save(&g, BATTLE, "9");
        save(&g, "from_a_mod.bin", "fits the space for battles");
        save(&g, "small.sav", "abc");
        copy();
        let copies = ids(&dir);
        assert!(read(&dir, &copies[1]).unwrap()[BATTLE].kept);
        let new = read(&dir, &copies[0]).unwrap();
        assert!(new[BATTLE].kept && new["small.sav"].kept && !new["from_a_mod.bin"].kept);
    }

    #[test]
    fn odd_dates_and_a_wrong_list_do_not_stop_the_game() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        let file = user_data(&g).unwrap().join(CAMPAIGN);
        let file = fs::File::options().write(true).open(file).unwrap();
        let before_1970 = UNIX_EPOCH - Duration::from_secs(86400);
        file.set_modified(before_1970).unwrap();
        drop(file);
        save(&g, BATTLE, &"x".repeat(LARGE as usize));
        keep(&g).unwrap();
        assert_eq!(view(&g).unwrap().copies[0].campaign.changes, 0);

        let dir = folder(&g).unwrap();
        let (id, mut files) = newest(&dir).unwrap();
        files.get_mut(BATTLE).unwrap().sha256 = "0".repeat(64);
        super::write(&dir, &id, &files).unwrap();
        keep(&g).unwrap();
        let hash = &newest(&dir).unwrap().1[BATTLE].sha256;
        assert_ne!(*hash, "0".repeat(64));
    }

    #[test]
    fn other_spellings_of_what_belongs_to_mods_are_left_alone_too() {
        for path in [
            "mods/x/main.gd",
            "Mods/x/main.gd",
            "mods./x/main.gd",
            "mods /x/main.gd",
            "mods::$INDEX_ALLOCATION/x/main.gd",
            "Defiladese_Config.json",
            "Saves_Backup/files/x",
            "mods\\x\\main.gd",
            "mods\\x\\look.cfg",
            ".dmm-staging-123/x/main.gd",
        ] {
            assert!(skipped(path), "{path}");
        }
        assert!(skipped("scenario_box/manager/wish.json") && !skipped("scenario_box/mine/a.json"));
        assert!(!skipped(CAMPAIGN) && !skipped("mods_of_mine.cfg"));
    }

    #[cfg(unix)]
    #[test]
    fn an_unknown_file_that_cannot_be_read_is_named_and_never_changed() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = user_data(&g).unwrap();
        let lock = |path: &str, mode| {
            fs::set_permissions(root.join(path), fs::Permissions::from_mode(mode)).unwrap();
        };
        player(&g);
        for path in ["mod.db", "new_in_2027/a.sav", "new_in_2027/sub/b.sav"] {
            save(&g, path, "old");
        }
        keep(&g).unwrap();
        lock("mod.db", 0);
        if fs::read(root.join("mod.db")).is_ok() {
            return; // The administrator can read everything.
        }
        lock("new_in_2027/sub", 0);
        save(&g, CAMPAIGN, "day 2");
        assert_eq!(keep(&g).unwrap().unread, ["mod.db", "new_in_2027/sub"]);
        // Neither the copy from before nor the one without them touches them.
        put_back(&g, 1, ALL).unwrap();
        assert_eq!(text(&g, CAMPAIGN).as_deref(), Some("day 1"));
        lock("mod.db", 0o600);
        lock("new_in_2027/sub", 0o700);
        save(&g, "mod.db", "new");
        let n = view(&g).unwrap().copies.len();
        for copy in 0..n - 1 {
            // Refused if there is nothing else to put back.
            let _ = put_back(&g, copy, ALL);
            assert_eq!(text(&g, "mod.db").as_deref(), Some("new"));
            assert_eq!(text(&g, "new_in_2027/sub/b.sav").as_deref(), Some("old"));
        }

        // What the player would miss still stops the game, and says which file it is.
        lock(CAMPAIGN, 0);
        let e = keep(&g).unwrap_err();
        assert!(e.contains(CAMPAIGN), "{e}");
        lock(CAMPAIGN, 0o600);
        lock(CAMPAIGNS, 0);
        assert!(keep(&g).is_err());
        lock(CAMPAIGNS, 0o700);
    }

    #[cfg(windows)]
    #[test]
    fn another_name_for_a_folder_counts_as_that_folder() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        save(&g, "mods_disabled/x/main.gd", "mod");
        let root = user_data(&g).unwrap();
        // Only there on drives that make short names.
        if !root.join("MODS_D~1").exists() {
            return;
        }
        let e = check_target(root, Path::new("MODS_D~1/x/main.gd")).unwrap_err();
        assert!(e.contains("isn't part of your saves"), "{e}");
        check_target(root, Path::new(CAMPAIGN)).unwrap();
    }

    #[test]
    fn a_name_that_only_differs_in_its_capitals_survives_a_failed_restore() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        keep(&g).unwrap();
        let (root, dir) = (user_data(&g).unwrap(), folder(&g).unwrap());
        let then = newest(&dir).unwrap().1;
        // Windows and Mac keep both under one name, so what goes has to go first.
        let paths = ["a.cfg", CAMPAIGN, "z.cfg"].map(String::from);
        let order = in_order(&then, &paths);
        assert_eq!(order, ["a.cfg", "z.cfg", CAMPAIGN]);
        save(&g, "a.cfg", "new");
        apply(root, &dir, &then, &["a.cfg".into(), CAMPAIGN.into()]).unwrap();
        assert_eq!(text(&g, "a.cfg"), None);
    }

    #[test]
    fn a_copy_from_the_far_future_is_not_taken_for_ours() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        keep(&g).unwrap();
        let dir = folder(&g).unwrap();
        let files = newest(&dir).unwrap().1;
        let far = format!("{}-play", u64::MAX);
        super::write(&dir, &far, &files).unwrap();
        save(&g, CAMPAIGN, "day 2");
        keep(&g).unwrap();
        let v = view(&g).unwrap();
        assert_eq!(v.copies.len(), 2);
        assert_eq!(v.copies[0].campaign.changes, 0);
    }
}
