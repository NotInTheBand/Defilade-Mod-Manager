//! Copies the player's campaign, saved battles and game settings before each game with mods, and
//! puts them back when asked.
//!
//! A restore never throws anything away: what is there at that moment becomes a copy too.

use crate::{ctx, game::Game, mods::sibling, session, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FOLDER: &str = "saves_backup";
/// Each copy is a different state. Without saved battles, one is about 0.2 MB.
const KEEP: usize = 20;
/// Older copies go sooner when all of them together take more than this, except the newest few.
const MAX_BYTES: u64 = 500 << 20;
const KEEP_ALWAYS: usize = 3;
/// From this size on, the same size and time count as the same file, without reading it.
const LARGE: u64 = 1 << 20;
const CAMPAIGNS: &str = "campaigns";
const BATTLES: &str = "saved_games";
/// What else is in Defilade's user folder: recordings and caches the game makes again, the
/// messages between its menu and its battles (`solo_split`), and what belongs to mods.
const SKIP: [&str; 13] = [
    "defiladese_config.json",
    "defiladese_config.json.tmp",
    "defiladese_runtime.log",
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
    fn of(path: &Path) -> Kind {
        let mut parts = path.components();
        let top = parts.next().map(|c| c.as_os_str().to_string_lossy());
        let top = top.unwrap_or_default();
        let inside = parts.next().is_some();
        match &*top {
            CAMPAIGNS if inside => Kind::Campaign,
            BATTLES if inside => Kind::Battles,
            _ if inside && top.ends_with("_presets") => Kind::Settings,
            _ if !inside && top.ends_with(".cfg") => Kind::Settings,
            _ => Kind::Other,
        }
    }
}

/// What putting back one part of a copy would do.
#[derive(Debug, Serialize)]
pub struct Part {
    /// Files that would be replaced, added or taken out.
    pub changes: usize,
    /// The files and folders at the top of the user folder that those are in.
    pub names: BTreeSet<String>,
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct File {
    size: u64,
    modified: SystemTime,
}

/// By path inside the folder.
type Files = BTreeMap<PathBuf, File>;

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn list(root: &Path) -> Result<Files> {
    fn walk(root: &Path, at: &Path, out: &mut Files) -> std::io::Result<()> {
        for entry in fs::read_dir(root.join(at))? {
            let entry = entry?;
            let name = entry.file_name();
            let top = at.as_os_str().is_empty();
            if top && (name == FOLDER || SKIP.iter().any(|s| name == *s)) {
                continue;
            }
            // Doesn't follow links, so a mod can't point this at some other folder.
            let meta = entry.metadata()?;
            let path = at.join(name);
            if meta.is_dir() {
                walk(root, &path, out)?;
            } else if meta.is_file() {
                let (size, modified) = (meta.len(), meta.modified()?);
                out.insert(path, File { size, modified });
            }
        }
        Ok(())
    }
    let mut out = Files::new();
    if root.is_dir() {
        ctx(
            walk(root, Path::new(""), &mut out),
            "Could not read your saves",
        )?;
    }
    Ok(out)
}

fn fingerprint(files: &Files) -> String {
    let mut hasher = DefaultHasher::new();
    files.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    let mut a = BufReader::new(fs::File::open(a)?);
    let mut b = BufReader::new(fs::File::open(b)?);
    loop {
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let n = x.len().min(y.len());
        if n == 0 {
            return Ok(x.is_empty() && y.is_empty());
        }
        if x[..n] != y[..n] {
            return Ok(false);
        }
        a.consume(n);
        b.consume(n);
    }
}

/// The files that differ between two folders.
fn differences<'a>(a: (&Path, &'a Files), b: (&Path, &'a Files)) -> Vec<&'a Path> {
    let same = |path: &PathBuf, file: &File| {
        b.1.get(path).is_some_and(|other| {
            other.size == file.size
                && ((file.size >= LARGE && other.modified == file.modified)
                    || same_bytes(&a.0.join(path), &b.0.join(path)).unwrap_or(false))
        })
    };
    let changed = a.1.iter().filter(|(path, file)| !same(path, file));
    let extra = b.1.iter().filter(|(path, _)| !a.1.contains_key(*path));
    changed.chain(extra).map(|(p, _)| p.as_path()).collect()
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
    Some((digits.then(|| time.parse().ok())??, reason))
}

/// Names of the copies, newest first.
fn ids(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut ids: Vec<_> = entries
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|id| Some((parse(&id)?.0, id)))
        .collect();
    ids.sort_by(|a, b| b.cmp(a));
    ids.into_iter().map(|(_, id)| id).collect()
}

/// Writes one file in a single step, with the time it was saved.
fn put(from: &Path, to: &Path, modified: SystemTime) -> std::io::Result<()> {
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".dmm-tmp");
    let tmp = to.with_file_name(name);
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    let written = fs::File::open(from).and_then(|mut from| {
        // A new file, so nothing is written through a link left at this name.
        let _ = fs::remove_file(&tmp);
        let mut file = fs::File::create_new(&tmp)?;
        io::copy(&mut from, &mut file)?;
        file.set_modified(modified)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, to)
    });
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// A file that hasn't changed since the newest copy shares its place on the disk with that one,
/// because saved battles can be large and there can be many. `put` always makes a new file, so
/// nothing here writes into a shared one.
fn copy_all(root: &Path, files: &Files, folder: &Path, reason: Reason) -> Result<String> {
    const WHAT: &str = "Could not copy your saves";
    let partial = folder.join("partial");
    if partial.exists() {
        ctx(fs::remove_dir_all(&partial), WHAT)?;
    }
    ctx(fs::create_dir_all(&partial), WHAT)?;
    let last = ids(folder).into_iter().next().map(|id| folder.join(id));
    let last = last.and_then(|dir| Some((list(&dir).ok()?, dir)));
    let changed: BTreeSet<_> = match &last {
        Some((old, dir)) => differences((root, files), (dir, old)).into_iter().collect(),
        None => BTreeSet::new(),
    };
    for (path, file) in files {
        let to = partial.join(path);
        let shared = last.as_ref().is_some_and(|(old, dir)| {
            old.get(path) == Some(file)
                && !changed.contains(path.as_path())
                && to.parent().is_some_and(|d| fs::create_dir_all(d).is_ok())
                && fs::hard_link(dir.join(path), &to).is_ok()
        });
        if !shared {
            ctx(put(&root.join(path), &to, file.modified), WHAT)?;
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
    ctx(fs::rename(&partial, folder.join(&id)), WHAT)?;
    Ok(id)
}

/// Copies that are too many or, with the newer ones, take more than `max` bytes.
fn too_old(folder: &Path, max: u64) -> Vec<PathBuf> {
    let (mut seen, mut total) = (BTreeSet::new(), 0);
    let mut old = vec![];
    for (i, id) in ids(folder).iter().enumerate() {
        let dir = folder.join(id);
        for (path, file) in list(&dir).unwrap_or_default() {
            // The same file in several copies takes its space once.
            if seen.insert((path, file.size, file.modified)) {
                total += file.size;
            }
        }
        if i >= KEEP || (i >= KEEP_ALWAYS && total > max) {
            old.push(dir);
        }
    }
    old
}

/// Called before a game with mods. The same saves aren't kept twice in a row.
pub(crate) fn keep(game: &Game) -> Result<()> {
    let (Some(root), Some(folder)) = (user_data(game), folder(game)) else {
        return Ok(());
    };
    let now = list(root)?;
    if now.is_empty() {
        return Ok(());
    }
    let before = ids(&folder).into_iter().next();
    copy_all(root, &now, &folder, Reason::Play)?;
    // From here on there is a copy, so a failure to clean up shouldn't stop the game.
    if let Some(dir) = before.map(|id| folder.join(id)) {
        if list(&dir).is_ok_and(|old| differences((root, &now), (&dir, &old)).is_empty()) {
            let _ = fs::remove_dir_all(dir);
        }
    }
    for dir in too_old(&folder, MAX_BYTES) {
        let _ = fs::remove_dir_all(dir);
    }
    Ok(())
}

pub fn view(game: &Game) -> Result<Saves> {
    let (Some(root), Some(folder)) = (user_data(game), folder(game)) else {
        return Err("Defilade's saves weren't found".into());
    };
    let now = list(root)?;
    let mut copies = vec![];
    for id in ids(&folder) {
        let Some((made, reason)) = parse(&id) else {
            continue;
        };
        let dir = folder.join(&id);
        let then = list(&dir)?;
        let changed = differences((root, &now), (&dir, &then));
        let part = |kind: Kind| {
            let newest = |files: &Files| {
                let files = files.iter().filter(|(p, _)| Kind::of(p) == kind);
                files.map(|(_, f)| seconds(f.modified)).max()
            };
            let changed: Vec<_> = changed.iter().filter(|p| Kind::of(p) == kind).collect();
            let top = |p: &&&Path| p.iter().next().map(|n| n.to_string_lossy().into_owned());
            Part {
                changes: changed.len(),
                names: changed.iter().filter_map(top).collect(),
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
    let mut at = root.to_path_buf();
    let mut parts = path.components().peekable();
    while let Some(part) = parts.next() {
        if !matches!(part, Component::Normal(_)) {
            return Err(format!("{} isn't a normal file", path.display()));
        }
        at.push(part);
        let Ok(meta) = fs::symlink_metadata(&at) else {
            return Ok(()); // Not there yet.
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
    Ok(())
}

/// Makes the chosen parts of the user folder the same as in the copy.
fn apply(root: &Path, dir: &Path, kinds: &[Kind]) -> Result<()> {
    let (now, then) = (list(root)?, list(dir)?);
    let changed: Vec<_> = differences((root, &now), (dir, &then))
        .into_iter()
        .filter(|p| kinds.contains(&Kind::of(p)))
        .collect();
    for path in &changed {
        check_target(root, path)?;
    }
    for path in changed {
        let to = root.join(path);
        let done = match then.get(path) {
            Some(file) => put(&dir.join(path), &to, file.modified),
            None => fs::remove_file(&to),
        };
        ctx(done, format!("Could not put back {}", path.display()))?;
    }
    Ok(())
}

/// Puts back the chosen kinds of files and leaves the rest alone. `seen` is from the `view` the player
/// decided on.
pub fn restore(game: &Game, id: &str, kinds: &[Kind], seen: &str) -> Result<()> {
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
    let now = list(root)?;
    if fingerprint(&now) != seen {
        return Err("Your saves have changed since you opened that window, so nothing was put back. Open it again to see the newer ones.".into());
    }
    let kept = folder.join(copy_all(root, &now, &folder, Reason::Restore)?);
    apply(root, &folder.join(id), kinds).map_err(|e| {
        // Don't leave a mix of old and new files.
        match apply(root, &kept, kinds) {
            Ok(()) => format!("{e}. Your saves are as they were."),
            Err(_) => format!("{e}. A copy of your saves is in {}", kept.display()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{game, mac_game};

    const CAMPAIGN: &str = "campaigns/front.json";
    const BATTLE: &str = "saved_games/game/0123456789abcdef/g1.dsav";
    const ALL: &[Kind] = &[Kind::Campaign, Kind::Battles, Kind::Settings, Kind::Other];

    fn write(g: &Game, path: &str, text: &str) {
        let to = user_data(g).unwrap().join(path);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, text).unwrap();
    }

    fn read(g: &Game, path: &str) -> Option<String> {
        fs::read_to_string(user_data(g).unwrap().join(path)).ok()
    }

    fn player(g: &Game) {
        write(g, CAMPAIGN, "day 1");
        write(g, "display.cfg", "low");
        write(g, "help.cfg", "seen");
    }

    fn put_back(g: &Game, copy: usize, kinds: &[Kind]) -> Result<()> {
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

            write(&g, CAMPAIGN, "broken by a mod");
            write(&g, "campaigns/extra.json", "from a mod");
            write(&g, "display.cfg", "high");
            fs::remove_file(user_data(&g).unwrap().join("help.cfg")).unwrap();
            let v = view(&g).unwrap();
            assert_eq!(v.copies.len(), 1);
            let c = &v.copies[0];
            assert_eq!((c.campaign.changes, c.settings.changes), (2, 2));
            assert_eq!(c.campaign.then, Some(seconds(old)));
            assert!(c.campaign.now > c.campaign.then);

            put_back(&g, 0, &[Kind::Campaign]).unwrap();
            assert_eq!(read(&g, CAMPAIGN).as_deref(), Some("day 1"));
            assert_eq!(read(&g, "campaigns/extra.json"), None);
            assert_eq!(read(&g, "display.cfg").as_deref(), Some("high"));
            assert_eq!(read(&g, "help.cfg"), None);
            let modified = fs::metadata(&path).unwrap().modified().unwrap();
            assert_eq!(seconds(modified), seconds(old));

            // The undo can be undone.
            let v = view(&g).unwrap();
            assert_eq!(v.copies[0].reason, Reason::Restore);
            put_back(&g, 0, ALL).unwrap();
            assert_eq!(read(&g, CAMPAIGN).as_deref(), Some("broken by a mod"));
            assert_eq!(
                read(&g, "campaigns/extra.json").as_deref(),
                Some("from a mod")
            );
        }
    }

    #[test]
    fn saved_battles_and_unknown_files_are_only_put_back_when_chosen() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        write(&g, "ui_presets/mine.json", "small");
        write(&g, BATTLE, "turn 1");
        write(&g, "new_in_2027/a.sav", "old");
        keep(&g).unwrap();
        let later = "saved_games/game/fedcba9876543210/g1.dsav";
        write(&g, CAMPAIGN, "day 2");
        write(&g, "display.cfg", "high");
        write(&g, "ui_presets/mine.json", "large");
        write(&g, BATTLE, "turn 9");
        write(&g, later, "saved since");
        write(&g, "new_in_2027/a.sav", "new");
        write(&g, "mod_save.json", "from a mod");

        let v = view(&g).unwrap();
        let c = &v.copies[0];
        assert_eq!((c.campaign.changes, c.battles.changes), (1, 2));
        assert_eq!((c.settings.changes, c.other.changes), (2, 2));
        let names: Vec<_> = c.other.names.iter().map(String::as_str).collect();
        assert_eq!(names, ["mod_save.json", "new_in_2027"]);

        put_back(&g, 0, &[Kind::Campaign, Kind::Settings]).unwrap();
        assert_eq!(read(&g, CAMPAIGN).as_deref(), Some("day 1"));
        assert_eq!(read(&g, "ui_presets/mine.json").as_deref(), Some("small"));
        assert_eq!(read(&g, BATTLE).as_deref(), Some("turn 9"));
        assert_eq!(read(&g, later).as_deref(), Some("saved since"));
        assert_eq!(read(&g, "new_in_2027/a.sav").as_deref(), Some("new"));
        assert_eq!(read(&g, "mod_save.json").as_deref(), Some("from a mod"));

        put_back(&g, 1, &[Kind::Battles]).unwrap();
        assert_eq!(read(&g, BATTLE).as_deref(), Some("turn 1"));
        assert_eq!(read(&g, later), None);
        assert_eq!(read(&g, "new_in_2027/a.sav").as_deref(), Some("new"));

        // The battle saved since is in the copy made on the way.
        put_back(&g, 0, &[Kind::Battles]).unwrap();
        assert_eq!(read(&g, later).as_deref(), Some("saved since"));
        put_back(&g, 3, &[Kind::Other]).unwrap();
        assert_eq!(read(&g, "new_in_2027/a.sav").as_deref(), Some("old"));
        assert_eq!(read(&g, "mod_save.json"), None);
    }

    #[test]
    fn unchanged_battles_take_their_space_once() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = folder(&g).unwrap();
        write(&g, BATTLE, &"x".repeat(1000));
        for day in 1..=6 {
            write(&g, CAMPAIGN, &"x".repeat(day));
            keep(&g).unwrap();
        }
        assert_eq!(ids(&dir).len(), 6);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let kept = fs::metadata(dir.join(&ids(&dir)[0]).join(BATTLE)).unwrap();
            assert_eq!(kept.nlink(), 6);
        }
        // Campaigns of 1 to 6 bytes and one battle of 1000.
        assert!(too_old(&dir, 1021).is_empty());
        assert_eq!(too_old(&dir, 1020).len(), 1);
        // The newest few stay, however large they are.
        assert_eq!(too_old(&dir, 0).len(), 6 - KEEP_ALWAYS);

        // Playing on changes the player's file and none of the copies.
        write(&g, BATTLE, "turn 2");
        for id in ids(&dir) {
            let size = fs::metadata(dir.join(id).join(BATTLE)).unwrap().len();
            assert_eq!(size, 1000);
        }
    }

    #[test]
    fn refuses_when_there_is_progress_the_player_was_not_shown() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        player(&g);
        keep(&g).unwrap();
        write(&g, CAMPAIGN, "day 2");
        let v = view(&g).unwrap();
        write(&g, CAMPAIGN, "day 30, much later");
        let e = restore(&g, &v.copies[0].id, ALL, &v.seen).unwrap_err();
        assert!(e.contains("changed since"), "{e}");
        assert_eq!(read(&g, CAMPAIGN).as_deref(), Some("day 30, much later"));
        assert_eq!(view(&g).unwrap().copies.len(), 1);
    }

    #[test]
    fn leaves_out_recordings_mods_and_their_settings() {
        let t = tempfile::tempdir().unwrap();
        // On Mac the copies are in the user folder themselves.
        let g = mac_game(t.path());
        player(&g);
        for skipped in SKIP {
            write(&g, skipped, "x");
        }
        keep(&g).unwrap();
        for skipped in SKIP {
            write(&g, skipped, "changed");
        }
        write(&g, CAMPAIGN, "day 2");
        keep(&g).unwrap();
        let copies = folder(&g).unwrap();
        assert_eq!(list(&copies.join(&ids(&copies)[0])).unwrap().len(), 3);
        put_back(&g, 1, ALL).unwrap();
        for skipped in SKIP {
            assert_eq!(read(&g, skipped).as_deref(), Some("changed"));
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
            write(&g, CAMPAIGN, &format!("day {day}"));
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
        fs::create_dir_all(folder(&g).unwrap().join("partial")).unwrap();
        let seen = view(&g).unwrap().seen;
        for bad in [
            "",
            "partial",
            "../mods",
            "+1-play",
            "1-play/../..",
            "1-play",
        ] {
            assert!(restore(&g, bad, ALL, &seen).is_err(), "{bad}");
        }
        assert_eq!(read(&g, CAMPAIGN).as_deref(), Some("day 1"));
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
        write(&g, "display.cfg", "high");

        assert!(put_back(&g, 0, ALL).is_err());
        let kept = fs::read_to_string(outside.join("front.json")).unwrap();
        assert_eq!(kept, "private");
        assert_eq!(read(&g, "display.cfg").as_deref(), Some("high"));
        put_back(&g, 1, &[Kind::Settings]).unwrap();
        assert_eq!(read(&g, "display.cfg").as_deref(), Some("low"));
    }
}
