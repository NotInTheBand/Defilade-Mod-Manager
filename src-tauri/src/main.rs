// No console window behind the app in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use dmm_core::{
    extender::{self, Status},
    game::{Game, APP_ID},
    install,
    mods::{self, Mod},
    Result,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

const EXTENDER_PAGE: &str = "https://www.nexusmods.com/defilade/mods/3";

/// Held for every change, so two clicks can't move the same files at once.
#[derive(Default)]
struct Busy(Mutex<()>);

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    game_dir: Option<PathBuf>,
}

#[derive(Serialize)]
struct View {
    game: Option<Game>,
    extender: Option<Status>,
    mods: Vec<Mod>,
}

fn settings_file(app: &AppHandle) -> Result<PathBuf> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(dir.join("settings.json"))
}

fn find_game(app: &AppHandle) -> Option<Game> {
    settings_file(app)
        .ok()
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
        .and_then(|s| Game::at(&s.game_dir?))
        .or_else(Game::detect)
}

fn game(app: &AppHandle) -> Result<Game> {
    find_game(app).ok_or_else(|| "Choose your Defilade folder first".into())
}

#[tauri::command(async)]
fn load(app: AppHandle) -> View {
    let game = find_game(&app);
    View {
        extender: game.as_ref().map(extender::status),
        mods: game.as_ref().map(mods::list).unwrap_or_default(),
        game,
    }
}

/// Returns false if the person closed the picker.
#[tauri::command(async)]
fn choose_game(app: AppHandle) -> Result<bool> {
    let Some(picked) = app
        .dialog()
        .file()
        .set_title("Choose the Defilade folder")
        .blocking_pick_folder()
    else {
        return Ok(false);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let game = Game::at(&path).ok_or("Defilade isn't in that folder")?;
    let file = settings_file(&app)?;
    let settings = Settings {
        game_dir: Some(game.dir),
    };
    file.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&file, serde_json::to_vec_pretty(&settings)?))
        .map_err(|e| format!("Could not save settings: {e}"))?;
    Ok(true)
}

#[tauri::command(async)]
fn install_mods(app: AppHandle, busy: State<Busy>) -> Result<Vec<String>> {
    let game = game(&app)?;
    let Some(files) = app
        .dialog()
        .file()
        .set_title("Choose mod .zip files")
        .add_filter("Zip files", &["zip"])
        .blocking_pick_files()
    else {
        return Ok(vec![]);
    };
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let (mut done, mut failed) = (vec![], vec![]);
    for f in files {
        let path = f.into_path().map_err(|e| e.to_string())?;
        match install::from_zip(&game, &path) {
            Ok(names) => done.extend(names),
            Err(e) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                failed.push(format!("{name}: {e}"));
            }
        }
    }
    if failed.is_empty() {
        return Ok(done);
    }
    if !done.is_empty() {
        failed.push(format!("Installed: {}", done.join(", ")));
    }
    Err(failed.join("\n"))
}

#[tauri::command(async)]
fn set_enabled(
    app: AppHandle,
    busy: State<Busy>,
    root: usize,
    entry: String,
    active_folder: bool,
    enabled: bool,
) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    mods::set_enabled(&game(&app)?, root, &entry, active_folder, enabled)
}

#[tauri::command(async)]
fn remove(
    app: AppHandle,
    busy: State<Busy>,
    root: usize,
    entry: String,
    active_folder: bool,
) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    mods::remove(&game(&app)?, root, &entry, active_folder).map(|_| ())
}

#[tauri::command(async)]
fn open_mods(app: AppHandle) -> Result<()> {
    let game = game(&app)?;
    let dir = game.mod_roots.first().ok_or("No mod folder found")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Starts the game through Steam, which also applies Proton on Linux.
#[tauri::command(async)]
fn play(app: AppHandle) -> Result<()> {
    app.opener()
        .open_url(format!("steam://rungameid/{APP_ID}"), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn open_extender_page(app: AppHandle) -> Result<()> {
    app.opener()
        .open_url(EXTENDER_PAGE, None::<&str>)
        .map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Busy::default())
        .invoke_handler(tauri::generate_handler![
            load,
            choose_game,
            install_mods,
            set_enabled,
            remove,
            open_mods,
            play,
            open_extender_page
        ])
        .run(tauri::generate_context!())
        .expect("could not start Defilade Mod Manager");
}
