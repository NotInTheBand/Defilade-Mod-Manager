//! Mods whose program files changed while the game ran. A mod can write itself into another
//! one, and would then still be there after it was removed.
//!
//! The guard remembers the files from before the game. Nothing in here can tell which mod did
//! it, and the player may have done it, so this tells and only puts things back when asked.

use crate::{ctx, extender, files, game::Game, mods, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Runs, or brings along what runs, so also worth telling about when it is new.
const CODE: [&str; 8] = [
    "gd",
    "gdc",
    "gdextension",
    "pck",
    "zip",
    "dll",
    "so",
    "dylib",
];
/// Can hold a script as well, but a new one does nothing until something loads it.
const SCENES: [&str; 4] = ["tscn", "scn", "tres", "res"];
const MANIFEST: &str = "mod.json";
/// What of `mod.json` decides what is loaded. The rest can change for harmless reasons.
const LOADED: [&str; 5] = ["id", "entry", "packs", "patches", "depends"];
/// Larger files count by size and date, because the player waits for this after pressing Play.
const MAX_READ: u64 = 16 * 1024 * 1024;
const MAX_READ_ALL: u64 = 256 * 1024 * 1024;
/// For each mod, so that one with very many doesn't use it up for the others.
const MAX_FILES: usize = 20_000;
/// Larger ones can't be put back, only told about.
const MAX_KEPT: u64 = 1024 * 1024;
const MAX_KEPT_ALL: u64 = 64 * 1024 * 1024;
/// In the DefiladeSE folder: what the changed files were before.
const KEPT: &str = "dmm-before";

/// A file, by where it is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Place {
    /// Index into `Game::mod_roots`.
    root: usize,
    /// In `mods`, not `mods_disabled`.
    on: bool,
    entry: String,
    /// Within the mod, with `/` on every system. Empty for the whole mod.
    path: String,
}

impl Place {
    /// The same in `mods_disabled` instead of `mods`, or the other way round.
    fn elsewhere(&self) -> Place {
        Place {
            on: !self.on,
            ..self.clone()
        }
    }

    /// The folder of its mod.
    fn whole(&self) -> Place {
        Place {
            path: String::new(),
            ..self.clone()
        }
    }

    fn is_in(&self, whole: &Place) -> bool {
        self.whole() == *whole
    }
}

struct File {
    print: String,
    /// Only while there is room.
    bytes: Option<Vec<u8>>,
}

/// How the mods were before a game. Only in memory, where mods can't easily change it.
pub(crate) struct Mods {
    files: BTreeMap<Place, File>,
    /// Every mod's folder, also one without any program file.
    folders: BTreeSet<Place>,
    /// Folder names of the mods the player is working on.
    working_on: Vec<String>,
}

/// A mod that the player added while the game ran, with the fingerprints of its files as they
/// were installed. The window tells the guard, which then treats it as if it had been there.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Added {
    whole: Place,
    files: BTreeMap<String, String>,
}

impl Added {
    /// Only for a mod that is off, because one that is on may have been changed by itself.
    pub fn of(game: &Game, m: &mods::Mod) -> Option<Added> {
        let whole = Place {
            root: m.root,
            on: false,
            entry: m.entry.clone(),
            path: String::new(),
        };
        let dir = path_of(game, &whole).filter(|d| !m.active_folder && is_real_folder(d))?;
        let (mut left, mut found) = (MAX_READ_ALL, vec![]);
        files_in(&whole, &dir, &mut found);
        let files = found.into_iter().filter_map(|place| {
            let path = path_of(game, &place)?;
            let (print, _) = read(&path, place.path == MANIFEST, &mut left)?;
            Some((place.path, print))
        });
        let files = files.collect();
        Some(Added { whole, files })
    }
}

/// One change, as the report keeps it. Mods can write to the report, so none of it is trusted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    #[serde(flatten)]
    place: Place,
    /// What is there now. Nothing if it is gone.
    now: Option<String>,
    /// Whether there was anything before. For a whole mod, whether it was only moved.
    was: bool,
    /// The number of the copy from before, if there is one, and its fingerprint.
    kept: Option<(usize, String)>,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Changes {
    /// Mods whose files are different, by folder name.
    pub different: Vec<String>,
    pub new: Vec<String>,
    pub gone: Vec<String>,
    pub all: Vec<Change>,
}

