//! Defilade Script Extender (DefiladeSE), the loader most mods need.
//!
//! On Windows and Proton it stands in for the game's `libsentry` DLL and passes calls on to
//! the original, kept as `libsentry_orig.dll`. This app only puts it there while a modded
//! game is running (see `session`). The rest of the time the loader is parked in the
//! DefiladeSE folder and the game's own DLL is in place, so starting from Steam is vanilla.

use crate::{
    ctx,
    game::{Build, Game},
    session, Result,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const EXTENDER_FOLDER: &str = "DefiladeSE";
pub const NAME: &str = "Defilade Script Extender";
pub const DLL: &str = "libsentry.windows.release.x86_64.dll";
const DLL_ORIGINAL: &str = "libsentry_orig.dll";
const MAC_FRAMEWORKS: &str = "Defilade.app/Contents/Frameworks";
const MAC_ORIGINAL: &str = "libsentry_orig.macos.release.dylib";
/// Our own files, inside the DefiladeSE folder.
const PARKED: &str = "dmm-loader.dll";
const RECORD: &str = "dmm-install.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Installed,
    /// Its folder is there but the loader DLL is not, for example when a Steam update
    /// replaced one that was installed by hand.
    NeedsReinstall,
    Missing,
}

/// Which .zip the installed copy came from.
#[derive(Serialize, Deserialize)]
struct Record {
    version: Option<String>,
    zip_size: u64,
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
    let ready = match game.build {
        Build::Windows => folder.join(PARKED).is_file() || is_ours(&game.dir.join(DLL)),
        Build::Mac => game.dir.join(MAC_FRAMEWORKS).join(MAC_ORIGINAL).is_file(),
    };
    if ready {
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

/// Replaces a file in one step, so a crash can't leave half of it.
fn put(from: &Path, to: &Path) -> Result<()> {
    let tmp = to.with_extension("dmm-tmp");
    ctx(
        fs::copy(from, &tmp).and_then(|_| fs::rename(&tmp, to)),
        format!(
            "Could not replace {} (is the game running?)",
            to.file_name().unwrap_or_default().to_string_lossy()
        ),
    )
}

/// Puts the game's own library back and parks the loader. `adopt` also takes in a loader
/// that was installed by hand. Does nothing if the game is already vanilla.
pub(crate) fn disarm(game: &Game, adopt: bool) -> Result<()> {
    let (Build::Windows, Some(folder)) = (game.build, folder(game)) else {
        return Ok(());
    };
    let (live, original, parked) = (
        game.dir.join(DLL),
        game.dir.join(DLL_ORIGINAL),
        folder.join(PARKED),
    );
    if !is_ours(&live) {
        return Ok(());
    }
    if !parked.is_file() || (adopt && fs::read(&live).ok() != fs::read(&parked).ok()) {
        put(&live, &parked)?;
    }
    if !original.is_file() || is_stand_in(&original) {
        return Err("Starting Defilade from Steam still loads mods, because the game's own libsentry file is missing. To fix it, open Defilade's Properties in Steam, then Installed Files, and choose Verify integrity of game files.".into());
    }
    put(&original, &live)
}

/// The loader is in the game folder, so the game loads mods however it is started.
pub(crate) fn is_live(game: &Game) -> bool {
    game.build == Build::Windows && is_ours(&game.dir.join(DLL))
}

/// Parks a copy of a loader that was installed by hand. Safe while the game uses it.
pub(crate) fn adopt(game: &Game) -> Result<()> {
    let folder = folder(game).ok_or("DefiladeSE isn't installed")?;
    put(&game.dir.join(DLL), &folder.join(PARKED))
}

/// Puts the loader in place for a modded game.
pub(crate) fn arm(game: &Game) -> Result<()> {
    let folder = folder(game).ok_or("DefiladeSE isn't installed")?;
    let live = game.dir.join(DLL);
    if is_ours(&live) {
        return Ok(());
    }
    if is_stand_in(&live) {
        return Err("Another mod has replaced the game's libsentry file, so DefiladeSE can't load. Uninstall that mod first.".into());
    }
    // Copied every time, because a Steam update can change it.
    put(&live, &game.dir.join(DLL_ORIGINAL))?;
    put(&folder.join(PARKED), &live)
}

/// Installs from an unpacked archive: `dll` and `from` are its loader DLL and DefiladeSE
/// folder. Existing files in the folder that the archive lacks (settings, logs) are kept.
pub(crate) fn install(game: &Game, dll: &Path, from: &Path, zip_size: u64) -> Result<()> {
    if game.build != Build::Windows {
        return Err("This is the Windows version of DefiladeSE. The Mac version has to be installed by hand for now.".into());
    }
    if session::active(game) {
        return Err("Close Defilade first, then install DefiladeSE.".into());
    }
    // Failing here only means the game's own library is missing. That is reported on its
    // own, and is no reason to refuse the install.
    let _ = disarm(game, true);
    let folder = game.mod_roots[0].join(EXTENDER_FOLDER);
    copy_over(from, &folder)?;
    put(dll, &folder.join(PARKED))?;
    let live = game.dir.join(DLL);
    if is_ours(&live) {
        put(dll, &live)?;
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
