//! Defilade Script Extender (DefiladeSE), the loader most mods need.
//!
//! On Windows and Proton it stands in for the game's `libsentry` DLL and passes calls on to
//! the original, kept as `libsentry_orig.dll`. This app only puts it there while a modded
//! game is running (see `session`). The rest of the time the loader is parked in the
//! DefiladeSE folder and the game's own DLL is in place, so starting from Steam is vanilla.
//!
//! The Mac version works the same way with a `.dylib` inside `Defilade.app`. There the kept
//! original is moved back instead of copied, so the app is exactly as Steam installed it and
//! its signature stays whole.

use crate::{
    ctx,
    files::{self, replace, unfinished, writable},
    game::{Build, Game},
    mac, mods, session, Result,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const EXTENDER_FOLDER: &str = "DefiladeSE";
pub const NAME: &str = "Defilade Script Extender";
pub const DLL: &str = "libsentry.windows.release.x86_64.dll";
const DLL_ORIGINAL: &str = "libsentry_orig.dll";
pub const MAC_FRAMEWORKS: &str = "Defilade.app/Contents/Frameworks";
pub const MAC_DYLIB: &str = "libsentry.macos.release.dylib";
const MAC_ORIGINAL: &str = "libsentry_orig.macos.release.dylib";
/// Our own files, inside the DefiladeSE folder.
const PARKED: &str = "dmm-loader.dll";
const RECORD: &str = "dmm-install.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Installed,
    /// Its folder is there but the loader is not, for example when a Steam update
    /// replaced one that was installed by hand.
    NeedsReinstall,
    Missing,
}

/// Fingerprints of releases that were checked by hand, made by `fingerprint` from the
/// download on Nexus Mods. The loader is program code, so any other one is asked about.
const KNOWN: [&str; 4] = [
    // 1.1.3 for Windows
    "f77e6a176e18e666b6494981509d437a7e20b3779307a8d01e5e0679b4c9c00d",
    // 1.3.0 for Windows
    "6744572479153bc80c2d881ebb6dd54fe213b81910480a651b25f4f9230012aa",
    // 1.3.1 for Windows
    "0b30f8a9a3a28b5524da4a9ab611d27d72d28e8d1310888b3db85d5b989f0656",
    // 1.3.2 for Windows
    "21261ab32a4f08e11f3d1dea924d238ea9431dd4317b7181e3c3234b40d64277",
];

pub(crate) fn is_known(loader: &Path, folder: &Path) -> bool {
    fingerprint(loader, folder).is_ok_and(|f| KNOWN.contains(&f.as_str()))
}

