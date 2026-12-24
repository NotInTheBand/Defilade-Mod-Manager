//! Finds a Defilade install and manages the mods in it.
//!
//! Everything here is plain file work, so it can be tested without the game or a window.

mod accepted;
pub mod altered;
mod beside;
#[cfg(feature = "lobby-mods")]
pub mod catchup;
pub mod changelog;
pub mod changes;
pub mod check;
pub mod choices;
mod closing;
pub mod conflicts;
pub mod developer;
mod exits;
pub mod extender;
mod files;
pub mod game;
pub mod install;
pub mod keys;
pub mod later;
mod leftovers;
pub mod live;
#[cfg(feature = "lobby-mods")]
pub mod lobby;
mod lookalike;
mod mac;
pub mod manager;
pub mod mistakes;
pub mod mods;
pub mod names;
pub mod newest;
pub mod nexus;
pub mod notes;
pub mod online;
pub mod order;
pub mod pack;
pub mod pages;
pub mod presets;
pub mod rehearse;
pub mod removed;
pub mod report;
pub mod saves;
pub mod scan;
pub mod scenarios;
mod script;
pub mod session;
pub mod settings;
pub mod share;
pub mod snapshots;
pub mod starting;
pub mod suggest;
mod text;
mod unpack;
pub mod updates;
#[cfg(feature = "github")]
pub mod upgrade;

pub type Result<T> = std::result::Result<T, String>;

/// Turns an I/O error into a message that names what was being done.
pub(crate) fn ctx<T>(r: std::io::Result<T>, what: impl std::fmt::Display) -> Result<T> {
    r.map_err(|e| match e.kind() {
        // Each system words this in its own way, some with a hint in `what` that leads astray.
        std::io::ErrorKind::StorageFull => {
            let what = what.to_string();
            let what = what.trim_end_matches(" (is the game running?)");
            format!("{what}, because the disk is full. Make some room on it, then try again.")
        }
        _ => format!("{what}: {e}"),
    })
}

#[test]
fn a_full_disk_is_said_in_plain_words() {
    let full = || Err::<(), _>(std::io::ErrorKind::StorageFull.into());
    let said = ctx(full(), "Could not replace a.dll (is the game running?)").unwrap_err();
    assert_eq!(
        said,
        "Could not replace a.dll, because the disk is full. Make some room on it, then try again."
    );
}

/// Replaces a JSON file in one step, so a crash can't leave half of it.
pub fn write_json(
    path: &std::path::Path,
    json: &serde_json::Value,
    what: impl std::fmt::Display,
) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(json).map_err(|e| e.to_string())?;
    // A new file, so nothing is written through a link left at this name.
    let _ = std::fs::remove_file(&tmp);
    let written = std::fs::File::create_new(&tmp).and_then(|mut file| {
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        // On disk before it takes the old one's place, or a power cut can leave it empty.
        file.sync_all()?;
        drop(file);
        files::writable(path);
        std::fs::rename(&tmp, path)
    });
    ctx(written, what)
}

/// Whether a file is there but isn't what it should be. One that can't be opened right now
/// doesn't count, because it may be fine.
pub(crate) fn is_damaged<T: serde::de::DeserializeOwned>(
    file: &std::path::Path,
    fine: impl FnOnce(&T) -> bool,
) -> bool {
    std::fs::read(file).is_ok_and(|b| !serde_json::from_slice(&b).is_ok_and(|v| fine(&v)))
}

/// Gives a damaged file another name, so the app can make a new one. Returns that name.
pub fn set_aside(file: &std::path::Path) -> Result<String> {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let names = (1..).map(|n| match n {
        1 => format!("{stem}.damaged.json"),
        n => format!("{stem}.damaged-{n}.json"),
    });
    let mut free = names.filter(|n| !file.with_file_name(n).exists());
    let name = free.next().unwrap_or_default();
    ctx(
        std::fs::rename(file, file.with_file_name(&name)),
        "Could not set the damaged file aside",
    )?;
    Ok(name)
}