fn folder_of(game: &Game, root: usize, on: bool) -> Option<PathBuf> {
    let root = game.mod_roots.get(root)?;
    Some(match on {
        true => root.clone(),
        false => mods::disabled_dir(root),
    })
}

fn hex(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

fn is_kind(name: &str, kinds: &[&str]) -> bool {
    let kind = name.rsplit_once('.').map(|(_, kind)| kind.to_lowercase());
    kind.is_some_and(|k| kinds.contains(&k.as_str()))
}

fn is_part(path: &str) -> bool {
    path == MANIFEST || is_kind(path, &CODE) || is_kind(path, &SCENES)
}

/// The fingerprint of a file and what is in it, where that is worth reading.
fn read(path: &Path, is_manifest: bool, left: &mut u64) -> Option<(String, Option<Vec<u8>>)> {
    let about = fs::symlink_metadata(path).ok().filter(|m| m.is_file())?;
    let size = about.len();
    if size > MAX_READ.min(*left) {
        let time = about.modified().ok();
        let time = time.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok());
        return Some((format!("{size} {time:?}"), None));
    }
    *left -= size;
    let mut bytes = Vec::new();
    let file = fs::File::open(path).ok()?;
    file.take(MAX_READ).read_to_end(&mut bytes).ok()?;
    let json = is_manifest.then(|| mods::read_json(path).ok());
    let print = match json.flatten() {
        Some(json) => {
            let loaded: Vec<_> = LOADED.iter().map(|key| &json[*key]).collect();
            hex(Value::from_iter(loaded.into_iter().cloned())
                .to_string()
                .as_bytes())
        }
        None => hex(&bytes),
    };
    Some((print, Some(bytes)))
}

/// Helpers of ours, which come and go or are written to while the game runs. Another name that
/// only looks like one is a mod.
fn is_helper(entry: &str) -> bool {
    crate::install::HELPERS.contains(&entry)
}

impl Mods {
    pub fn take(game: &Game) -> Mods {
        let mut mods = Mods {
            files: BTreeMap::new(),
            folders: BTreeSet::new(),
            working_on: crate::developer::working_on(game),
        };
        let (mut left, mut room) = (MAX_READ_ALL, MAX_KEPT_ALL);
        for place in look(game, &mut mods.folders) {
            let Some(path) = path_of(game, &place) else {
                continue;
            };
            let Some((print, bytes)) = read(&path, place.path == MANIFEST, &mut left) else {
                continue;
            };
            let bytes = bytes.filter(|b| b.len() as u64 <= MAX_KEPT.min(room));
            room -= bytes.as_ref().map_or(0, |b| b.len() as u64);
            mods.files.insert(place, File { print, bytes });
        }
        mods
    }

    /// From now on it counts as there before the game, with these files.
    pub fn add(&mut self, game: &Game, added: Added) {
        let Added { whole, files } = added;
        self.files.retain(|p, _| !p.is_in(&whole));
        // An update of a mod that was on: taken out, replaced, and maybe loaded again by now. Then
        // the version from before the game is gone, unless both places have a copy.
        let old = whole.elsewhere();
        let there = |p: &Place| path_of(game, p).is_some_and(|dir| is_real_folder(&dir));
        if !(there(&whole) && there(&old)) {
            self.files.retain(|p, _| !p.is_in(&old));
            self.folders.remove(&old);
        }
        let mut left = MAX_READ_ALL;
        for (path, print) in files {
            let place = Place {
                path,
                ..whole.clone()
            };
            // It may have been loaded since. Another content is never taken for the one from before.
            let now = [place.clone(), place.elsewhere()];
            let now = now.iter().filter_map(|p| path_of(game, p));
            let found = now.filter_map(|p| read(&p, place.path == MANIFEST, &mut left));
            let bytes = found.filter(|(now, _)| *now == print).find_map(|(_, b)| b);
            let bytes = bytes.filter(|b| b.len() as u64 <= MAX_KEPT);
            self.files.insert(place, File { print, bytes });
        }
        self.folders.insert(whole);
    }

    /// Whether this folder was in the other place before, with the same program files.
    fn only_moved(&self, to: &Place, now: &BTreeMap<Place, String>) -> bool {
        let from = to.elsewhere();
        let before = self.files.iter().filter(|(p, _)| p.is_in(&from));
        let before = before.map(|(p, f)| (&p.path, &f.print));
        let now = now.iter().filter(|(p, _)| p.is_in(to));
        self.folders.contains(&from) && before.eq(now.map(|(p, print)| (&p.path, print)))
    }

