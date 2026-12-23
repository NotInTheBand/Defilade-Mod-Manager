//! dmm-lobby-mods-not-for-release
//!
//! Closing the game and coming back to the same lobby with the host's mods. In two steps, because
//! some mods can only be added while the game is closed.

use crate::{change_presets, config_dir, found_early, game, show_splash, start_game, Busy};
use dmm_core::{
    catchup::{self, Place},
    saves::LeftOut,
    session, Result,
};
use std::sync::Mutex;
use tauri::{AppHandle, State};

/// The lobby the player left to come back to.
#[derive(Default)]
pub struct Left(Mutex<Option<Place>>);

#[derive(serde::Serialize)]
pub struct Where {
    /// The running game is in a lobby whose match hasn't begun.
    open: bool,
    /// The game is closed, and there is a lobby to go back to.
    left: bool,
}

#[tauri::command(async)]
pub fn lobby_here(app: AppHandle, left: State<Left>) -> Result<Where> {
    let game = game(&app)?;
    let active = session::active(&game);
    Ok(Where {
        open: active && catchup::here(&game).is_some(),
        left: !active && left.0.lock().unwrap_or_else(|e| e.into_inner()).is_some(),
    })
}

/// Not under the lock, because it takes several seconds and changes no files that anything else
/// here does. The window keeps the player from doing something else meanwhile.
#[tauri::command(async)]
pub fn lobby_leave(app: AppHandle, left: State<Left>) -> Result<()> {
    let place = catchup::leave(&game(&app)?)?;
    *left.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(place);
    Ok(())
}

/// Switches to the preset made from the host's list, and starts the game into the lobby.
#[tauri::command(async)]
pub fn lobby_return(
    app: AppHandle,
    busy: State<Busy>,
    left: State<Left>,
    preset: String,
) -> Result<LeftOut> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let mut left = left.0.lock().unwrap_or_else(|e| e.into_inner());
    let place = left.ok_or("There is no lobby to go back to")?;
    let game = game(&app)?;
    if session::active(&game) {
        return Err("Defilade is already running or starting".into());
    }
    change_presets(&app, &game, |p, _| p.switch(&preset, &game))?;
    let dir = config_dir(&app)?;
    let early = found_early(&app);
    let left_out = start_game(&dir, &game, early, None, false, Some(place.link()))?;
    *left = None;
    show_splash(&app, game);
    Ok(left_out)
}
