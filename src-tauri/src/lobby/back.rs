//! dmm-lobby-mods-not-for-release
//!
//! Closing the game and coming back to the same lobby with the host's mods. In two steps, because
//! some mods can only be added while the game is closed. `back.js` shows where the player stands.

use crate::{
    change_presets, config_dir, found_early, game, show_splash, start_with, Busy, PRESETS,
};
use dmm_core::{
    catchup::{self, Back, Seen, Step},
    game::Game,
    mods,
    presets::Presets,
    report::now,
    saves::LeftOut,
    session, Result,
};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager, State, UserAttentionType};

const FILE: &str = "lobby-back.json";

/// The way back to a lobby that the player left, or may leave.
#[derive(Default)]
pub struct Left(Mutex<Ways>);

#[derive(Default)]
struct Ways {
    /// The same as in the file.
    back: Option<Back>,
    read: bool,
    /// The player has the host's list open and is still in the lobby. They may close the game
    /// themselves, as most people would.
    maybe: Option<Back>,
}

impl Left {
    fn ways(&self, app: &AppHandle) -> Result<(MutexGuard<'_, Ways>, PathBuf)> {
        let file = config_dir(app)?.join(FILE);
        let mut ways = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !ways.read {
            ways.read = true;
            ways.back = Back::read(&file);
        }
        Ok((ways, file))
    }
}

impl Ways {
    fn follow(&mut self, from: &str, to: &str, file: &PathBuf) -> Result<()> {
        if let Some(maybe) = &mut self.maybe {
            maybe.follow(from, to);
        }
        let mut back = self.back.clone();
        if let Some(back) = &mut back {
            back.follow(from, to);
        }
        self.keep(back, file)
    }

    fn keep(&mut self, back: Option<Back>, file: &PathBuf) -> Result<()> {
        if self.back != back {
            match &back {
                Some(b) => b.write(file)?,
                None => std::fs::remove_file(file).or_else(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => Ok(()),
                    _ => Err(format!("Could not forget the lobby: {e}")),
                })?,
            }
            self.back = back;
        }
        Ok(())
    }
}

/// So that a preset with another name is still the one to come back with.
pub fn renamed(app: &AppHandle, from: &str, to: &str) -> Result<()> {
    let left = app.state::<Left>();
    let (mut ways, file) = left.ways(app)?;
    ways.follow(from, to, &file)
}

#[derive(serde::Serialize)]
pub struct Where {
    running: bool,
    /// Ids of mods that are here in the lobby's version, but with other files.
    other_files: Vec<String>,
    /// The running game is in a lobby whose match hasn't begun.
    open: bool,
    /// Nobody else is in that lobby.
    alone: bool,
    /// The player opened that lobby.
    own: bool,
    back: Option<Way>,
}

#[derive(serde::Serialize)]
struct Way {
    step: Step,
    /// What the game said about not getting in.
    why: String,
    preset: String,
    /// What the preset turns on. Nothing if the preset is gone.
    mods: Option<Vec<Wanted>>,
    was: String,
    /// The lobby may still be there.
    open: bool,
    own: bool,
    /// Steam updated the game meanwhile.
    updated: bool,
}

#[derive(serde::Serialize)]
struct Wanted {
    id: String,
    name: String,
    version: String,
    mod_id: Option<u32>,
}

fn presets(app: &AppHandle, game: &Game) -> Option<Presets> {
    Presets::read(&config_dir(app).ok()?.join(PRESETS), &mods::list(game)).ok()
}