    /// What is different now. Keeps the files from before, so that `put_back` can use them.
    /// `loaded` are the folder names of mods the player loaded with Load now. Those count as
    /// moved by the player, but only while their files are what they were.
    pub fn changes(&self, game: &Game, loaded: &[String]) -> Changes {
        let mut changes = Changes::default();
        let mut copies = vec![];
        let mut folders = BTreeSet::new();
        let mut left = MAX_READ_ALL;
        let mut now = BTreeMap::new();
        for place in look(game, &mut folders) {
            let path = path_of(game, &place);
            let read = path.and_then(|p| read(&p, place.path == MANIFEST, &mut left));
            if let Some((print, _)) = read {
                now.insert(place, print);
            }
        }
        let ignored = |p: &Place| is_helper(&p.entry) || self.working_on.contains(&p.entry);
        for place in folders.difference(&self.folders).filter(|p| !ignored(p)) {
            let moved = self.only_moved(place, &now);
            if moved && loaded.contains(&place.entry) {
                continue;
            }
            changes.new.push(place.entry.clone());
            changes.all.push(Change {
                place: place.clone(),
                now: Some(String::new()),
                was: moved,
                kept: None,
            });
        }
        for place in self.folders.difference(&folders).filter(|p| !ignored(p)) {
            // Moved between `mods` and `mods_disabled`, which the other place tells.
            if !folders.contains(&place.elsewhere()) {
                changes.gone.push(place.entry.clone());
            }
        }
        let places: BTreeSet<_> = self.files.keys().chain(now.keys()).collect();
        for place in places {
            let (before, after) = (self.files.get(place), now.get(place));
            let mod_folder = place.whole();
            let there = self.folders.contains(&mod_folder) && folders.contains(&mod_folder);
            let same = before.map(|f| &f.print) == after;
            let harmless = before.is_none() && !is_kind(&place.path, &CODE);
            if same || harmless || !there || ignored(place) {
                continue;
            }
            let bytes = before.and_then(|f| f.bytes.as_ref());
            let kept = bytes.map(|b| {
                copies.push(b);
                (copies.len(), hex(b))
            });
            changes.different.push(place.entry.clone());
            changes.all.push(Change {
                place: place.clone(),
                now: after.cloned(),
                was: before.is_some(),
                kept,
            });
        }
        for names in [&mut changes.different, &mut changes.new, &mut changes.gone] {
            names.sort();
            names.dedup();
        }
        if keep(game, &copies).is_err() {
            for change in &mut changes.all {
                change.kept = None;
            }
        }
        changes
    }
}

/// Every program file of every mod, with the mods' folders in `folders`. Links aren't followed:
/// a linked mod belongs to someone who is working on it.
fn look(game: &Game, folders: &mut BTreeSet<Place>) -> Vec<Place> {
    let mut found = vec![];
    for root in 0..game.mod_roots.len() {
        for on in [true, false] {
            let Some(dir) = folder_of(game, root, on) else {
                continue;
            };
            let entries = fs::read_dir(dir).into_iter().flatten().flatten();
            for e in entries.filter(|e| is_real_folder(&e.path())) {
                let place = Place {
                    root,
                    on,
                    entry: e.file_name().to_string_lossy().into_owned(),
                    path: String::new(),
                };
                files_in(&place, &e.path(), &mut found);
                folders.insert(place);
            }
        }
    }
    found
}

fn files_in(whole: &Place, dir: &Path, found: &mut Vec<Place>) {
    let mut seen = 0;
    let mut dirs = vec![(String::new(), dir.to_path_buf())];
    while let Some((at, dir)) = dirs.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_FILES {
                return;
            }
            let path = format!("{at}{}", e.file_name().to_string_lossy());
            let own = whole.entry == extender::EXTENDER_FOLDER && path.starts_with("dmm-");
            match e.file_type() {
                Ok(_) if own => {}
                Ok(t) if t.is_dir() => dirs.push((format!("{path}/"), e.path())),
                Ok(t) if t.is_file() && is_part(&path) => found.push(Place {
                    path,
                    ..whole.clone()
                }),
                _ => {}
            }
        }
    }
}

/// Windows shows a junction as a folder unless it is asked about the link itself.
fn is_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) && fs::read_link(path).is_err()
}

