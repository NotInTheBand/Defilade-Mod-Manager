//! Finds a Defilade install and manages the mods in it.
//!
//! Everything here is plain file work, so it can be tested without the game or a window.

pub mod changelog;
pub mod check;
pub mod choices;
pub mod conflicts;
pub mod developer;
mod exits;
pub mod extender;
pub mod game;
pub mod install;
pub mod keys;
mod mac;
pub mod manager;
pub mod mistakes;
pub mod mods;
pub mod nexus;
pub mod order;
pub mod presets;
pub mod report;
pub mod saves;
pub mod scan;
mod script;
pub mod session;
pub mod settings;
pub mod share;
mod unpack;
pub mod updates;

pub type Result<T> = std::result::Result<T, String>;

/// Turns an I/O error into a message that names what was being done.
pub(crate) fn ctx<T>(r: std::io::Result<T>, what: impl std::fmt::Display) -> Result<T> {
    r.map_err(|e| format!("{what}: {e}"))
}

/// What a file is called while it is being written.
pub(crate) fn unfinished(to: &std::path::Path) -> std::path::PathBuf {
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".dmm-tmp");
    to.with_file_name(name)
}

/// Writes one file in a single step, so neither a crash nor a power cut leaves half of it.
pub(crate) fn replace(
    to: &std::path::Path,
    fill: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::fs;
    let tmp = unfinished(to);
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    // A new file, so nothing is written through a link left at this name.
    let _ = fs::remove_file(&tmp);
    let written = fs::File::create_new(&tmp).and_then(|mut file| {
        fill(&mut file)?;
        file.sync_all()?;
        drop(file);
        writable(to);
        fs::rename(&tmp, to)
    });
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// Windows doesn't replace a file that is marked read-only. Other systems don't mind.
pub(crate) fn writable(file: &std::path::Path) {
    #[cfg(windows)]
    if let Ok(meta) = std::fs::symlink_metadata(file) {
        let mut permissions = meta.permissions();
        if meta.is_file() && permissions.readonly() {
            #[allow(clippy::permissions_set_readonly_false)] // Only harmful on Unix.
            permissions.set_readonly(false);
            let _ = std::fs::set_permissions(file, permissions);
        }
    }
    #[cfg(not(windows))]
    let _ = file;
}

/// Replaces a JSON file in one step, so a crash can't leave half of it.
pub(crate) fn write_json(
    path: &std::path::Path,
    json: &serde_json::Value,
    what: impl std::fmt::Display,
) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(json).map_err(|e| e.to_string())?;
    let written = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path));
    ctx(written, what)
}
