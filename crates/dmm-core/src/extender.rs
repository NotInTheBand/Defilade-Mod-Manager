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
    game::{Build, Game},
    mac, session, Result,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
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
const KNOWN: [&str; 1] = [
    // 1.1.3 for Windows
    "f77e6a176e18e666b6494981509d437a7e20b3779307a8d01e5e0679b4c9c00d",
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
    if folder.join(PARKED).is_file() || is_ours(&places(game).0) {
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

fn mentions(file: &Path, text: &str) -> bool {
    let Ok(bytes) = fs::read(file) else {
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
    is_ours(dll) || fs::read(dll).is_ok_and(|d| fs::read(parked).is_ok_and(|p| d == p))
}

/// Replaces a file in one step, so a crash can't leave half of it.
fn put(from: &Path, to: &Path) -> Result<()> {
    let tmp = to.with_extension("dmm-tmp");
    replaced(fs::copy(from, &tmp).and_then(|_| fs::rename(&tmp, to)), to)
}

fn replaced(result: std::io::Result<()>, to: &Path) -> Result<()> {
    let blocked = matches!(&result, Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied);
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let result = ctx(
        result,
        format!("Could not replace {name} (is the game running?)"),
    );
    if cfg!(target_os = "macos") && blocked {
        return result.map_err(|e| format!("{e}. If macOS blocked it, open System Settings, then Privacy & Security, then App Management, and allow Defilade Mod Management."));
    }
    result
}

/// Keeps a copy of the loader, ready to be put in place.
fn park(game: &Game, loader: &Path, parked: &Path) -> Result<()> {
    put(loader, parked)?;
    match game.build {
        Build::Windows => Ok(()),
        Build::Mac => mac::make_loadable(parked),
    }
}

/// Puts the game's own library back and parks the loader. `adopt` also takes in a loader
/// that was installed by hand. Does nothing if the game is already vanilla.
pub(crate) fn disarm(game: &Game, adopt: bool) -> Result<()> {
    let Some(folder) = folder(game) else {
        return Ok(());
    };
    let (live, original) = places(game);
    let parked = folder.join(PARKED);
    if !is_loader(&live, &parked) {
        // Steam replaced the loader, or arming stopped halfway. The spare copy of the
        // original would leave an extra file in the Mac app.
        let spare = live.is_file() && !is_stand_in(&live) && original.is_file();
        if game.build == Build::Mac && spare && !is_stand_in(&original) {
            return ctx(
                fs::remove_file(&original),
                "Could not tidy up Defilade's app",
            );
        }
        return Ok(());
    }
    if !parked.is_file() || (adopt && fs::read(&live).ok() != fs::read(&parked).ok()) {
        park(game, &live, &parked)?;
    }
    if !original.is_file() || is_stand_in(&original) {
        return Err("Starting Defilade from Steam still loads mods, because the game's own libsentry file is missing. To fix it, open Defilade's Properties in Steam, then Installed Files, and choose Verify integrity of game files.".into());
    }
    match game.build {
        Build::Windows => put(&original, &live),
        Build::Mac => replaced(fs::rename(&original, &live), &live),
    }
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
    copy_over(from, &folder)?;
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
