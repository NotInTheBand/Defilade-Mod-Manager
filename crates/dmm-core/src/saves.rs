//! Copies the player's campaign and game settings before each game with mods, and puts them
//! back when asked.
//!
//! A restore never throws anything away: what is there at that moment becomes a copy too.

use crate::{ctx, game::Game, mods::sibling, session, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FOLDER: &str = "saves_backup";
/// Of copies made before playing. Each is a different state, about 0.2 MB.
const KEEP: usize = 20;
const CAMPAIGNS: &str = "campaigns";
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

/// What putting back one part of a copy would do.
#[derive(Debug, Serialize)]
pub struct Part {
    /// Files that would be replaced, added or taken out.
    pub changes: usize,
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
    pub settings: Part,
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

fn is_campaign(path: &Path) -> bool {
    path.starts_with(CAMPAIGNS)
}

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

/// The files that differ between two folders.
fn differences<'a>(a: (&Path, &'a Files), b: (&Path, &'a Files)) -> Vec<&'a Path> {
    let same = |path: &PathBuf, file: &File| {
        b.1.get(path).is_some_and(|other| {
            other.size == file.size
                && matches!(
                    (fs::read(a.0.join(path)), fs::read(b.0.join(path))),
                    (Ok(x), Ok(y)) if x == y
                )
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
    let written = fs::read(from).and_then(|bytes| {
        // A new file, so nothing is written through a link left at this name.
        let _ = fs::remove_file(&tmp);
        let mut file = fs::File::create_new(&tmp)?;
        file.write_all(&bytes)?;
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

fn copy_all(root: &Path, files: &Files, folder: &Path, reason: Reason) -> Result<String> {
    const WHAT: &str = "Could not copy your saves";
    let partial = folder.join("partial");
    if partial.exists() {
        ctx(fs::remove_dir_all(&partial), WHAT)?;
    }
    ctx(fs::create_dir_all(&partial), WHAT)?;
    for (path, file) in files {
        ctx(
            put(&root.join(path), &partial.join(path), file.modified),
            WHAT,
        )?;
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
    for id in ids(&folder).iter().skip(KEEP) {
        let _ = fs::remove_dir_all(folder.join(id));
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
        let part = |campaign: bool| {
            let newest = |files: &Files| {
                let files = files.iter().filter(|(p, _)| is_campaign(p) == campaign);
                files.map(|(_, f)| seconds(f.modified)).max()
            };
            Part {
                changes: changed
                    .iter()
                    .filter(|p| is_campaign(p) == campaign)
                    .count(),
                now: newest(&now),
                then: newest(&then),
            }
        };
        copies.push(Copy {
            made: Duration::from_millis(made).as_secs(),
            reason,
            campaign: part(true),
            settings: part(false),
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
fn apply(root: &Path, dir: &Path, campaign: bool, settings: bool) -> Result<()> {
    let chosen = |p: &Path| if is_campaign(p) { campaign } else { settings };
    let (now, then) = (list(root)?, list(dir)?);
    let changed: Vec<_> = differences((root, &now), (dir, &then))
        .into_iter()
        .filter(|p| chosen(p))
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

/// Puts back the campaign, the game settings or both. `seen` is from the `view` the player
/// decided on.
pub fn restore(game: &Game, id: &str, campaign: bool, settings: bool, seen: &str) -> Result<()> {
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
    apply(root, &folder.join(id), campaign, settings).map_err(|e| {
        // Don't leave a mix of old and new files.
        match apply(root, &kept, campaign, settings) {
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

    fn put_back(g: &Game, copy: usize, campaign: bool, settings: bool) -> Result<()> {
        let v = view(g).unwrap();
        restore(g, &v.copies[copy].id, campaign, settings, &v.seen)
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

            put_back(&g, 0, true, false).unwrap();
            assert_eq!(read(&g, CAMPAIGN).as_deref(), Some("day 1"));
            assert_eq!(read(&g, "campaigns/extra.json"), None);
            assert_eq!(read(&g, "display.cfg").as_deref(), Some("high"));
            assert_eq!(read(&g, "help.cfg"), None);
            let modified = fs::metadata(&path).unwrap().modified().unwrap();
            assert_eq!(seconds(modified), seconds(old));

            // The undo can be undone.
            let v = view(&g).unwrap();
            assert_eq!(v.copies[0].reason, Reason::Restore);
            put_back(&g, 0, true, true).unwrap();
            assert_eq!(read(&g, CAMPAIGN).as_deref(), Some("broken by a mod"));
            assert_eq!(
                read(&g, "campaigns/extra.json").as_deref(),
                Some("from a mod")
            );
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
        let e = restore(&g, &v.copies[0].id, true, true, &v.seen).unwrap_err();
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
        put_back(&g, 1, true, true).unwrap();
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
            assert!(restore(&g, bad, true, true, &seen).is_err(), "{bad}");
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

        assert!(put_back(&g, 0, true, true).is_err());
        let kept = fs::read_to_string(outside.join("front.json")).unwrap();
        assert_eq!(kept, "private");
        assert_eq!(read(&g, "display.cfg").as_deref(), Some("high"));
        put_back(&g, 1, false, true).unwrap();
        assert_eq!(read(&g, "display.cfg").as_deref(), Some("low"));
    }
}