/// Where a file of a mod is, or nothing if that isn't inside the mod, or is behind a link.
fn path_of(game: &Game, place: &Place) -> Option<PathBuf> {
    let mut path = folder_of(game, place.root, place.on)?;
    if !mods::is_plain_name(&place.entry) {
        return None;
    }
    path.push(&place.entry);
    let is_link = |p: &Path| p.symlink_metadata().is_ok() && !is_real_folder(p);
    if place.path.is_empty() {
        return (!is_link(&path)).then_some(path);
    }
    if !is_part(&place.path) {
        return None;
    }
    for name in place.path.split('/') {
        // Also refuses names with a dot in front, which no part of a mod needs.
        if is_link(&path) || !mods::is_plain_name(name) {
            return None;
        }
        path.push(name);
    }
    Some(path)
}

fn kept_folder(game: &Game) -> Option<PathBuf> {
    extender::folder(game).map(|d| d.join(KEPT))
}

fn keep(game: &Game, copies: &[&Vec<u8>]) -> std::io::Result<()> {
    let Some(dir) = kept_folder(game) else {
        return Err(std::io::ErrorKind::NotFound.into());
    };
    if dir.symlink_metadata().is_ok() {
        // Nothing of ours is a link, and one mustn't lead us to someone else's files.
        match is_real_folder(&dir) {
            true => fs::remove_dir_all(&dir)?,
            false => files::put_aside(&dir)?,
        }
    }
    if copies.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(&dir)?;
    for (i, bytes) in copies.iter().enumerate() {
        fs::write(dir.join((i + 1).to_string()), bytes)?;
    }
    Ok(())
}

impl Change {
    /// Whether it is still as the game left it.
    pub(crate) fn is_there(&self, game: &Game) -> bool {
        let Some(path) = path_of(game, &self.place) else {
            return false;
        };
        if self.place.path.is_empty() {
            return is_real_folder(&path);
        }
        // A mod that was removed since has nothing left to put back.
        let there = path_of(game, &self.place.whole()).is_some_and(|p| is_real_folder(&p));
        let mut left = MAX_READ;
        let now = read(&path, self.place.path == MANIFEST, &mut left);
        there && now.map(|(print, _)| print) == self.now
    }

    fn can_undo(&self) -> bool {
        !self.was || self.kept.is_some() || self.place.path.is_empty()
    }
}

pub(crate) fn can_put_back(changes: &[Change]) -> bool {
    changes.iter().any(Change::can_undo)
}

