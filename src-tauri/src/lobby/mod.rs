//! dmm-lobby-mods-not-for-release
//!
//! The window's part of `dmm_core::lobby`, only in development builds.

pub mod back;
mod marks;

pub use marks::*;

use crate::{change_settings, read_settings};
use dmm_core::Result;
use tauri::{plugin::TauriPlugin, AppHandle, Runtime};

/// Puts the switch into the page.
pub fn toggle<R: Runtime>() -> TauriPlugin<R> {
    tauri::plugin::Builder::new("lobby-mods")
        .js_init_script(include_str!("toggle.js").to_string())
        .js_init_script(include_str!("back.js").to_string())
        .build()
}

#[tauri::command(async)]
pub fn multiplayer_mods(app: AppHandle) -> bool {
    read_settings(&app).multiplayer_mods
}

#[tauri::command(async)]
pub fn set_multiplayer_mods(app: AppHandle, on: bool) -> Result<()> {
    change_settings(&app, |s| s.multiplayer_mods = on)
}
