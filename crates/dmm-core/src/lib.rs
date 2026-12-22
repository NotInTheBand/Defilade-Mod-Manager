//! Finds a Defilade install and manages the mods in it.
//!
//! Everything here is plain file work, so it can be tested without the game or a window.

pub mod extender;
pub mod game;
pub mod install;
pub mod mods;
pub mod session;
mod unpack;
pub mod updates;

pub type Result<T> = std::result::Result<T, String>;

/// Turns an I/O error into a message that names what was being done.
pub(crate) fn ctx<T>(r: std::io::Result<T>, what: impl std::fmt::Display) -> Result<T> {
    r.map_err(|e| format!("{what}: {e}"))
}
