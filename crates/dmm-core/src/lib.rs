//! Finds a Defilade install and manages the mods in it.
//!
//! Everything here is plain file work, so it can be tested without the game or a window.

mod beside;
pub mod changelog;
pub mod check;
pub mod choices;
pub mod conflicts;
pub mod developer;
mod exits;
pub mod extender;
mod files;
pub mod game;
pub mod install;
pub mod keys;
mod mac;
pub mod manager;
pub mod mistakes;
pub mod mods;
pub mod newest;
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
mod text;
mod unpack;
pub mod updates;

pub type Result<T> = std::result::Result<T, String>;

/// Turns an I/O error into a message that names what was being done.
pub(crate) fn ctx<T>(r: std::io::Result<T>, what: impl std::fmt::Display) -> Result<T> {
    r.map_err(|e| format!("{what}: {e}"))
}

/// Replaces a JSON file in one step, so a crash can't leave half of it.
pub fn write_json(
    path: &std::path::Path,
    json: &serde_json::Value,
    what: impl std::fmt::Display,
) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(json).map_err(|e| e.to_string())?;
    let written = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path));
    ctx(written, what)
}