/// `preset`: made from the list of the lobby's host, while the player looks at what it needs.
#[tauri::command(async)]
pub fn lobby_here(app: AppHandle, left: State<Left>, preset: String) -> Result<Where> {
    let game = game(&app)?;
    let seen = Seen::of(&game);
    let (mut ways, file) = left.ways(&app)?;
    let running = seen.running || seen.guarded;
    let lobby = seen.here.as_ref().filter(|p| running && !p.begun);
    let lobby = lobby.map(|p| (p.people == 1, p.own, p.clone()));
    if running {
        // Also once they have left it, or its match has begun.
        ways.maybe = lobby
            .as_ref()
            .filter(|_| !preset.is_empty())
            .map(|(.., p)| Back::new(p, &preset, game.steam_build(), now()));
    } else if let Some(back) = ways.maybe.take() {
        ways.keep(Some(back), &file)?;
    }
    let mut way = None;
    if let Some(mut back) = ways.back.clone() {
        way = back.look(&seen, now()).map(|step| {
            let known = presets(&app, &game).filter(|_| step != Step::Arrived);
            let mods = known.as_ref().and_then(|p| p.items(&back.preset));
            let was = known.as_ref().and_then(|p| p.items(&back.was));
            let wanted = |i: dmm_core::share::Item| Wanted {
                id: i.id,
                name: i.name,
                version: i.version,
                mod_id: i.mod_id,
            };
            Way {
                step,
                why: seen.came.as_ref().map_or(String::new(), |c| c.1.clone()),
                preset: back.preset.clone(),
                mods: mods.map(|m| m.into_iter().map(wanted).collect()),
                was: was.map_or(String::new(), |_| back.was.clone()),
                open: back.open(),
                own: back.own,
                updated: back.updated(&game),
            }
        });
        // The way back still works from memory if the disk is full.
        let _ = ways.keep(way.is_some().then_some(back), &file);
    }
    Ok(Where {
        running: seen.running,
        other_files: if running {
            catchup::other_files(&game)
        } else {
            vec![]
        },
        open: lobby.is_some(),
        alone: lobby.as_ref().is_some_and(|l| l.0),
        own: lobby.as_ref().is_some_and(|l| l.1),
        back: way,
    })
}

/// The list that the player asked for in the game, unless it is the one with the number `seen`,
/// and whether it was open here before.
#[tauri::command(async)]
pub fn lobby_wanted(app: AppHandle, seen: u64) -> Result<Option<(u64, String, bool)>> {
    Ok(catchup::wanted(&game(&app)?).filter(|w| w.0 != seen))
}

/// The window shows that list now. It never comes to the front by itself, because the player may
/// be typing in the game, so it only asks for attention in the taskbar.
#[tauri::command(async)]
pub fn lobby_opened(app: AppHandle, number: u64) -> Result<()> {
    catchup::opened(&game(&app)?, number);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.request_user_attention(Some(UserAttentionType::Informational));
    }
    Ok(())
}

/// Not under the lock, because it takes several seconds and changes no files that anything else
/// here does. The window keeps the player from doing something else meanwhile.
#[tauri::command(async)]
pub fn lobby_leave(app: AppHandle, left: State<Left>, preset: String) -> Result<()> {
    let game = game(&app)?;
    catchup::leave(&game, |place| {
        let (mut ways, file) = left.ways(&app)?;
        ways.maybe = None;
        let back = Back::new(place, &preset, game.steam_build(), now());
        if ways.keep(Some(back.clone()), &file).is_err() {
            ways.back = Some(back);
        }
        Ok(())
    })
}

/// Switches to the preset made from the host's list, and starts the game into the lobby. If the
/// game is running already, Steam only tells it where to go.
#[tauri::command(async)]
pub fn lobby_return(
    app: AppHandle,
    busy: State<Busy>,
    left: State<Left>,
    copy: bool,
) -> Result<LeftOut> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let (mut ways, file) = left.ways(&app)?;
    let mut back = ways.back.clone().ok_or("There is no lobby to go back to")?;
    let game = game(&app)?;
    let link = back.open().then(|| back.link()).transpose()?;
    if session::active(&game) {
        let link = link.ok_or("Defilade is already running or starting")?;
        back.send(&game, now());
        crate::open_link(link)?;
        ways.keep(Some(back), &file)?;
        return Ok(LeftOut::default());
    }
    if presets(&app, &game).is_some_and(|p| p.items(&back.preset).is_some()) {
        let mut was = None;
        change_presets(&app, &game, |p, _| {
            was = p.step_aside(&back.preset, &game)?;
            Ok(())
        })?;
        if let Some(was) = was.filter(|_| back.was.is_empty()) {
            back.was = was;
            // Before the start, which can fail.
            ways.keep(Some(back.clone()), &file)?;
        }
    }
    let dir = config_dir(&app)?;
    let early = found_early(&app);
    let there = link.is_some();
    let left_out = start_with(&dir, &game, early, None, false, link, copy)?;
    // Only now, because the helper that reads this was just put in place.
    back.send(&game, now());
    if !there {
        back.gone();
    }
    let _ = ways.keep(Some(back), &file);
    show_splash(&app, game);
    Ok(left_out)
}

/// The player doesn't want to go back any more.
#[tauri::command(async)]
pub fn lobby_forget(app: AppHandle, left: State<Left>) -> Result<()> {
    let (mut ways, file) = left.ways(&app)?;
    ways.maybe = None;
    ways.keep(None, &file)
}