/// Covers the loader, and the name and contents of every file in the DefiladeSE folder.
fn fingerprint(loader: &Path, folder: &Path) -> std::io::Result<String> {
    let mut files = vec![(String::new(), loader.to_path_buf())];
    let mut dirs = vec![(String::new(), folder.to_path_buf())];
    while let Some((name, dir)) = dirs.pop() {
        for e in fs::read_dir(dir)? {
            let e = e?;
            let name = format!("{name}/{}", e.file_name().to_string_lossy());
            match e.file_type()?.is_dir() {
                true => dirs.push((name, e.path())),
                false => files.push((name, e.path())),
            }
        }
    }
    files.sort();
    let mut all = Sha256::new();
    for (name, path) in files {
        all.update(Sha256::digest(name));
        all.update(Sha256::digest(fs::read(path)?));
    }
    Ok(all.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Which .zip the installed copy came from.
#[derive(Serialize, Deserialize)]
struct Record {
    version: Option<String>,
    zip_size: u64,
}

/// The name of the game library that the loader stands in for.
pub(crate) fn library(build: Build) -> &'static str {
    match build {
        Build::Windows => DLL,
        Build::Mac => MAC_DYLIB,
    }
}

/// Whether a file is that library or its kept original. Those change with every modded game.
pub(crate) fn is_library_name(name: &str) -> bool {
    let names = [DLL, DLL_ORIGINAL, MAC_DYLIB, MAC_ORIGINAL];
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// Where the game loads that library from, and where the loader looks for the original.
fn places(game: &Game) -> (PathBuf, PathBuf) {
    let (dir, original) = match game.build {
        Build::Windows => (game.dir.clone(), DLL_ORIGINAL),
        Build::Mac => (game.dir.join(MAC_FRAMEWORKS), MAC_ORIGINAL),
    };
    (dir.join(library(game.build)), dir.join(original))
}

pub(crate) fn folder(game: &Game) -> Option<PathBuf> {
    game.mod_roots
        .iter()
        .map(|r| r.join(EXTENDER_FOLDER))
        .find(|d| d.is_dir())
}

pub fn status(game: &Game) -> Status {
    let Some(folder) = folder(game) else {
        return Status::Missing;
    };
    if starts_well(&folder.join(PARKED)) || is_ours(&places(game).0) {
        Status::Installed
    } else {
        Status::NeedsReinstall
    }
}

/// The version DefiladeSE gives itself, such as "1.1.3".
pub fn version(game: &Game) -> Option<String> {
    version_in(&folder(game)?)
}

pub(crate) fn version_in(folder: &Path) -> Option<String> {
    let text = fs::read_to_string(folder.join("core/DefiladeSE.gd")).ok()?;
    let line = text.lines().find(|l| l.starts_with("const SE_VERSION"))?;
    line.split('"').nth(1).map(String::from)
}

/// Size of the .zip the installed copy came from, unless it was replaced by hand since.
pub(crate) fn installed_zip_size(game: &Game) -> Option<u64> {
    let bytes = fs::read(folder(game)?.join(RECORD)).ok()?;
    let record: Record = serde_json::from_slice(&bytes).ok()?;
    // Zero means it came from a folder.
    (record.version == version(game) && record.zip_size > 0).then_some(record.zip_size)
}

/// Far more than any of these libraries. Nothing larger is read into the memory.
const MAX_LIBRARY: u64 = 256 * 1024 * 1024;

fn mentions(file: &Path, text: &str) -> bool {
    let Ok(Some(bytes)) = read(file) else {
        return false;
    };
    let ascii = text.as_bytes().to_vec();
    let wide: Vec<u8> = ascii.iter().flat_map(|b| [*b, 0]).collect();
    [ascii, wide]
        .iter()
        .any(|n| bytes.windows(n.len()).any(|w| w == n.as_slice()))
}

/// A stand-in has to name the original library it forwards to. The game's own does not.
/// Other mods use the same trick, so this is not always DefiladeSE.
fn is_stand_in(dll: &Path) -> bool {
    mentions(dll, "libsentry_orig")
}

fn is_ours(dll: &Path) -> bool {
    is_stand_in(dll) && mentions(dll, "DefiladeSE")
}

/// Also knows the parked loader by its exact contents, in case a build of it lacks those
/// names.
fn is_loader(dll: &Path, parked: &Path) -> bool {
    is_ours(dll) || matches!(read(parked), Ok(Some(p)) if files::holds(dll, &p))
}

fn put(from: &Path, to: &Path) -> Result<()> {
    let copy = |out: &mut fs::File| {
        std::io::copy(&mut fs::File::open(from)?, out)?;
        Ok(())
    };
    replaced(replace(to, copy), to)
}

fn put_bytes(bytes: &[u8], to: &Path) -> Result<()> {
    replaced(replace(to, |out| out.write_all(bytes)), to)
}

/// Whether a library begins with zeros, or is empty. A power cut can leave both, and no
/// library starts that way.
fn blank(start: &[u8]) -> bool {
    start.iter().take(16).all(|b| *b == 0)
}

fn starts_well(library: &Path) -> bool {
    let mut start = Vec::new();
    let file = fs::File::open(library).map(|f| f.take(16));
    file.and_then(|mut f| f.read_to_end(&mut start)).is_ok() && !blank(&start)
}

/// Nothing if the file isn't there, or is a blank one from a power cut.
/// Any other trouble is an error, because a file that can't be read may still be the loader.
fn read(file: &Path) -> Result<Option<Vec<u8>>> {
    if fs::metadata(file).is_ok_and(|m| m.len() > MAX_LIBRARY) {
        return Err(format!("{} is far too large", name_of(file)));
    }
    match fs::read(file) {
        Ok(bytes) => Ok(Some(bytes).filter(|b| !blank(b))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Could not read {}: {e}", name_of(file))),
    }
}

fn name_of(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn replaced(result: std::io::Result<()>, to: &Path) -> Result<()> {
    let blocked = matches!(&result, Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied);
    let what = format!("Could not replace {} (is the game running?)", name_of(to));
    let result = ctx(result, what);
    if cfg!(target_os = "macos") && blocked {
        return result.map_err(|e| format!("{}. If macOS blocked it, open System Settings, then Privacy & Security, then App Management, and allow Defilade Mod Management.", e.trim_end_matches('.')));
    }
    result
}

/// Keeps a copy of the loader, ready to be put in place.
fn park(game: &Game, loader: &Path, parked: &Path) -> Result<()> {
    way_made(parked)?;
    put(loader, parked)?;
    match game.build {
        Build::Windows => Ok(()),
        Build::Mac => mac::make_loadable(parked),
    }
}

/// Puts the game's own library back and parks the loader. `adopt` also takes in a loader
/// that was installed by hand. Does nothing if the game is already vanilla.
pub(crate) fn disarm(game: &Game, adopt: bool) -> Result<()> {
    let (live, original) = places(game);
    for file in [&live, &original] {
        // From a crash halfway. The second is what 0.5.0 called it.
        for tmp in [unfinished(file), file.with_extension("dmm-tmp")] {
            let _ = fs::remove_file(tmp);
        }
    }
    let has_original = read(&original)?.is_some() && !is_stand_in(&original);
    if read(&live)?.is_none() {
        // Something took the loader away, such as a virus scanner.
        return match has_original {
            true => put_original_back(game),
            false => Ok(()),
        };
    }
    // Without its folder the loader is of no use, but it still has to go.
    let parked = folder(game).map(|f| f.join(PARKED));
    let loader = match &parked {
        Some(parked) => is_loader(&live, parked),
        None => is_ours(&live),
    };
    if !loader {
        // Steam replaced the loader, or arming stopped halfway. The spare copy of the
        // original would leave an extra file in the Mac app.
        if game.build == Build::Mac && has_original && !is_stand_in(&live) {
            return ctx(
                fs::remove_file(&original),
                "Could not tidy up Defilade's app",
            );
        }
        return Ok(());
    }
    if let Some(parked) = parked {
        if !starts_well(&parked) || (adopt && read(&live).ok() != read(&parked).ok()) {
            park(game, &live, &parked)?;
        }
    }
    if !has_original {
        return Err("Starting Defilade from Steam still loads mods, because the game's own libsentry file is missing. To fix it, open Defilade's Properties in Steam, then Installed Files, and choose Verify integrity of game files.".into());
    }
    put_original_back(game)
}

fn put_original_back(game: &Game) -> Result<()> {
    let (live, original) = places(game);
    let moved = || {
        writable(&live);
        replaced(fs::rename(&original, &live), &live)
    };
    match game.build {
        // Moving it needs no space, so that works on a full disk.
        Build::Windows => put(&original, &live).or_else(|e| moved().map_err(|_| e)),
        Build::Mac => moved(),
    }
}

/// The files that decide what runs in the game, as they were before a modded game. Mods can
/// change any file while they run, so the guard keeps these in its own memory.
pub(crate) struct Before {
    library: Vec<u8>,
    loader: Vec<u8>,
    settings: Option<Vec<u8>>,
    steam_build: Option<String>,
    /// The game has started, so whatever Steam had to do before that is over.
    started: bool,
    /// Files that are different and were left so, because Steam may have updated them.
    pub left: Vec<String>,
}

/// Godot reads this file beside the program at every start, and it can name a script to run.
fn override_file(game: &Game) -> PathBuf {
    let dir = match game.build {
        Build::Windows => game.dir.clone(),
        Build::Mac => game.dir.join("Defilade.app/Contents/MacOS"),
    };
    dir.join("override.cfg")
}

impl Before {
    /// Nothing if the loader isn't in place, or the game's own library is missing. Also nothing
    /// if the game is already `running`, because then mods may have changed all of it.
    pub fn take(game: &Game, running: bool) -> Option<Before> {
        let (live, original) = places(game);
        if running || !is_live(game) || is_stand_in(&original) {
            return None;
        }
        Some(Before {
            library: read(&original).ok()??,
            loader: read(&live).ok()??,
            settings: read(&override_file(game)).ok()?,
            steam_build: game.steam_build(),
            started: false,
            left: vec![],
        })
    }

    /// Called when the game is first seen. Steam updates it before it starts and never while it
    /// runs. So this is the last time that Steam's own notes can explain why something is
    /// different.
    pub fn game_started(&mut self, game: &Game) {
        self.started = true;
        if self.same_version(game) {
            return;
        }
        self.steam_build = game.steam_build();
        let (live, _) = places(game);
        if !is_stand_in(&live) && !files::holds(&live, &self.loader) {
            if let Ok(Some(library)) = read(&live) {
                self.library = library;
            }
        }
        if let Ok(settings) = read(&override_file(game)) {
            self.settings = settings;
        }
    }

    /// False if a Steam update can be why something is different now.
    fn same_version(&self, game: &Game) -> bool {
        game.steam_is_done() && game.steam_build() == self.steam_build
    }

    /// Makes sure that `disarm` puts the right library back. Adds the names of files that
    /// something else had changed.
    pub fn repair_library(&mut self, game: &Game, changed: &mut Vec<String>) -> Result<()> {
        let (live, original) = places(game);
        if way_made(&live)? {
            changed.push(name_of(&live));
        }
        let gone = fs::metadata(&live).map_or_else(
            |e| e.kind() == std::io::ErrorKind::NotFound,
            |m| m.len() == 0,
        );
        if gone || files::holds(&live, &self.loader) || is_ours(&live) {
            // Steam doesn't know this file, so an update never changes it.
            if !files::holds(&original, &self.library) {
                let there = original.symlink_metadata().is_ok();
                way_made(&original)?;
                put_bytes(&self.library, &original)?;
                if there {
                    changed.push(name_of(&original));
                }
            }
        } else if !files::holds(&live, &self.library) {
            if self.same_version(game) {
                put_bytes(&self.library, &live)?;
                changed.push(name_of(&live));
            } else {
                // One that can't be read may still be the loader, so that is tried again.
                read(&live)?;
                if self.started {
                    self.left.push(name_of(&live));
                }
            }
        }
        Ok(())
    }

    /// The same for the rest, which matters less than getting the loader out. Each on its own,
    /// so that trouble with one doesn't keep the other.
    pub fn repair_rest(&self, game: &Game, changed: &mut Vec<String>) -> Result<()> {
        let settings = self.repair_settings(game, changed);
        self.repair_parked(game, changed).and(settings)
    }

    fn repair_parked(&self, game: &Game, changed: &mut Vec<String>) -> Result<()> {
        if let Some(parked) = folder(game).map(|f| f.join(PARKED)) {
            if !files::holds(&parked, &self.loader) {
                way_made(&parked)?;
                put_bytes(&self.loader, &parked)?;
                changed.push(name_of(&parked));
            }
        }
        Ok(())
    }

    fn repair_settings(&self, game: &Game, changed: &mut Vec<String>) -> Result<()> {
        let settings = override_file(game);
        let there = settings.symlink_metadata().is_ok();
        let same = match &self.settings {
            Some(before) => files::holds(&settings, before),
            // An empty one does nothing.
            None => !there || files::holds(&settings, b""),
        };
        if same || !(self.started || self.same_version(game)) {
            return Ok(());
        }
        if there {
            // Kept in `mods_removed` in the game's folder, which is on the same drive. Should
            // that fail, any other name will do, because the game mustn't read it.
            mods::retire(&game.dir.join("mods"), &settings)
                .map(|_| ())
                .or_else(|e| files::put_aside(&settings).map_err(|_| e))?;
        }
        if let Some(before) = &self.settings {
            put_bytes(before, &settings)?;
        }
        changed.push(name_of(&settings));
        Ok(())
    }
}

/// Moves a folder out of the way that is where one of these files belongs.
fn way_made(file: &Path) -> Result<bool> {
    let what = format!("Could not move the folder {}", name_of(file));
    ctx(files::make_way(file), what)
}

/// The loader is in the game folder, so the game loads mods however it is started.
pub(crate) fn is_live(game: &Game) -> bool {
    folder(game).is_some_and(|f| is_loader(&places(game).0, &f.join(PARKED)))
}

/// Parks a copy of a loader that was installed by hand. Safe while the game uses it.
pub(crate) fn adopt(game: &Game) -> Result<()> {
    let folder = folder(game).ok_or("DefiladeSE isn't installed")?;
    park(game, &places(game).0, &folder.join(PARKED))
}

/// Puts the loader in place for a modded game.
pub(crate) fn arm(game: &Game) -> Result<()> {
    let folder = folder(game).ok_or("DefiladeSE isn't installed")?;
    if game.build == Build::Mac && mac::refuses_loaders(&game.dir.join("Defilade.app")) {
        return Err("macOS only lets this copy of Defilade load files from its own developer, so mods can't load. DefiladeSE's Nexus Mods page has a Terminal command for this in its Mac instructions. Starting from Steam still works without mods.".into());
    }
    let (live, original) = places(game);
    let parked = folder.join(PARKED);
    if is_loader(&live, &parked) {
        return Ok(());
    }
    if is_stand_in(&live) {
        return Err("Another mod has replaced the game's libsentry file, so DefiladeSE can't load. Uninstall that mod first.".into());
    }
    // Such as after a crash. Copying that would spoil the kept original, the only good one left.
    if read(&live)?.is_none() {
        return Err("The game's own libsentry file is missing or empty. To fix it, open Defilade's Properties in Steam, then Installed Files, and choose Verify integrity of game files.".into());
    }
    if !starts_well(&parked) {
        return Err("DefiladeSE's own file is damaged. Install DefiladeSE again.".into());
    }
    // Copied every time, because a Steam update can change it.
    put(&live, &original)?;
    put(&parked, &live)
}

/// Installs from an unpacked archive: `loader` and `from` are its stand-in library and
/// DefiladeSE folder. Existing files in the folder that the archive lacks (settings, logs) are kept.
pub(crate) fn install(game: &Game, loader: &Path, from: &Path, zip_size: u64) -> Result<()> {
    if session::active(game) {
        return Err("Close Defilade first, then install DefiladeSE.".into());
    }
    // Failing here only means the game's own library is missing. That is reported on its
    // own, and is no reason to refuse the install.
    let _ = disarm(game, true);
    let folder = game.mod_roots[0].join(EXTENDER_FOLDER);
    swap_in(from, &folder)?;
    let parked = folder.join(PARKED);
    let (live, _) = places(game);
    // Only when the original is missing, so the loader could not be taken out.
    let still_live = is_loader(&live, &parked);
    park(game, loader, &parked)?;
    if still_live {
        put(&parked, &live)?;
    }
    let record = Record {
        version: version(game),
        zip_size,
    };
    let json = serde_json::to_vec(&record).map_err(|e| e.to_string())?;
    ctx(
        fs::write(folder.join(RECORD), json),
        "Could not record the DefiladeSE version",
    )
}

/// Every file under `dir`, as the way there from it.
fn files_in(dir: &Path, at: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in fs::read_dir(dir.join(at))? {
        let e = e?;
        let path = at.join(e.file_name());
        match e.path().is_dir() {
            true => files_in(dir, &path, out)?,
            false => out.push(path),
        }
    }
    Ok(())
}

/// Moves the unpacked files over those in `to` and leaves everything else there alone. Either
/// all of them are new afterwards or none, because half an update of DefiladeSE loads no mods.
fn swap_in(from: &Path, to: &Path) -> Result<()> {
    let mut files = Vec::new();
    ctx(
        files_in(from, Path::new(""), &mut files),
        "Could not read the unpacked files",
    )?;
    let new = |f: &PathBuf| files::unfinished(&to.join(f));
    let old = |f: &PathBuf| new(f).with_extension("dmm-old");
    // What takes room or time comes first, beside the files in use.
    let ready = files.iter().try_for_each(|f| {
        let what = format!("Could not write {}", to.join(f).display());
        let made = new(f).parent().map_or(Ok(()), fs::create_dir_all);
        let there = made.and_then(|()| {
            fs::rename(from.join(f), new(f)).or_else(|_| fs::copy(from.join(f), new(f)).map(drop))
        });
        ctx(there, what)
    });
    let mut done = Vec::new();
    let swapped = ready.and_then(|()| {
        files.iter().try_for_each(|f| {
            let target = to.join(f);
            let _ = fs::remove_file(old(f));
            if target.exists() {
                replaced(fs::rename(&target, old(f)), &target)?;
            }
            done.push(f);
            replaced(fs::rename(new(f), &target), &target)
        })
    });
    if swapped.is_err() {
        for f in done {
            let target = to.join(f);
            let _ = fs::remove_file(&target);
            let _ = fs::rename(old(f), &target);
        }
    }
    for f in &files {
        let _ = fs::remove_file(new(f));
        if to.join(f).exists() {
            let _ = fs::remove_file(old(f));
        }
    }
    swapped
}

pub(crate) fn copy_over(from: &Path, to: &Path) -> Result<()> {
    ctx(
        fs::create_dir_all(to),
        format!("Could not create {}", to.display()),
    )?;
    for e in ctx(fs::read_dir(from), "Could not read the unpacked files")?.flatten() {
        let target = to.join(e.file_name());
        if e.path().is_dir() {
            copy_over(&e.path(), &target)?;
        } else {
            ctx(
                fs::copy(e.path(), &target),
                format!("Could not write {}", target.display()),
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{game, mac_game};

    const LOADER: &str = "DefiladeSE -> libsentry_orig";

    #[test]
    fn half_an_update_is_undone() {
        let t = tempfile::tempdir().unwrap();
        let (from, to) = (t.path().join("from"), t.path().join("to"));
        let fill = |dir: &Path, names: &[&str], text: &str| {
            for n in names {
                let file = dir.join(n);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, text).unwrap();
            }
        };
        let names = ["core/a.gd", "core/b.gd", "ui/c.gd", "d.txt"];
        fill(&to, &names[..3], "old");
        fill(&to, &["core/mine.json"], "kept");
        let read = |n: &str| fs::read_to_string(to.join(n)).ok();
        // Each file in turn can't be moved away.
        for n in &names[..3] {
            fill(&from, &names, "new");
            let block = to.join(format!("{n}.dmm-old"));
            fs::create_dir_all(block.join("x")).unwrap();
            assert!(swap_in(&from, &to).is_err());
            fs::remove_dir_all(block).unwrap();
            for n in &names[..3] {
                assert_eq!(read(n).as_deref(), Some("old"), "{n}");
            }
            assert_eq!(read("d.txt"), None);
        }
        fill(&from, &names, "new");
        swap_in(&from, &to).unwrap();
        for n in names {
            assert_eq!(read(n).as_deref(), Some("new"), "{n}");
        }
        assert_eq!(read("core/mine.json").as_deref(), Some("kept"));
        let left = fs::read_dir(to.join("core")).unwrap().count();
        assert_eq!(left, 3, "nothing of ours stays");
    }

    /// Both kinds of game, with the loader in place.
    fn while_playing(dir: &Path) -> [Game; 2] {
        let games = [game(&dir.join("windows")), mac_game(&dir.join("mac"))];
        for g in &games {
            let folder = g.mod_roots[0].join(EXTENDER_FOLDER);
            fs::create_dir_all(&folder).unwrap();
            fs::create_dir_all(override_file(g).parent().unwrap()).unwrap();
            fs::write(folder.join(PARKED), LOADER).unwrap();
            fs::write(places(g).0, "game").unwrap();
            arm(g).unwrap();
            assert!(is_live(g));
        }
        games
    }

    fn live(g: &Game) -> String {
        fs::read_to_string(places(g).0).unwrap()
    }

    /// What the guard does when the game has closed.
    fn put_back(g: &Game, before: &mut Before) -> Vec<String> {
        let mut changed = vec![];
        before.repair_library(g, &mut changed).unwrap();
        disarm(g, false).unwrap();
        before.repair_rest(g, &mut changed).unwrap();
        changed
    }

    #[test]
    fn goes_back_to_vanilla_when_files_have_gone() {
        let t = tempfile::tempdir().unwrap();
        for g in while_playing(t.path()) {
            fs::remove_dir_all(&g.mod_roots[0]).unwrap();
            disarm(&g, false).unwrap();
            assert_eq!(live(&g), "game");
        }
        for g in while_playing(t.path()) {
            fs::remove_file(places(&g).0).unwrap();
            disarm(&g, false).unwrap();
            assert_eq!(live(&g), "game");
        }
        for g in while_playing(t.path()) {
            let mut before = Before::take(&g, false).unwrap();
            fs::remove_file(places(&g).1).unwrap();
            assert!(put_back(&g, &mut before).is_empty());
            assert_eq!(live(&g), "game");
        }
    }

    #[test]
    fn a_library_that_cannot_be_read_does_not_count_as_vanilla() {
        let t = tempfile::tempdir().unwrap();
        for g in while_playing(t.path()) {
            let (live, _) = places(&g);
            fs::remove_file(&live).unwrap();
            // Reading a folder as a file fails on every system.
            fs::create_dir(&live).unwrap();
            assert!(disarm(&g, false).is_err());
        }
    }

    #[test]
    fn puts_back_the_files_from_before_the_game() {
        let t = tempfile::tempdir().unwrap();
        for g in while_playing(t.path()) {
            let mut before = Before::take(&g, false).unwrap();
            let (library, original) = places(&g);
            let parked = folder(&g).unwrap().join(PARKED);
            assert!(put_back(&g, &mut before).is_empty());
            for file in [&library, &original, &parked, &override_file(&g)] {
                arm(&g).unwrap();
                fs::write(file, "changed").unwrap();
                assert_eq!(put_back(&g, &mut before), [name_of(file)]);
                assert_eq!(live(&g), "game");
                assert_eq!(fs::read_to_string(&parked).unwrap(), LOADER);
                assert!(!override_file(&g).exists());
            }
        }
    }

    #[test]
    fn keeps_what_the_player_or_a_steam_update_changed() {
        let t = tempfile::tempdir().unwrap();
        let g = &while_playing(&t.path().join("steamapps/common"))[0];
        // The test games are one folder deeper than real ones.
        let g = &Game {
            dir: t.path().join("steamapps/common/windows"),
            ..g.clone()
        };
        let manifest = t.path().join("steamapps/appmanifest_5246700.acf");
        let steam = |state: u32, build: u32| {
            let acf = format!("\"StateFlags\"\t\t\"{state}\"\n\"buildid\"\t\t\"{build}\"\n");
            fs::write(&manifest, acf).unwrap();
        };
        steam(4, 1);
        fs::write(override_file(g), "the player's own").unwrap();
        let mut before = Before::take(g, false).unwrap();
        // In the middle of an update, and after it.
        for (state, build) in [(1026, 1), (4, 2)] {
            fs::write(places(g).0, "game v2").unwrap();
            steam(state, build);
            assert!(put_back(g, &mut before).is_empty());
            assert_eq!(live(g), "game v2");
        }
        let settings = fs::read_to_string(override_file(g)).unwrap();
        assert_eq!(settings, "the player's own");

        steam(4, 1);
        assert_eq!(put_back(g, &mut before), [DLL]);
        assert_eq!(live(g), "game");
    }

    #[test]
    fn replaces_read_only_files_and_clears_up_after_a_crash() {
        let t = tempfile::tempdir().unwrap();
        for g in while_playing(t.path()) {
            let (library, original) = places(&g);
            let mut permissions = fs::metadata(&library).unwrap().permissions();
            permissions.set_readonly(true);
            fs::set_permissions(&library, permissions).unwrap();
            let left = [
                library.with_extension("dmm-tmp"),
                unfinished(&library),
                unfinished(&original),
            ];
            for file in &left {
                fs::write(file, "half").unwrap();
            }
            disarm(&g, false).unwrap();
            assert_eq!(live(&g), "game");
            assert!(!left.iter().any(|f| f.exists()));
        }
    }

    #[cfg(unix)]
    #[test]
    fn never_writes_through_a_link() {
        let t = tempfile::tempdir().unwrap();
        let g = &while_playing(t.path())[0];
        disarm(g, false).unwrap();
        let outside = t.path().join("outside");
        fs::write(&outside, "private").unwrap();
        std::os::unix::fs::symlink(&outside, unfinished(&places(g).0)).unwrap();
        arm(g).unwrap();
        assert_eq!(live(g), LOADER);
        assert_eq!(fs::read_to_string(&outside).unwrap(), "private");
    }

    #[test]
    fn nothing_in_the_way_keeps_the_files_from_going_back() {
        let t = tempfile::tempdir().unwrap();
        for i in 0..5 {
            for g in while_playing(&t.path().join(i.to_string())) {
                let mut before = Before::take(&g, false).unwrap();
                let (library, original) = places(&g);
                let parked = folder(&g).unwrap().join(PARKED);
                fs::write(override_file(&g), "[autoload]").unwrap();
                fs::write(&original, "changed").unwrap();
                match i {
                    0 => {
                        for file in [&library, &original, &parked] {
                            fs::create_dir_all(unfinished(file).join("x")).unwrap();
                        }
                    }
                    // Where changed files are kept.
                    4 => fs::write(g.dir.join("mods_removed"), "").unwrap(),
                    _ => {
                        let file = [&library, &original, &parked][i - 1];
                        fs::remove_file(file).unwrap();
                        fs::create_dir_all(file.join("x")).unwrap();
                    }
                }
                put_back(&g, &mut before);
                assert_eq!(live(&g), "game", "{i}");
                assert_eq!(fs::read_to_string(&parked).unwrap(), LOADER);
                assert!(!override_file(&g).exists());
            }
        }
    }

    #[test]
    fn an_update_is_no_excuse_once_the_game_has_started() {
        let t = tempfile::tempdir().unwrap();
        let g = &while_playing(&t.path().join("steamapps/common"))[0];
        let g = &Game {
            dir: t.path().join("steamapps/common/windows"),
            ..g.clone()
        };
        let steam = |build: u32| {
            let acf = format!("\"StateFlags\"\t\t\"4\"\n\"buildid\"\t\t\"{build}\"\n");
            fs::write(t.path().join("steamapps/appmanifest_5246700.acf"), acf).unwrap();
        };
        steam(1);
        let mut before = Before::take(g, false).unwrap();
        // Steam updates the game first, as it does before it starts one.
        steam(2);
        fs::write(places(g).0, "game v2").unwrap();
        fs::write(override_file(g), "from the update").unwrap();
        before.game_started(g);
        assert!(put_back(g, &mut before).is_empty());
        assert_eq!(live(g), "game v2");

        arm(g).unwrap();
        let mut before = Before::take(g, false).unwrap();
        before.game_started(g);
        steam(3);
        fs::write(override_file(g), "[autoload]").unwrap();
        assert_eq!(put_back(g, &mut before), ["override.cfg"]);
        let settings = fs::read_to_string(override_file(g)).unwrap();
        assert_eq!(
            (settings.as_str(), before.left.len()),
            ("from the update", 0)
        );

        // An update right after the game closed is possible, so this is only told.
        fs::write(places(g).0, "changed").unwrap();
        assert!(put_back(g, &mut before).is_empty());
        assert_eq!(
            (live(g).as_str(), before.left.as_slice()),
            ("changed", &[DLL.to_string()][..])
        );
    }

    #[test]
    fn an_empty_library_never_replaces_the_kept_original() {
        let t = tempfile::tempdir().unwrap();
        for g in while_playing(t.path()) {
            let (live, original) = places(&g);
            for blank in ["", "\0\0\0\0\0\0"] {
                fs::write(&live, blank).unwrap();
                assert!(arm(&g).is_err());
                assert_eq!(fs::read_to_string(&original).unwrap(), "game");
            }
            disarm(&g, false).unwrap();
            assert_eq!(fs::read_to_string(live).unwrap(), "game");
        }
    }

    #[test]
    fn a_blank_loader_is_replaced_or_named_but_never_used() {
        let t = tempfile::tempdir().unwrap();
        for g in while_playing(t.path()) {
            let parked = folder(&g).unwrap().join(PARKED);
            let good = fs::read(places(&g).0).unwrap();
            fs::write(&parked, [0; 40]).unwrap();
            disarm(&g, false).unwrap();
            assert_eq!(live(&g), "game");
            assert_eq!(fs::read(&parked).unwrap(), good);

            fs::write(&parked, [0; 40]).unwrap();
            assert_eq!(status(&g), Status::NeedsReinstall);
            assert!(arm(&g).is_err());
            assert_eq!(live(&g), "game");
        }
    }
}
