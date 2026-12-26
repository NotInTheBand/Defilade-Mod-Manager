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
mod leaving;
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
pub mod numbers;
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
mod signin;
pub mod snapshots;
pub mod starting;
pub mod suggest;
pub mod tags;
mod text;
mod unpack;
pub mod updates;
#[cfg(feature = "github")]
pub mod upgrade;

pub type Result<T> = std::result::Result<T, String>;

/// Turns an I/O error into a message that names what was being done. Each system words the common
/// ones in its own way, and none of them says what to do.
pub(crate) fn ctx<T>(r: std::io::Result<T>, what: impl std::fmt::Display) -> Result<T> {
    use std::io::ErrorKind;
    r.map_err(|e| {
        // Windows: something has the file, or a part of it, for itself.
        let taken = cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33));
        let why = match e.kind() {
            ErrorKind::StorageFull => "the disk is full. Make some room on it, then try again.",
            ErrorKind::ReadOnlyFilesystem => "nothing can be written to that drive.",
            // Windows also says this about a folder that something is using.
            ErrorKind::PermissionDenied => {
                "the system didn't allow it. Close Defilade and any window that shows its folder, \
                 then try again. If it goes on, a virus scanner may be blocking the manager."
            }
            ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy => IN_USE,
            _ if taken => IN_USE,
            _ => return format!("{what}: {e}"),
        };
        let what = what.to_string();
        // A hint that would only repeat this, or lead astray.
        let what = what.trim_end_matches(" (is the game running?)");
        format!("{what}, because {why}")
    })
}

const IN_USE: &str = "another program is using it. Close Defilade and any window that shows its \
                      folder, then try again.";

#[test]
fn common_errors_are_said_in_plain_words() {
    use std::io::{Error, ErrorKind};
    let say = |e: Error| {
        ctx(
            Err::<(), _>(e),
            "Could not replace a.dll (is the game running?)",
        )
    };
    assert_eq!(
        say(ErrorKind::StorageFull.into()).unwrap_err(),
        "Could not replace a.dll, because the disk is full. Make some room on it, then try again."
    );
    let denied = say(ErrorKind::PermissionDenied.into()).unwrap_err();
    assert!(denied.starts_with("Could not replace a.dll, because the system didn't allow it. "));
    if cfg!(windows) {
        let taken = say(Error::from_raw_os_error(32)).unwrap_err();
        assert!(taken.contains("another program is using it"));
    }
    let other = say(Error::other("odd")).unwrap_err();
    assert_eq!(other, "Could not replace a.dll (is the game running?): odd");
}

/// Replaces a JSON file in one step, so a crash can't leave half of it.
pub fn write_json(
    path: &std::path::Path,
    json: &serde_json::Value,
    what: impl std::fmt::Display,
) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(json).map_err(|e| e.to_string())?;
    let written = files::replace_through(tmp, path, |file| {
        std::io::Write::write_all(file, text.as_bytes())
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