/// Puts back what is still as the game left it. What was changed or added goes to
/// `mods_removed`, so nothing is lost if the player did it. Returns how many files there was
/// no copy of.
pub(crate) fn put_back(game: &Game, changes: &[Change]) -> Result<usize> {
    let mut left = 0;
    for change in changes.iter().filter(|c| c.is_there(game)) {
        let Some(path) = path_of(game, &change.place) else {
            continue;
        };
        if !change.can_undo() {
            left += 1;
            continue;
        }
        if change.place.path.is_empty() && change.was {
            let from = path_of(game, &change.place.elsewhere());
            let from = from.filter(|p| p.symlink_metadata().is_err());
            let from = from.ok_or("There is another copy of a mod where it was before")?;
            ctx(fs::rename(&path, from), "Could not move a mod back")?;
            continue;
        }
        let before = match &change.kept {
            Some((number, print)) => {
                let dir = kept_folder(game).ok_or("DefiladeSE isn't installed")?;
                let what = "Could not read the copy from before the game";
                let bytes = ctx(fs::read(dir.join(number.to_string())), what)?;
                if hex(&bytes) != *print {
                    return Err("The copy from before the game was changed too. Add the mod's download again.".into());
                }
                Some(bytes)
            }
            None => None,
        };
        if change.now.is_some() {
            mods::retire(&game.mod_roots[change.place.root], &path)?;
        }
        if let Some(bytes) = before {
            let written = files::replace(&path, |f| std::io::Write::write_all(f, &bytes));
            ctx(written, "Could not put a mod's file back")?;
        }
    }
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};

    /// Three mods that are on, one that is off, and DefiladeSE.
    fn setup(dir: &Path) -> Game {
        let g = game(dir);
        for id in ["victim", "bystander", "bad"] {
            add(&g.mod_roots[0], id, "");
            fs::write(g.mod_roots[0].join(id).join("main.gd"), "extends Node").unwrap();
        }
        let off = mods::disabled_dir(&g.mod_roots[0]);
        add(&off, "resting", "");
        fs::write(off.join("resting/main.gd"), "extends Node").unwrap();
        let se = g.mod_roots[0].join("DefiladeSE/core");
        fs::create_dir_all(&se).unwrap();
        fs::write(se.join("DefiladeSE.gd"), "loader").unwrap();
        g
    }

    fn put(g: &Game, path: &str, text: &str) {
        let path = g.dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn get(g: &Game, path: &str) -> Option<String> {
        fs::read_to_string(g.dir.join(path)).ok()
    }

    #[test]
    fn puts_back_what_a_mod_did_to_others() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(t.path());
        let json = get(&g, "mods/victim/mod.json").unwrap();
        let before = Mods::take(&g);
        put(&g, "mods/victim/main.gd", "extends Node # and more");
        put(&g, "mods/victim/parts/extra.gd", "extends Node");
        let entry = json.replacen('{', "{\"entry\": \"parts/extra.gd\",", 1);
        put(&g, "mods/victim/mod.json", &entry);
        put(&g, "mods_disabled/resting/main.gd", "changed as well");
        put(&g, "mods/DefiladeSE/core/DefiladeSE.gd", "changed too");
        put(&g, "mods/stowaway/mod.json", "{\"id\": \"stowaway\"}");
        fs::remove_file(g.dir.join("mods/bystander/main.gd")).unwrap();

        let found = before.changes(&g, &[]);
        let different = ["DefiladeSE", "bystander", "resting", "victim"];
        assert_eq!(found.different, different);
        assert_eq!((found.new, found.gone.len()), (vec!["stowaway".into()], 0));
        assert!(can_put_back(&found.all) && found.all.iter().all(|c| c.is_there(&g)));

        assert_eq!(put_back(&g, &found.all), Ok(0));
        assert_eq!(get(&g, "mods/victim/main.gd").unwrap(), "extends Node");
        assert_eq!(get(&g, "mods/victim/mod.json").unwrap(), json);
        assert_eq!(get(&g, "mods/bystander/main.gd").unwrap(), "extends Node");
        assert_eq!(get(&g, "mods/victim/parts/extra.gd"), None);
        assert!(!g.dir.join("mods/stowaway").exists());
        assert_eq!(before.changes(&g, &[]), Changes::default());
        // Kept, in case the player did it.
        assert_eq!(fs::read_dir(g.dir.join("mods_removed")).unwrap().count(), 6);
    }

    #[test]
    fn says_nothing_about_what_mods_normally_write() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(t.path());
        let before = Mods::take(&g);
        for name in [
            "settings.json",
            "a.log",
            "notes.txt",
            "cache/look.res",
            "shot.png",
        ] {
            put(&g, &format!("mods/bad/{name}"), "func x(): pass");
        }
        let json = get(&g, "mods/bad/mod.json").unwrap();
        let moved = json.replacen('{', "{\"priority\": 7,", 1);
        assert_ne!(moved, json);
        put(&g, "mods/bad/mod.json", &moved);
        put(&g, "mods/DefiladeSE/defiladese_runtime.log", "x");
        put(&g, "mods/DefiladeSE/dmm-loader.dll", "x");
        put(&g, "mods/dmm_names/main.gd", "x");
        assert_eq!(before.changes(&g, &[]), Changes::default());
    }

    #[test]
    fn tells_of_a_mod_named_like_a_helper() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(t.path());
        let before = Mods::take(&g);
        put(&g, "mods/dmm_something/main.gd", "x");
        put(
            &g,
            "mods/dmm_something/mod.json",
            "{\"id\": \"dmm_something\"}",
        );
        let found = before.changes(&g, &[]);
        assert!(!found.all.is_empty());
    }

    #[test]
    fn leaves_what_the_player_did_since() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(t.path());
        let before = Mods::take(&g);
        put(&g, "mods/victim/main.gd", "spoiled");
        put(&g, "mods/bystander/main.gd", "spoiled");
        let found = before.changes(&g, &[]);
        put(&g, "mods/victim/main.gd", "a newer version");
        fs::remove_dir_all(g.dir.join("mods/bystander")).unwrap();
        assert!(!found.all.iter().any(|c| c.is_there(&g)));
        put_back(&g, &found.all).unwrap();
        assert_eq!(get(&g, "mods/victim/main.gd").unwrap(), "a newer version");
        assert!(!g.dir.join("mods/bystander").exists());
    }

    #[test]
    fn tells_of_a_mod_that_is_gone_and_one_it_has_no_copy_of() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(t.path());
        let large = "x".repeat(MAX_KEPT as usize + 1);
        put(&g, "mods/victim/big.pck", &large);
        let before = Mods::take(&g);
        fs::remove_dir_all(g.dir.join("mods/bystander")).unwrap();
        put(&g, "mods/victim/big.pck", "small");
        let found = before.changes(&g, &[]);
        assert_eq!((found.gone.len(), found.different.len()), (1, 1));
        assert!(!can_put_back(&found.all));
        assert_eq!(put_back(&g, &found.all), Ok(1));
        assert_eq!(get(&g, "mods/victim/big.pck").unwrap(), "small");
    }

    #[test]
    fn undoes_a_switch_only_if_nothing_else_changed() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(t.path());
        put(&g, "mods_disabled/sleeper/main.gd", "one");
        let before = Mods::take(&g);
        for name in ["resting", "sleeper"] {
            let from = g.dir.join("mods_disabled").join(name);
            fs::rename(from, g.dir.join("mods").join(name)).unwrap();
        }
        put(&g, "mods/sleeper/main.gd", "two");
        let found = before.changes(&g, &[]);
        assert_eq!(found.new, ["resting", "sleeper"]);
        assert!(found.gone.is_empty() && found.different.is_empty());
        assert_eq!(put_back(&g, &found.all), Ok(0));
        assert!(g.dir.join("mods_disabled/resting/main.gd").exists());
        assert!(!g.dir.join("mods/sleeper").exists());
        assert!(!g.dir.join("mods_disabled/sleeper").exists());
    }

    #[test]
    fn a_forged_report_reaches_nothing_outside_the_mods() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(&t.path().join("game"));
        fs::write(t.path().join("own.gd"), "mine").unwrap();
        for (root, entry, path) in [
            (0, "..", "own.gd"),
            (0, "victim", "../../../own.gd"),
            (0, "victim", "/own.gd"),
            (0, "victim", "\\\\server\\own.gd"),
            (0, "victim", "C:own.gd"),
            (0, "victim", "save.dat"),
            (0, "../..", ""),
            (9, "victim", "main.gd"),
        ] {
            let place = Place {
                root,
                on: true,
                entry: entry.into(),
                path: path.into(),
            };
            assert!(path_of(&g, &place).is_none(), "{entry} {path}");
        }
    }

    #[test]
    fn a_changed_copy_is_not_put_back() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(t.path());
        let before = Mods::take(&g);
        put(&g, "mods/victim/main.gd", "spoiled");
        let found = before.changes(&g, &[]);
        put(&g, "mods/DefiladeSE/dmm-before/1", "spoiled as well");
        assert!(put_back(&g, &found.all).is_err());
        assert_eq!(get(&g, "mods/victim/main.gd").unwrap(), "spoiled");
    }

    #[cfg(unix)]
    #[test]
    fn follows_no_links() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(&t.path().join("game"));
        let mine = t.path().join("mine");
        fs::create_dir_all(&mine).unwrap();
        fs::write(mine.join("main.gd"), "one").unwrap();
        std::os::unix::fs::symlink(&mine, g.mod_roots[0].join("linked")).unwrap();
        let before = Mods::take(&g);
        fs::write(mine.join("main.gd"), "two").unwrap();
        assert_eq!(before.changes(&g, &[]), Changes::default());
        // A folder that was swapped for a link since the report was written.
        put(&g, "mods/victim/main.gd", "spoiled");
        let found = before.changes(&g, &[]);
        fs::remove_dir_all(g.dir.join("mods/victim")).unwrap();
        std::os::unix::fs::symlink(&mine, g.dir.join("mods/victim")).unwrap();
        put_back(&g, &found.all).unwrap();
        assert_eq!(fs::read_to_string(mine.join("main.gd")).unwrap(), "two");
    }

    #[test]
    fn a_mod_the_player_added_counts_as_there_before() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(t.path());
        let mut before = Mods::take(&g);
        for name in ["asked", "spoiled", "stowaway"] {
            put(
                &g,
                &format!("mods_disabled/{name}/mod.json"),
                &format!(r#"{{"id":"{name}"}}"#),
            );
            put(&g, &format!("mods_disabled/{name}/main.gd"), "extends Node");
        }
        // A newer version of one that was there.
        put(&g, "mods_disabled/resting/main.gd", "extends Node # 2");
        for m in mods::list(&g).iter().filter(|m| m.id != "stowaway") {
            let added = Added::of(&g, m);
            assert_eq!(added.is_some(), !m.active_folder);
            if let Some(added) = added {
                // As it reaches the guard.
                let text = serde_json::to_string(&added).unwrap();
                before.add(&g, serde_json::from_str(&text).unwrap());
            }
        }
        assert_eq!(before.changes(&g, &[]).new, ["stowaway"]);
        for name in ["asked", "spoiled"] {
            let from = g.dir.join("mods_disabled").join(name);
            fs::rename(from, g.mod_roots[0].join(name)).unwrap();
        }
        put(&g, "mods/spoiled/main.gd", "extends Node # and more");
        let loaded = ["asked".to_string(), "spoiled".to_string()];
        let found = before.changes(&g, &loaded);
        assert_eq!(found.new, ["spoiled", "stowaway"]);
        assert!(found.different.is_empty() && found.gone.is_empty());
    }

    #[test]
    fn an_update_of_a_mod_that_was_on_is_no_change() {
        let name = ["victim".to_string()];
        // The guard can hear of it before or after the new version is loaded, or while it is off.
        for (heard_late, loads) in [(false, true), (true, true), (true, false)] {
            let t = tempfile::tempdir().unwrap();
            let g = setup(t.path());
            let mut before = Mods::take(&g);
            let (on, off) = (
                g.dir.join("mods/victim"),
                g.dir.join("mods_disabled/victim"),
            );
            fs::create_dir_all(g.dir.join("mods_disabled")).unwrap();
            fs::rename(&on, &off).unwrap();
            put(&g, "mods_disabled/victim/main.gd", "extends Node # new");
            let added = mods::list(&g).into_iter().find(|m| m.entry == "victim");
            let added = Added::of(&g, &added.unwrap()).unwrap();
            if !heard_late {
                before.add(&g, added.clone());
            }
            if loads {
                fs::rename(&off, &on).unwrap();
            }
            if heard_late {
                before.add(&g, added);
            }
            assert_eq!(before.changes(&g, &name), Changes::default());
            let now = if loads { "mods" } else { "mods_disabled" };
            put(&g, &format!("{now}/victim/main.gd"), "extends Node # worse");
            let found = before.changes(&g, &name);
            assert_eq!([found.different, found.new].concat(), name);
        }
    }

    #[test]
    fn a_mod_the_player_loaded_is_no_change_unless_its_files_are_different() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for name in ["asked", "alone"] {
            put(
                &g,
                &format!("mods_disabled/{name}/mod.json"),
                &format!(r#"{{"id":"{name}"}}"#),
            );
            put(&g, &format!("mods_disabled/{name}/main.gd"), "extends Node");
        }
        let before = Mods::take(&g);
        fs::create_dir_all(&g.mod_roots[0]).unwrap();
        for name in ["asked", "alone"] {
            fs::rename(
                g.dir.join("mods_disabled").join(name),
                g.mod_roots[0].join(name),
            )
            .unwrap();
        }
        let loaded = ["asked".to_string(), "new".to_string()];
        assert_eq!(before.changes(&g, &loaded).new, ["alone"]);
        // Whoever writes a name into that list can't hide what else happened to the mod.
        put(&g, "mods/asked/main.gd", "extends Node2D");
        put(&g, "mods/new/mod.json", r#"{"id":"new"}"#);
        assert_eq!(before.changes(&g, &loaded).new, ["alone", "asked", "new"]);
    }

    #[test]
    fn a_mod_with_countless_files_hides_nothing() {
        let t = tempfile::tempdir().unwrap();
        let g = setup(t.path());
        for i in 0..=MAX_FILES {
            fs::File::create(g.dir.join(format!("mods/bad/{i}"))).unwrap();
        }
        let before = Mods::take(&g);
        for id in ["victim", "bystander"] {
            put(&g, &format!("mods/{id}/main.gd"), "changed");
        }
        put(&g, "mods_disabled/resting/main.gd", "changed");
        // Nor does something in the way of the copies.
        put(&g, "mods/DefiladeSE/dmm-before", "x");
        let found = before.changes(&g, &[]);
        assert_eq!(found.different, ["bystander", "resting", "victim"]);
        assert_eq!(put_back(&g, &found.all), Ok(0));
        assert_eq!(get(&g, "mods/victim/main.gd").unwrap(), "extends Node");
    }
}
