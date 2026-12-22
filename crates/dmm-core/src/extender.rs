//! Defilade Script Extender (DefiladeSE), the loader most mods need.
//!
//! On Windows and Proton it stands in for the game's `libsentry` DLL and passes calls on to
//! the original, kept as `libsentry_orig.dll`. A Steam update puts the original back, which
//! switches the loader off until it is installed again.

use crate::{
    ctx,
    game::{Build, Game},
    Result,
};
use serde::Serialize;
use std::fs;
use std::path::Path;

pub const EXTENDER_FOLDER: &str = "DefiladeSE";
pub const DLL: &str = "libsentry.windows.release.x86_64.dll";
const DLL_ORIGINAL: &str = "libsentry_orig.dll";
const MAC_FRAMEWORKS: &str = "Defilade.app/Contents/Frameworks";
const MAC_ORIGINAL: &str = "libsentry_orig.macos.release.dylib";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Installed,
    /// Its files are there but the game's own library is back, usually after a Steam update.
    NeedsReinstall,
    Missing,
}

pub fn status(game: &Game) -> Status {
    let folder = game
        .mod_roots
        .iter()
        .any(|r| r.join(EXTENDER_FOLDER).is_dir());
    let hooked = match game.build {
        Build::Windows => is_loader(&game.dir.join(DLL)),
        Build::Mac => game.dir.join(MAC_FRAMEWORKS).join(MAC_ORIGINAL).is_file(),
    };
    match (folder, hooked) {
        (true, true) => Status::Installed,
        (true, false) => Status::NeedsReinstall,
        _ => Status::Missing,
    }
}

/// The loader has to name the original library it forwards to; the game's own copy does not.
fn is_loader(dll: &Path) -> bool {
    let Ok(bytes) = fs::read(dll) else {
        return false;
    };
    let ascii = b"libsentry_orig".to_vec();
    let wide: Vec<u8> = ascii.iter().flat_map(|b| [*b, 0]).collect();
    [ascii, wide]
        .iter()
        .any(|n| bytes.windows(n.len()).any(|w| w == n.as_slice()))
}

/// Installs from an unpacked archive: `dll` and `folder` are its loader DLL and
/// DefiladeSE folder. Existing files in the folder that the archive lacks (settings,
/// logs) are kept.
pub(crate) fn install(game: &Game, dll: &Path, folder: &Path) -> Result<()> {
    if game.build != Build::Windows {
        return Err("This is the Windows version of DefiladeSE. The Mac version has to be installed by hand for now.".into());
    }
    let live = game.dir.join(DLL);
    // Only ever back up the game's own library, never an older loader.
    if live.is_file() && !is_loader(&live) {
        ctx(
            fs::copy(&live, game.dir.join(DLL_ORIGINAL)),
            "Could not back up the game's library",
        )?;
    }
    copy_over(folder, &game.mod_roots[0].join(EXTENDER_FOLDER))?;
    ctx(
        fs::copy(dll, &live),
        "Could not install the loader (is the game running?)",
    )?;
    Ok(())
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
