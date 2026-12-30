// No console window behind the app in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod command;
#[cfg(feature = "lobby-mods")]
mod lobby;
mod mcp;
#[cfg(feature = "music")]
mod music;
mod once;
mod splash;

#[cfg(feature = "github")]
use dmm_core::upgrade;
use dmm_core::{
    altered::Added,
    changelog,
    check::{self, Finding, Trusted},
    choices,
    conflicts::{self, Changes, Handle, Report},
    developer::{self, Config, Linkable, Log, Position},
    extender::{self, Status},
    game::{Game, APP_ID},
    inspector, install, keys,
    later::Slow,
    live, manager, mistakes,
    mods::{self, Mod},
    names::{self, Affected, Hits, Reference, Show},
    nexus::{self, Source, Trouble},
    notes,
    numbers::{self, Against, Reading, Told, When},
    online,
    order::{self, Key},
    pack::{self, Packed},
    pages,
    presets::{self, KeptList, Presets},
    removed::{self, Place, Removed},
    report::{self, LastGame},
    saves::{self, Saves},
    scan::{self, Candidate, Download, InDownloads, Scan, Wanted},
    scenarios::{self, Scenario, Seen, Which, Wish},
    session::{self, News},
    settings::{self, BattleProcess, Setting, SoloBattles, Switch},
    share::{self, Shared},
    snapshots::{self, Ask, Snapshot},
    tags,
    updates::{self, Check},
    Result,
};
use serde::{Deserialize, Serialize};
use std::collections::{hash_map::DefaultHasher, BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
#[cfg(feature = "github")]
use tauri::Emitter;
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// `defilade-mod-manager --guard <game folder> [<list of accepted warnings> [-]]` runs `session::guard` instead of the app.
const GUARD: &str = "--guard";
/// Tells the guard that what `Slow` found comes through its standard input. Not as a file, which
/// a mod could change.
const FROM_INPUT: &str = "-";
/// What the Windows uninstaller runs first (`installer.nsh`). It ends with 0 if the game is as
/// Steam installed it, with `STILL_OPEN` if it is running with mods.
const PUT_BACK: &str = "--put-back";
const STILL_OPEN: i32 = 2;
/// What the installer runs last: a new guard for a game that is open with mods, or tidying up.
const LOOK_AFTER: &str = "--look-after";
/// How old that may get, in seconds, before the window looks again.
const SLOW_AGE: u64 = 600;
const MAX_INPUT: u64 = 4 * 1024 * 1024;
const EXTENDER_PAGE: &str = "https://www.nexusmods.com/defilade/mods/3?tab=files";
const MODS_PAGE: &str = "https://www.nexusmods.com/defilade";
const SEARCH_PAGE: &str = "https://www.nexusmods.com/games/defilade/mods";
/// The invite must never expire, because copies of the app keep it for good.
const DISCORD: &str = "https://discord.gg/24GhreBjgg";
/// As in `tauri.conf.json`. A test compares the two.
const IDENTIFIER: &str = "io.github.notintheband.defilade-mod-manager";
const SETTINGS: &str = "settings.json";
const PRESETS: &str = "presets.json";
/// What was changed to end clashes, for undoing it.
const CLASHES: &str = "clashes.json";
const DEVELOPER: &str = "developer.json";
const GODOT_PAGE: &str = "https://godotengine.org/download/archive/4.7.1-stable/";
/// The folder with the lists of names in the game.
const NAMES: &str = "names";
const NUMBERS: &str = "numbers";
const TRUSTED: &str = "trusted.json";
const REOPENED: &str =
    "Close Defilade first. That only works during a game if this window was open when it started.";
/// Set this to test without touching the person's own settings and presets.
const CONFIG_DIR: &str = "DMM_CONFIG_DIR";

/// The guard that this window started, until it ends.
static GUARD_LINK: Mutex<Option<GuardLink>> = Mutex::new(None);

/// While a game runs, mods can change every file. So what the player does here then goes to the
/// guard through its standard input, and what they accepted before is kept in memory.
struct GuardLink {
    news: Sender<News>,
    ended: Arc<AtomicBool>,
    trusted: Trusted,
}

/// Does something with the guard's link, if there is one. A window that was opened during the
/// game has none.
fn with_guard<T>(action: impl FnOnce(&mut GuardLink) -> T) -> Option<T> {
    let mut link = GUARD_LINK.lock().unwrap_or_else(|e| e.into_inner());
    if link
        .as_ref()
        .is_some_and(|l| l.ended.load(Ordering::Relaxed))
    {
        *link = None;
    }
    link.as_mut().map(action)
}

/// What the player accepted. During a game not from the file, which a mod could have changed.
fn read_trusted(app: &AppHandle) -> Result<Trusted> {
    let known = with_guard(|link| link.trusted.clone());
    let file = config_dir(app)?.join(TRUSTED);
    Ok(known.unwrap_or_else(|| Trusted::read(&file)))
}

/// Adds to it. While the game runs, only the guard writes the file.
fn accept(app: &AppHandle, more: Trusted, running: bool) -> Result<()> {
    let told = with_guard(|link| {
        link.trusted.extend(more.clone());
        link.news.send(News::Accepted(more.clone())).is_ok()
    });
    if running {
        return match told {
            Some(true) => Ok(()),
            _ => Err(REOPENED.into()),
        };
    }
    let file = config_dir(app)?.join(TRUSTED);
    let mut trusted = Trusted::read(&file);
    trusted.extend(more);
    trusted.write(&file)
}

/// Takes a removed mod out of it. Never while the game runs.
fn forget_trusted(app: &AppHandle, id: &str) -> Result<()> {
    with_guard(|link| link.trusted.forget(id));
    let file = config_dir(app)?.join(TRUSTED);
    let mut trusted = Trusted::read(&file);
    if trusted.forget(id) {
        trusted.write(&file)?;
    }
    Ok(())
}

/// Held for every change, so two clicks can't move the same files at once.
#[derive(Default)]
struct Busy(Mutex<()>);

/// The list of the game's names, once someone has searched it.
#[derive(Default)]
struct Names(Mutex<Reference>);

/// What was set to start by itself, from before Play is pressed. Reading it takes too long to
/// begin only then.
#[derive(Default)]
struct Early {
    last: Mutex<Option<Slow>>,
    looking: AtomicBool,
}

/// Looks again now and then while no game runs, without anything waiting for it.
fn look_early(app: &AppHandle) {
    let early = app.state::<Early>();
    let last = early.last.lock().unwrap_or_else(|e| e.into_inner());
    let recent = last.as_ref().is_some_and(|e| !e.is_older_than(SLOW_AGE));
    if recent || early.looking.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let early = app.state::<Early>();
        let found = Slow::look();
        *early.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
        early.looking.store(false, Ordering::Relaxed);
    });
}

/// What Nexus Mods said about the mods, and when.
type Answers = (Vec<nexus::Found>, u64);

/// What the mod inspector in the game was told last, and what Nexus Mods said last about the mods.
#[derive(Default)]
struct Inspector {
    told: Mutex<Option<u64>>,
    asked: Mutex<Option<Arc<Answers>>>,
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_secs())
}

/// Tells the mod inspector in the game what the manager knows, without anything waiting for it. Only
/// if there is something new, because it reads the files of all mods.
fn tell_inspector(app: &AppHandle, game: &Game) {
    if !inspector::is_there(game) {
        return;
    }
    let (app, game) = (app.clone(), game.clone());
    std::thread::spawn(move || {
        let state = app.state::<Inspector>();
        // Held to the end, so that what is older is never written later.
        let mut told = state.told.lock().unwrap_or_else(|e| e.into_inner());
        let trusted = read_trusted(&app).unwrap_or_default();
        let asked = state
            .asked
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let of_mods = serde_json::to_string(&(mods::list(&game), &trusted)).unwrap_or_default();
        let mut like = DefaultHasher::new();
        (of_mods, asked.as_ref().map(|a| a.1)).hash(&mut like);
        let like = like.finish();
        if *told != Some(like) || !inspector::is_told(&game) {
            let nexus = asked.as_ref().map(|a| inspector::Asked {
                found: &a.0,
                at: a.1,
            });
            // Mods can hold any text, so a slip in reading one only means that the page knows less.
            let tell = || inspector::tell(&game, &trusted, nexus, now());
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(tell));
            *told = matches!(done, Ok(Ok(()))).then_some(like);
        }
    });
}

/// How the update went that this start belongs to, until the window has been told.
#[cfg(feature = "github")]
#[derive(Default)]
struct Arrived(Mutex<Option<upgrade::Outcome>>);

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    game_dir: Option<PathBuf>,
    /// Look for updates without being asked.
    check_updates: bool,
    /// Show a picture until the game opens.
    splash: bool,
    /// Where mods were last added from.
    add_from: Option<PathBuf>,
    /// Read the game's numbers with every game that Play starts.
    numbers: bool,
    /// The program that edits scenarios without the game, once the player showed where it is.
    world_editor: Option<PathBuf>,
    /// Mods the person keeps although Nexus Mods took them down, as `kept_name` writes them.
    kept: Vec<String>,
    /// "Allow Multiplayer Mods". Experimental, and on unless the player turns it off. 0.6.2 had it off at first
    /// and saved that as `multiplayer_mods` with any other option, so that name says nothing about a choice.
    #[cfg(feature = "lobby-mods")]
    #[serde(rename = "modded_lobbies")]
    multiplayer_mods: bool,
    /// Ids of mods that others in a lobby don't hear of. Can only be chosen in test versions.
    #[cfg(feature = "lobby-mods")]
    private_mods: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_dir: None,
            check_updates: true,
            splash: true,
            add_from: None,
            numbers: false,
            world_editor: None,
            kept: vec![],
            #[cfg(feature = "lobby-mods")]
            multiplayer_mods: true,
            #[cfg(feature = "lobby-mods")]
            private_mods: vec![],
        }
    }
}

impl Settings {
    /// For a file that can't be read or understood. The person may have turned the update checks
    /// off, so don't go online. The same goes for modded lobbies.
    fn unknown() -> Self {
        Settings {
            check_updates: false,
            #[cfg(feature = "lobby-mods")]
            multiplayer_mods: false,
            ..Settings::default()
        }
    }
}

#[derive(Serialize)]
struct View {
    /// This app's own version.
    version: &'static str,
    check_updates: bool,
    splash: bool,
    kept: Vec<String>,
    game: Option<Game>,
    /// Where the game was when the player chose its folder, if it is nowhere now.
    game_was: Option<PathBuf>,
    extender: Option<Status>,
    extender_version: Option<String>,
    /// In load order.
    mods: Vec<Mod>,
    problem: Option<String>,
    /// Our own files that can't be read any more, by what is in them.
    damaged: Vec<&'static str>,
    /// The game is open, so mods can't be changed now.
    running: bool,
    /// Mods can be loaded into the game that is running.
    live: bool,
    /// Mods can be added now, also into the game that is running.
    adding: bool,
    /// Why the game that is running can't load mods, such as after an update.
    live_problem: Option<String>,
    /// Why that has to wait right now, such as until a battle is over.
    live_busy: Option<String>,
    /// Ids of the mods that run, as they were started, and of those with a part that waits for the
    /// next start.
    order: Vec<String>,
    partly: Vec<String>,
    /// Names of mods that were taken out and left something behind.
    remains: Vec<String>,
    strays: Vec<String>,
    /// Ids of the mods that are on and couldn't start in the running game, with the reason.
    failed: BTreeMap<String, String>,
    /// A game with mods is starting, running or being cleaned up after.
    guarded: bool,
    /// The last game with mods.
    report: Option<LastGame>,
    /// DefiladeSE's own switches that are on.
    switches: Vec<Switch>,
    /// Where solo battles run. Nothing before DefiladeSE 1.3.0, which has a switch for it.
    solo: Option<SoloBattles>,
    presets: Option<presets::View>,
    /// Only while developer mode is on.
    developer: Option<Developer>,
}

#[derive(Serialize)]
struct Developer {
    reload: bool,
    find_mistakes: bool,
    /// Ids of the mods being worked on.
    mods: Vec<String>,
    godot: Option<PathBuf>,
    /// The real folders of linked mods.
    links: Vec<Link>,
}

#[derive(Serialize)]
struct Link {
    #[serde(flatten)]
    key: Key,
    folder: PathBuf,
}

fn config_dir(app: &AppHandle) -> Result<PathBuf> {
    match std::env::var_os(CONFIG_DIR) {
        Some(dir) => Ok(dir.into()),
        None => app.path().app_config_dir().map_err(|e| e.to_string()),
    }
}

/// The same folder, for when there is no window.
fn config_dir_without_app() -> Result<PathBuf> {
    match std::env::var_os(CONFIG_DIR) {
        Some(dir) => Ok(dir.into()),
        None => dirs::config_dir()
            .map(|d| d.join(IDENTIFIER))
            .ok_or_else(|| "Could not find the settings".into()),
    }
}

fn settings_file(app: &AppHandle) -> Result<PathBuf> {
    Ok(config_dir(app)?.join(SETTINGS))
}

fn read_settings(app: &AppHandle) -> Settings {
    config_dir(app).map_or_else(|_| Settings::default(), |dir| read_settings_in(&dir))
}

fn read_settings_in(dir: &Path) -> Settings {
    saved_settings(&dir.join(SETTINGS)).unwrap_or_else(|_| Settings::unknown())
}

/// An error if the file is there but can't be opened, such as while another program holds it.
fn saved_settings(file: &Path) -> std::io::Result<Settings> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_else(|_| Settings::unknown())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e),
    }
}

fn change_settings(app: &AppHandle, action: impl FnOnce(&mut Settings)) -> Result<()> {
    change_settings_in(&settings_file(app)?, action)
}

fn change_settings_in(file: &Path, action: impl FnOnce(&mut Settings)) -> Result<()> {
    // Commands run beside each other, and one may not undo what another just saved.
    static CHANGING: Mutex<()> = Mutex::new(());
    let _guard = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    let what = "Could not save settings";
    // Writing over what can't be read now would lose it.
    let mut settings = saved_settings(file).map_err(|e| format!("{what}: {e}"))?;
    action(&mut settings);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{what}: {e}"))?;
    }
    let json = serde_json::to_value(&settings).map_err(|e| e.to_string())?;
    dmm_core::write_json(file, &json, what)
}

fn find_game(app: &AppHandle) -> Option<Game> {
    find_game_with(&read_settings(app))
}

fn find_game_with(settings: &Settings) -> Option<Game> {
    let chosen = settings.game_dir.as_ref();
    chosen.and_then(|dir| Game::at(dir)).or_else(Game::detect)
}

fn game(app: &AppHandle) -> Result<Game> {
    find_game(app).ok_or_else(|| "Choose your Defilade folder first".into())
}

#[tauri::command(async)]
fn load(app: AppHandle, busy: State<Busy>) -> View {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = find_game(&app);
    let mut problems = Vec::new();
    if let Some(g) = &game {
        problems.extend(
            session::tidy(g, || match with_guard(|_| ()) {
                // It is still at work and marks the game again by itself. Another one would
                // know nothing from before the game.
                Some(()) => Ok(()),
                None => spawn_guard(&config_dir(&app)?, g, found_early(&app)),
            })
            .err(),
        );
    }
    let running = game
        .as_ref()
        .is_some_and(|g| session::game_running(g.build));
    let guarded = game.as_ref().is_some_and(session::guarded);
    if let (Some(g), Ok(dir), false) = (&game, config_dir(&app), running || guarded) {
        // Only extra information, so a failure isn't worth a message.
        let _ = names::collect(g, &dir.join(NAMES));
        let _ = numbers::collect(g, &dir.join(NUMBERS));
        look_early(&app);
    }
    #[cfg(feature = "lobby-mods")]
    if let Some(g) = game.as_ref().filter(|_| running && guarded) {
        // Only a more exact list, so a failure isn't worth a message.
        let _ = dmm_core::lobby::refresh(g);
    }
    if let Some(g) = game.as_ref().filter(|_| running || guarded) {
        tell_inspector(&app, g);
    }
    let helper = running && guarded && game.as_ref().is_some_and(live::is_there);
    let live_now = game.as_ref().filter(|_| helper).map(live::state);
    let live_now = live_now.unwrap_or_default();
    let mods = game.as_ref().map(mods::list).unwrap_or_default();
    let damaged = damaged(&app);
    let usable = game.as_ref().filter(|_| !damaged.contains(&"presets"));
    let presets = match usable.map(|g| view_presets(&app, g, &mods)) {
        Some(Ok(view)) => Some(view),
        Some(Err(e)) => {
            problems.push(e);
            None
        }
        None => None,
    };
    let settings = read_settings(&app);
    View {
        developer: game.as_ref().and_then(|g| view_developer(&app, g, &mods)),
        version: env!("CARGO_PKG_VERSION"),
        check_updates: settings.check_updates,
        splash: settings.splash,
        kept: settings.kept,
        game_was: settings.game_dir.filter(|_| game.is_none()),
        extender: game.as_ref().map(extender::status),
        extender_version: game.as_ref().and_then(extender::version),
        running,
        live: helper,
        adding: !running || (helper && live_now.problem.is_none() && with_guard(|_| ()).is_some()),
        live_problem: live_now.problem,
        live_busy: live_now.busy,
        order: live_now.order,
        partly: live_now.partly,
        remains: live_now.remains,
        strays: live_now.strays,
        failed: live_now.failed,
        guarded,
        report: game.as_ref().and_then(|g| report::last(g, &mods)),
        switches: game.as_ref().map(settings::switches).unwrap_or_default(),
        solo: (game.as_ref()).and_then(|g| settings::solo_battles(g, &mods)),
        problem: (!problems.is_empty()).then(|| problems.join("\n")),
        damaged,
        mods,
        presets,
        game,
    }
}

fn damaged(app: &AppHandle) -> Vec<&'static str> {
    let Ok(dir) = config_dir(app) else {
        return vec![];
    };
    let presets = Presets::is_damaged(&dir.join(PRESETS)).then_some("presets");
    let clashes = choices::is_damaged(&dir.join(CLASHES)).then_some("clash choices");
    presets.into_iter().chain(clashes).collect()
}

/// Puts damaged files of ours aside, so that new ones can be made. Returns their new names.
#[tauri::command(async)]
fn start_over(app: AppHandle, busy: State<Busy>) -> Result<Vec<String>> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let dir = config_dir(&app)?;
    let file = |what: &str| match what {
        "presets" => dir.join(PRESETS),
        _ => dir.join(CLASHES),
    };
    let files = damaged(&app).into_iter().map(file);
    files.map(|f| dmm_core::set_aside(&f)).collect()
}

/// The first time there are mods, they become the first preset.
fn view_presets(app: &AppHandle, game: &Game, mods: &[Mod]) -> Result<presets::View> {
    let file = config_dir(app)?.join(PRESETS);
    let mut presets = Presets::read(&file, mods)?;
    if !file.exists() && mods.iter().any(|m| m.problem.is_none()) {
        presets.write(&file, game)?;
    }
    let mut view = presets.view(mods);
    view.edited |= presets.settings_changed(mods, game);
    Ok(view)
}

fn developer_file(app: &AppHandle) -> Result<PathBuf> {
    Ok(config_dir(app)?.join(DEVELOPER))
}

fn view_developer(app: &AppHandle, game: &Game, mods: &[Mod]) -> Option<Developer> {
    let config = Config::read(&developer_file(app).ok()?);
    let link = |m: &Mod| {
        let folder = developer::linked_to(&mods::path_of(game, m))?;
        Some(Link {
            key: Key::of(m),
            folder,
        })
    };
    config.on.then(|| Developer {
        reload: config.reload,
        find_mistakes: config.find_mistakes,
        mods: config.mods,
        godot: config.godot,
        links: mods.iter().filter_map(link).collect(),
    })
}

#[tauri::command(async)]
fn check_extender(app: AppHandle) -> Result<Check> {
    updates::check(&game(&app)?, env!("CARGO_PKG_VERSION"))
}

/// Author, version, update and any trouble of each mod whose Nexus Mods page is known.
#[tauri::command(async)]
fn check_mods(app: AppHandle) -> Result<Vec<nexus::Found>> {
    let game = game(&app)?;
    let found = nexus::check(&game, env!("CARGO_PKG_VERSION"))?;
    let state = app.state::<Inspector>();
    *state.asked.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new((found.clone(), now())));
    // For a game that is open already.
    tell_inspector(&app, &game);
    Ok(found)
}

/// Hides the warning that Nexus Mods took this file down. Another file, or another reason,
/// gives a new one.
#[tauri::command(async)]
fn keep_mod(app: AppHandle, busy: State<Busy>, key: Key, trouble: Trouble) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let source = find_mod(&game(&app)?, &key)?.source;
    let source = source.ok_or("This mod's Nexus Mods page isn't known")?;
    let name = kept_name(&source, trouble)?;
    change_settings(&app, |s| {
        if !s.kept.contains(&name) {
            s.kept.push(name);
        }
    })
}

/// Such as "168/11931356/staff". The window writes it the same way.
fn kept_name(source: &Source, trouble: Trouble) -> Result<String> {
    let trouble = serde_json::to_value(trouble).map_err(|e| e.to_string())?;
    let trouble = trouble.as_str().unwrap_or_default();
    Ok(format!("{}/{}/{trouble}", source.mod_id, source.size))
}

/// Whether a newer version of this app is out.
#[tauri::command(async)]
fn check_manager() -> Result<manager::Answer> {
    manager::check(env!("CARGO_PKG_VERSION"))
}

/// Replaces this app with the newest release on GitHub and starts that. Only the Update button
/// calls this.
#[cfg(feature = "github")]
#[tauri::command(async)]
fn update_manager(app: AppHandle, busy: State<Busy>) -> Result<()> {
    // What cleans up after a game with mods is this program too, so it can't be replaced then.
    let idle = || match find_game(&app).is_some_and(|g| session::active(&g)) {
        true => Err("Close Defilade first, then update"),
        false => Ok(()),
    };
    idle()?;
    let place = upgrade::Place::find().ok_or("This copy of the manager can't update itself")?;
    let mut shown = 0;
    let download = upgrade::download(&place, env!("CARGO_PKG_VERSION"), |got, size| {
        let percent = got * 100 / size.max(1);
        if percent != shown {
            shown = percent;
            let _ = app.emit("update-progress", percent);
        }
    })?;
    // Held until this closes, so no game starts and no mod is half moved.
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    idle()?;
    download.hand_over(std::process::id())?;
    app.exit(0);
    Ok(())
}

#[cfg(feature = "github")]
fn updating() -> bool {
    upgrade::Place::find().is_some_and(|place| upgrade::under_way(&place))
}

/// Somebody opened the manager while it is being replaced. The new version comes up by itself, and
/// an old one beside it would be in the way. If it takes too long, any window is better than none.
#[cfg(feature = "github")]
fn wait_for_update() {
    let begun = std::time::Instant::now();
    while updating() && begun.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Whether this start follows an update, and how that went. Answers once.
#[cfg(feature = "github")]
#[tauri::command(async)]
fn update_outcome(arrived: State<Arrived>) -> Option<upgrade::Outcome> {
    let outcome = arrived.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    // The window asks for this after it has drawn everything, so the new version works.
    if let Some(outcome) = &outcome {
        outcome.confirm();
    }
    // The helper needs a moment to end before its files can go.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(3));
        if let Some(place) = upgrade::Place::find() {
            upgrade::clean(&place);
        }
    });
    outcome
}

#[tauri::command(async)]
fn set_check_updates(app: AppHandle, on: bool) -> Result<()> {
    change_settings(&app, |s| s.check_updates = on)
}

#[tauri::command(async)]
fn set_splash(app: AppHandle, on: bool) -> Result<()> {
    change_settings(&app, |s| s.splash = on)
}

/// Whether Play also reads the game's numbers.
#[tauri::command(async)]
fn set_numbers(app: AppHandle, on: bool) -> Result<()> {
    change_settings(&app, |s| s.numbers = on)
}

#[tauri::command]
fn changelog() -> Vec<changelog::Entry> {
    changelog::entries()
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
    let game = Game::near(&path).ok_or("Defilade isn't in that folder. To see where it is, right-click it in Steam, then choose Manage and Browse local files.")?;
    change_settings(&app, |s| s.game_dir = Some(game.dir))?;
    Ok(true)
}

/// Files or a folder to look for mods in. Empty if the person closed the picker.
#[tauri::command(async)]
fn choose_mods(app: AppHandle, folder: bool) -> Result<Vec<PathBuf>> {
    let mut picker = app.dialog().file();
    let last = read_settings(&app).add_from.filter(|d| d.is_dir());
    if let Some(dir) = last.or_else(dirs::download_dir) {
        picker = picker.set_directory(dir);
    }
    let picked = if folder {
        let picker = picker.set_title("Choose a folder with mods in it");
        picker.blocking_pick_folder().map(|f| vec![f])
    } else {
        let picker = picker.set_title("Choose mod files");
        let picker = picker.add_filter("Mod archives", &["zip", "7z", "rar"]);
        picker.blocking_pick_files()
    };
    let paths = picked.into_iter().flatten().map(|f| f.into_path());
    let paths: Vec<_> = paths
        .map(|p| p.map_err(|e| e.to_string()))
        .collect::<Result<_>>()?;
    let from = paths.first().and_then(|p| match folder {
        true => Some(p.as_path()),
        false => p.parent(),
    });
    if let Some(from) = from {
        // Only saves a few clicks next time, so a failure isn't worth a message.
        let _ = change_settings(&app, |s| s.add_from = Some(from.into()));
    }
    Ok(paths)
}

/// Looks for mods in files and folders. Installs nothing.
#[tauri::command(async)]
fn scan_mods(app: AppHandle, busy: State<Busy>, paths: Vec<PathBuf>) -> Result<Scan> {
    let trusted = read_trusted(&app)?;
    change_or_add(&app, &busy, |game, _| {
        let mut scan = scan::scan(game, &paths)?;
        for m in &mut scan.mods {
            m.trusted = is_trusted(m, &trusted);
        }
        Ok(scan)
    })
}

/// Only for an update. Someone else's mod could use the same id.
/// Also asked again if it now reaches another server, program or folder.
fn is_trusted(m: &Candidate, trusted: &Trusted) -> bool {
    let further = m
        .changes
        .as_ref()
        .is_some_and(|c| !c.new_details.is_empty());
    m.installed.is_some() && !further && trusted.covers_update(&m.id, &m.findings)
}

/// Mods that wait in the downloads folder. Installs nothing.
#[tauri::command(async)]
fn new_downloads(app: AppHandle, busy: State<Busy>) -> Result<Vec<Download>> {
    let trusted = read_trusted(&app)?;
    let Some(dir) = downloads_folder() else {
        return Ok(vec![]);
    };
    change_or_add(&app, &busy, |game, running| {
        let mut found = scan::downloads(game, &dir);
        // The game may be using an installed copy that is on.
        let mods = if running { mods::list(game) } else { vec![] };
        let used =
            |id: &str| (mods.iter()).any(|m| m.active_folder && m.id.eq_ignore_ascii_case(id));
        found.retain(|d| !used(&d.found.id));
        for d in &mut found {
            d.found.trusted = is_trusted(&d.found, &trusted);
        }
        Ok(found)
    })
}

/// Which mods of a list wait in the downloads folder. Installs nothing. `seen` is the mark of the
/// answer before, so that nothing is looked at twice.
#[tauri::command(async)]
fn listed_downloads(
    app: AppHandle,
    busy: State<Busy>,
    wanted: Vec<Wanted>,
    seen: String,
) -> Result<InDownloads> {
    let mut dirs: Vec<PathBuf> = downloads_folder().into_iter().collect();
    // Where the person last took mods from. Their browser may save there.
    let last = read_settings(&app).add_from;
    dirs.extend(last.filter(|d| d.is_dir() && !dirs.contains(d)));
    change_or_add(&app, &busy, |game, _| {
        // What is beside the installed mods is no download, such as those that were removed.
        let ours = |d: &PathBuf| {
            let mut places = game.mod_roots.iter().filter_map(|r| r.parent());
            places.any(|p| d.starts_with(p))
        };
        dirs.retain(|d| !ours(d));
        Ok(scan::arrived(game, &dirs, &wanted, &seen))
    })
}

/// Some Linux systems don't say where it is.
fn downloads_folder() -> Option<PathBuf> {
    let usual = || dirs::home_dir().map(|home| home.join("Downloads"));
    dirs::download_dir().or_else(|| usual().filter(|d| d.is_dir()))
}

/// Which pages of a pasted list are closed. Asks Nexus Mods, so not if the player turned that off.
#[tauri::command(async)]
fn closed_pages(app: AppHandle, pages: Vec<u32>) -> Result<HashMap<u32, Trouble>> {
    if !read_settings(&app).check_updates {
        return Ok(HashMap::new());
    }
    nexus::closed(&pages, env!("CARGO_PKG_VERSION"))
}

#[tauri::command(async)]
fn removed_mods(app: AppHandle) -> Result<Vec<Removed>> {
    Ok(removed::list(&game(&app)?))
}

/// What a removed mod can do, before it is put back.
#[tauri::command(async)]
fn look_at_removed(app: AppHandle, busy: State<Busy>, place: Place) -> Result<Candidate> {
    let trusted = Trusted::read(&config_dir(&app)?.join(TRUSTED));
    change(&app, &busy, |game| {
        let mut found = removed::look(game, &place)?;
        found.trusted = is_trusted(&found, &trusted);
        Ok(found)
    })
}

/// `accepted` is what the person was told the mod can do.
#[tauri::command(async)]
fn put_back_mod(
    app: AppHandle,
    busy: State<Busy>,
    place: Place,
    accepted: Trusted,
) -> Result<String> {
    let dir = config_dir(&app)?;
    change(&app, &busy, |game| {
        let before = mods::list(game);
        let name = removed::put_back(game, &place, &accepted)?;
        let mut trusted = Trusted::read(&dir.join(TRUSTED));
        trusted.extend(accepted);
        trusted.write(&dir.join(TRUSTED))?;
        Presets::read(&dir.join(PRESETS), &before)?.place_new(&before, game)?;
        Ok(name)
    })
}

/// Puts back the version that an update replaced, because the running game couldn't load the new
/// one. Asks nothing: what it can do was accepted when it ran, or it is refused.
#[tauri::command(async)]
fn undo_update(app: AppHandle, busy: State<Busy>, place: Place) -> Result<String> {
    let trusted = read_trusted(&app)?;
    change_or_add(&app, &busy, |game, _| {
        let id = removed::look(game, &place)?.id;
        let name = removed::undo_update(game, &place, &trusted)?;
        // Otherwise the guard would report it as something that changed by itself.
        let all = mods::list(game);
        if let Some(added) = all
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(&id))
            .and_then(|m| Added::of(game, m))
        {
            with_guard(|link| link.news.send(News::Added(added)));
        }
        Ok(name)
    })
}

/// An archive or folder that `scan_mods` found, and which mods to install from it.
#[derive(Deserialize)]
struct Item {
    path: PathBuf,
    ids: Vec<String>,
    /// What the person was told these mods can do.
    accepted: Trusted,
}

#[tauri::command(async)]
fn install_mods(app: AppHandle, busy: State<Busy>, items: Vec<Item>) -> Result<Vec<String>> {
    change_or_add(&app, &busy, |game, running| {
        let (mut done, mut failed) = (vec![], vec![]);
        let before = mods::list(game);
        let (mut trusted, mut new) = (Trusted::default(), vec![]);
        let add = if running {
            install::add_beside_game
        } else {
            install::add
        };
        for Item {
            path,
            ids,
            accepted,
        } in items
        {
            match add(game, &path, Some(&ids), &accepted) {
                Ok(names) => {
                    done.extend(names);
                    trusted.extend(accepted);
                    new.extend(ids);
                }
                Err(e) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    failed.push(format!("{name}: {e}"));
                }
            }
        }
        if !done.is_empty() {
            failed.extend(accept(&app, trusted, running).err());
            let placed = config_dir(&app)
                .and_then(|dir| Presets::read(&dir.join(PRESETS), &before))
                .and_then(|p| p.place_new(&before, game));
            failed.extend(placed.err());
        }
        // Otherwise it would report them as something that turned up by itself.
        let is_new = |m: &&Mod| new.iter().any(|id| id.eq_ignore_ascii_case(&m.id));
        for m in mods::list(game).iter().filter(is_new) {
            if let Some(added) = Added::of(game, m) {
                with_guard(|link| link.news.send(News::Added(added)));
            }
        }
        if failed.is_empty() {
            return Ok(done);
        }
        if !done.is_empty() {
            failed.push(format!("Installed: {}", done.join(", ")));
        }
        Err(failed.join("\n"))
    })
}

/// Runs a change to the mods, one at a time, and never while the game is using them.
fn change<T>(
    app: &AppHandle,
    busy: &State<Busy>,
    action: impl FnOnce(&Game) -> Result<T>,
) -> Result<T> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(app)?;
    refuse_while_running(&game)?;
    change_closed(&game, action)
}

/// Changes mods while the game is closed, so that the guard doesn't take it for something that a
/// mod did.
fn change_closed<T>(game: &Game, action: impl FnOnce(&Game) -> Result<T>) -> Result<T> {
    // After a game it compares the mods with those from before. That takes a few seconds.
    session::let_close(game);
    let done = action(game);
    // Before a game, also if only half of it worked.
    if session::waiting(game) {
        with_guard(|link| link.news.send(News::Changed));
    }
    done
}

/// The same for what also works while the game runs, because it leaves alone what that uses.
fn change_or_add<T>(
    app: &AppHandle,
    busy: &State<Busy>,
    action: impl FnOnce(&Game, bool) -> Result<T>,
) -> Result<T> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(app)?;
    let running = session::game_running(game.build);
    if running {
        refuse_adding(&game)?;
        return action(&game, true);
    }
    change_closed(&game, |game| action(game, false))
}

/// Adding a mod during a game only makes sense if the game can load it, and only the guard can
/// write down what was accepted.
fn refuse_adding(game: &Game) -> Result<()> {
    if !session::guarded(game) || !live::is_there(game) {
        return refuse_while_running(game);
    }
    if let Some(problem) = live::problem(game) {
        return Err(problem);
    }
    with_guard(|_| ()).ok_or_else(|| REOPENED.into())
}

fn refuse_while_running(game: &Game) -> Result<()> {
    if session::game_running(game.build) {
        return Err("Close Defilade first. It reads mods when it starts, and can overwrite changes made while it runs.".into());
    }
    Ok(())
}

/// Loads a mod into the running game. Returns the errors that were logged meanwhile.
#[tauri::command(async)]
fn load_now(app: AppHandle, busy: State<Busy>, key: Key) -> Result<Vec<String>> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    if !session::game_running(game.build) || !session::guarded(&game) {
        return Err("Start Defilade with Play here first".into());
    }
    let m = find_mod(&game, &key)?;
    let findings = check::folder(&mods::path_of(&game, &m));
    if !read_trusted(&app)?.covers(&m.id, &findings) {
        return Err(format!("{} can do things outside the game that you haven't accepted yet. Look at \"What it can do\" in its details first.", m.name));
    }
    live::load(&game, &key)
}

/// Whether the running game holds on to files of this mod until it closes, also after taking it out.
#[tauri::command(async)]
fn live_stays(app: AppHandle, busy: State<Busy>, key: Key) -> Result<bool> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    Ok(live::stays(&game, &find_mod(&game, &key)?))
}

/// Why the running game can't load or take out anything at the moment, or nothing.
#[tauri::command(async)]
fn live_stuck(app: AppHandle, busy: State<Busy>) -> Result<Option<String>> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    if !session::game_running(game.build) {
        return Ok(Some("Defilade isn't running any more.".into()));
    }
    Ok(live::stuck(&game))
}

/// Takes a mod out of the running game and turns it off. Returns what it may have left behind.
#[tauri::command(async)]
fn take_out(app: AppHandle, busy: State<Busy>, key: Key) -> Result<Vec<String>> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    if !session::game_running(game.build) || !session::guarded(&game) {
        return Err("Start Defilade with Play here first".into());
    }
    let trusted = read_trusted(&app)?;
    live::unload(&game, &key, &|m| accepted(&game, &trusted, m))
}

/// Whether the person has accepted what the files of this mod can do as they are now.
fn accepted(game: &Game, trusted: &Trusted, m: &Mod) -> bool {
    trusted.covers(&m.id, &check::folder(&mods::path_of(game, m)))
}

/// Whether mods that change the same thing run in another order than after a restart.
#[tauri::command(async)]
fn live_places(app: AppHandle) -> Result<live::Places> {
    Ok(live::places(&game(&app)?))
}

/// Starts such mods again in the running game, in the order of a normal start. Returns their names.
#[tauri::command(async)]
fn live_arrange(app: AppHandle, busy: State<Busy>) -> Result<Vec<String>> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    if !session::game_running(game.build) || !session::guarded(&game) {
        return Err("Start Defilade with Play here first".into());
    }
    let trusted = read_trusted(&app)?;
    live::arrange(&game, &|m| accepted(&game, &trusted, m))
}

#[tauri::command(async)]
fn set_all_enabled(app: AppHandle, busy: State<Busy>, keys: Vec<Key>, enabled: bool) -> Result<()> {
    change(&app, &busy, |game| {
        mods::set_all_enabled(game, &keys, enabled)
    })
}

#[tauri::command(async)]
fn remove(app: AppHandle, busy: State<Busy>, key: Key) -> Result<()> {
    change(&app, &busy, |game| {
        let gone = find_mod(game, &key)?;
        mods::remove(game, key.root, &key.entry, key.active_folder)?;
        forget_trusted(&app, &gone.id)?;
        change_presets(&app, game, |p, mods| {
            p.removed(&gone, mods);
            Ok(())
        })
    })
}

/// What an installed mod can do beyond the game.
#[derive(Serialize)]
struct Checked {
    #[serde(flatten)]
    key: Key,
    findings: Vec<Finding>,
    trusted: bool,
}

/// How each mod is limited, online and in solo battles.
#[tauri::command(async)]
fn mod_tags(app: AppHandle) -> Result<Vec<tags::Tagged>> {
    let game = game(&app)?;
    let found = online::all(&game);
    #[cfg_attr(not(feature = "lobby-mods"), allow(unused_mut))]
    let mut tagged = tags::all(&game, &found);
    #[cfg(feature = "lobby-mods")]
    lobby::add_agreed(&game, &found, &mut tagged);
    Ok(tagged)
}

/// Looks through every installed mod, also ones that were put there by hand.
#[tauri::command(async)]
fn check_files(app: AppHandle) -> Result<Vec<Checked>> {
    let game = game(&app)?;
    let trusted = read_trusted(&app)?;
    // A large mod can take a second or two, so several are looked at together.
    let all = mods::list(&game);
    let next = AtomicUsize::new(0);
    let look = || {
        let more = || all.get(next.fetch_add(1, Ordering::Relaxed));
        let found = |m| (m, check::folder(&mods::path_of(&game, m)));
        std::iter::from_fn(more).map(found).collect::<Vec<_>>()
    };
    let found: Vec<_> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4).map(|_| s.spawn(look)).collect();
        let done = threads
            .into_iter()
            .map(|t| t.join().expect("the check catches its own mistakes"));
        done.flatten().collect()
    });
    let checked = found.into_iter().map(|(m, findings)| Checked {
        key: Key::of(m),
        trusted: trusted.covers(&m.id, &findings),
        findings,
    });
    Ok(checked.collect())
}

/// The person accepts what was found in a mod. `accepted` is what they were shown, because the
/// files can have changed since.
#[tauri::command(async)]
fn trust_mod(app: AppHandle, busy: State<Busy>, key: Key, accepted: Trusted) -> Result<()> {
    change_or_add(&app, &busy, |game, running| {
        let m = find_mod(game, &key)?;
        let more = accepted.for_mod(&m.id, &check::folder(&mods::path_of(game, &m)));
        let more = more.ok_or_else(|| {
            format!(
                "{} has changed since it was checked. Look at \"What it can do\" in its details again.",
                m.name
            )
        })?;
        accept(&app, more, running)
    })
}

/// `keys` names every readable mod, in the order they should load.
#[tauri::command(async)]
fn reorder(app: AppHandle, busy: State<Busy>, keys: Vec<Key>) -> Result<()> {
    change(&app, &busy, |game| order::set(game, &keys))
}

#[tauri::command(async)]
fn mod_settings(app: AppHandle, busy: State<Busy>, key: Key) -> Result<Vec<Setting>> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    settings::list(&game(&app)?, &key)
}

#[tauri::command(async)]
fn change_setting(
    app: AppHandle,
    busy: State<Busy>,
    key: Key,
    setting: String,
    value: serde_json::Value,
) -> Result<()> {
    let set = |live: bool| if live { live::set } else { settings::set };
    settle(&app, &busy, |game, live| {
        set(live)(game, &key, &setting, value)
    })
}

/// Back to the mod's own default, for one setting or for all of them.
#[tauri::command(async)]
fn reset_settings(
    app: AppHandle,
    busy: State<Busy>,
    key: Key,
    setting: Option<String>,
) -> Result<()> {
    settle(&app, &busy, |game, live| match live {
        true => live::reset(game, &key, setting.as_deref()),
        false => settings::reset(game, &key, setting.as_deref()),
    })
}

/// Whether the game that is running listens to this window.
fn is_live(game: &Game) -> bool {
    session::game_running(game.build) && session::guarded(game) && live::is_there(game)
}

/// Changes settings, in the running game if it listens and otherwise in its file. The action
/// is told which.
fn settle(
    app: &AppHandle,
    busy: &State<Busy>,
    action: impl FnOnce(&Game, bool) -> Result<()>,
) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(app)?;
    let live = is_live(&game);
    if !live {
        refuse_while_running(&game)?;
    }
    action(&game, live)
}

/// The mods that are on, for the list beside their pages.
#[tauri::command(async)]
fn mod_pages(app: AppHandle) -> Result<Vec<pages::Entry>> {
    let game = game(&app)?;
    #[allow(unused_mut)]
    let mut all = pages::all(&game);
    #[cfg(feature = "music")]
    all.extend(music::switched_off(&game));
    Ok(all)
}

/// A mod's own page. Asked for again and again while the game runs, so it doesn't wait for
/// other work.
#[tauri::command(async)]
fn mod_page(app: AppHandle, key: Key) -> Result<pages::Page> {
    let game = game(&app)?;
    let live = is_live(&game);
    pages::read(&game, &key, live)
}

/// Presses a button on a mod's page, or one of its buttons from the F9 menu.
#[tauri::command(async)]
fn press_button(
    app: AppHandle,
    busy: State<Busy>,
    key: Key,
    button: String,
    row: Option<String>,
    setting: bool,
) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    if !is_live(&game) {
        return Err("Start Defilade with Play here first".into());
    }
    match setting {
        true => live::action(&game, &key, &button),
        false => pages::press(&game, &key, &button, row.as_deref()),
    }
}

#[derive(Serialize)]
struct Clashes {
    #[serde(flatten)]
    report: Report,
    changes: Changes,
}

/// Where mods that are on change the same thing. Changes nothing.
#[tauri::command(async)]
fn find_clashes(app: AppHandle) -> Result<Clashes> {
    // Without the lock, because this can take a moment and must not hold up Play.
    let game = game(&app)?;
    let file = config_dir(&app)?.join(CLASHES);
    // Mods can hold any text, so a slip in reading one must not leave the window waiting.
    let report = std::panic::catch_unwind(|| conflicts::find(&game));
    Ok(Clashes {
        report: report.map_err(|_| "One of the mods couldn't be read")?,
        changes: conflicts::changes(&game, &file)?,
    })
}

#[tauri::command(async)]
fn turn_off_part(app: AppHandle, busy: State<Busy>, key: Key, setting: String) -> Result<()> {
    let file = config_dir(&app)?.join(CLASHES);
    change(&app, &busy, |game| {
        conflicts::turn_off(game, &file, &key, &setting)
    })
}

#[tauri::command(async)]
fn move_key(app: AppHandle, busy: State<Busy>, key: Key, by: Handle, to: String) -> Result<()> {
    let file = config_dir(&app)?.join(CLASHES);
    change(&app, &busy, |game| {
        conflicts::move_key(game, &file, &key, &by, &to)
    })
}

#[tauri::command(async)]
fn undo_part(app: AppHandle, busy: State<Busy>, mod_id: String, setting: String) -> Result<()> {
    let file = config_dir(&app)?.join(CLASHES);
    change(&app, &busy, |game| {
        choices::undo(game, &file, &mod_id, &setting)
    })
}

#[tauri::command(async)]
fn undo_key(app: AppHandle, busy: State<Busy>, mod_id: String, action: String) -> Result<()> {
    change(&app, &busy, |game| keys::undo(game, &mod_id, &action))
}

/// Where solo battles run, since DefiladeSE 1.3.0.
#[tauri::command(async)]
fn set_solo_battles(app: AppHandle, busy: State<Busy>, choice: BattleProcess) -> Result<()> {
    change(&app, &busy, |game| settings::set_solo_battles(game, choice))
}

/// One of DefiladeSE's own switches.
#[tauri::command(async)]
fn set_switch(app: AppHandle, busy: State<Busy>, switch: Switch, on: bool) -> Result<()> {
    change(&app, &busy, |game| settings::set_switch(game, switch, on))
}

#[tauri::command(async)]
fn hide_problems(app: AppHandle, busy: State<Busy>) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    report::hide_problems(&game(&app)?)
}

/// Moves files that mods left beside the game out of its folder.
#[tauri::command(async)]
fn take_out_files(app: AppHandle, busy: State<Busy>) -> Result<()> {
    change(&app, &busy, report::take_out_files)
}

/// Undoes what the last game changed in mods.
#[tauri::command(async)]
fn put_mods_back(app: AppHandle, busy: State<Busy>) -> Result<usize> {
    change(&app, &busy, report::put_mods_back)
}

#[tauri::command(async)]
fn hide_game_update(app: AppHandle, busy: State<Busy>) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    report::hide_update(&game(&app)?)
}

/// The mods that use something the last updates of Defilade removed or changed. Empty also if
/// the person has hidden them.
#[tauri::command(async)]
fn affected_mods(app: AppHandle) -> Result<Vec<Affected>> {
    let found = names::affected(&game(&app)?, &config_dir(&app)?.join(NAMES));
    Ok(if found.hidden { vec![] } else { found.mods })
}

#[tauri::command(async)]
fn hide_affected(app: AppHandle, busy: State<Busy>) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    names::hide(&config_dir(&app)?.join(NAMES))
}

/// Looks up what mods can use in the game.
#[tauri::command(async)]
fn developer_names(app: AppHandle, names: State<Names>, query: String, show: Show) -> Result<Hits> {
    let mut reference = names.0.lock().unwrap_or_else(|e| e.into_inner());
    Ok(reference.search(&config_dir(&app)?.join(NAMES), &query, show))
}

/// Saves a change to the developer settings, and tells a running game about it.
fn change_developer(app: &AppHandle, action: impl FnOnce(&mut Config)) -> Result<()> {
    let file = developer_file(app)?;
    let mut config = Config::read(&file);
    action(&mut config);
    config.write(&file)?;
    developer::request(&game(app)?, &config, false)
}

#[tauri::command(async)]
fn developer_mode(app: AppHandle, busy: State<Busy>, on: bool) -> Result<()> {
    change(&app, &busy, |game| {
        change_developer(&app, |c| c.on = on)?;
        match on {
            true => Ok(()), // The helper goes in when a game starts.
            false => developer::clean(game).and(snapshots::clean(game)),
        }
    })
}

#[tauri::command(async)]
fn developer_reload_on_save(app: AppHandle, busy: State<Busy>, on: bool) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    change_developer(&app, |c| c.reload = on)
}

/// Takes effect when the mods are loaded next.
#[tauri::command(async)]
fn developer_find_mistakes(app: AppHandle, busy: State<Busy>, on: bool) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    change_developer(&app, |c| c.find_mistakes = on)
}

#[tauri::command(async)]
fn developer_work_on(app: AppHandle, busy: State<Busy>, key: Key, on: bool) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let id = find_mod(&game(&app)?, &key)?.id;
    change_developer(&app, |c| c.work_on(&id, on))
}

/// Returns the new mod's id.
#[tauri::command(async)]
fn developer_new_mod(
    app: AppHandle,
    busy: State<Busy>,
    name: String,
    author: String,
    notes: bool,
) -> Result<String> {
    change(&app, &busy, |game| {
        let id = developer::new_mod(game, &name, &author)?;
        if let Some(root) = game.mod_roots.first().filter(|_| notes) {
            // The mod is there either way, and its details offer the notes again.
            let _ = notes::write(game, &root.join(&id));
        }
        change_developer(&app, |c| c.work_on(&id, true))?;
        Ok(id)
    })
}

/// Puts notes for AI assistants in the mod's own folder.
#[tauri::command(async)]
fn developer_notes(app: AppHandle, busy: State<Busy>, key: Key) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    let m = find_mod(&game, &key)?;
    notes::write(&game, &mods::path_of(&game, &m))
}

/// How the game is built, to paste into an assistant that can't read files.
#[tauri::command]
fn developer_guide() -> &'static str {
    notes::GUIDE
}

/// Asks for the folder of a mod and looks at it. Nothing if the person closed the picker.
#[tauri::command(async)]
fn developer_look(app: AppHandle, busy: State<Busy>) -> Result<Option<Linkable>> {
    let picker = app
        .dialog()
        .file()
        .set_title("Choose the folder of your mod");
    let Some(picked) = picker.blocking_pick_folder() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    change(&app, &busy, |game| developer::look(game, &path)).map(Some)
}

/// `accepted` is what the person was told this mod can do.
#[tauri::command(async)]
fn developer_link(
    app: AppHandle,
    busy: State<Busy>,
    path: PathBuf,
    accepted: Trusted,
) -> Result<()> {
    change(&app, &busy, |game| {
        let id = developer::link(game, &path, &accepted)?;
        accept(&app, accepted, false)?;
        change_developer(&app, |c| c.work_on(&id, true))
    })
}

/// Returns false if the person closed the picker.
#[tauri::command(async)]
fn developer_choose_godot(app: AppHandle, busy: State<Busy>) -> Result<bool> {
    let picker = app.dialog().file().set_title("Choose the Godot program");
    let Some(picked) = picker.blocking_pick_file() else {
        return Ok(false);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let program = mistakes::godot_program(&path)?;
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    change_developer(&app, |c| c.godot = Some(program))?;
    Ok(true)
}

/// Looks for mistakes in the mods being worked on. Runs none of them.
#[tauri::command(async)]
fn developer_check(app: AppHandle) -> Result<mistakes::Checked> {
    // Without the lock, because Godot can take a moment.
    let config = Config::read(&developer_file(&app)?);
    Ok(mistakes::check(&game(&app)?, &config))
}

#[derive(Serialize)]
struct NumbersState {
    on: bool,
    have: Vec<numbers::Kept>,
}

/// Whether the game's numbers are read, and which readings there are.
#[tauri::command(async)]
fn numbers_state(app: AppHandle) -> Result<NumbersState> {
    let store = config_dir(&app)?.join(NUMBERS);
    Ok(NumbersState {
        on: read_settings(&app).numbers,
        have: numbers::have(game(&app).ok().as_ref(), &store),
    })
}

#[derive(Serialize)]
struct Numbers {
    reading: Reading,
    notes: Vec<Told>,
}

#[tauri::command(async)]
fn numbers(app: AppHandle, when: When) -> Result<Numbers> {
    let store = config_dir(&app)?.join(NUMBERS);
    let reading = numbers::read(game(&app).ok().as_ref(), &store, when)?;
    let notes = numbers::told(&store, &reading);
    Ok(Numbers { reading, notes })
}

#[tauri::command(async)]
fn numbers_changes(app: AppHandle, when: When, against: Against) -> Result<numbers::Changes> {
    let store = config_dir(&app)?.join(NUMBERS);
    numbers::changes(game(&app).ok().as_ref(), &store, when, against)
}

/// Saves the numbers where the person chooses, as one web page or a folder of tables, and shows
/// them there. Nothing if the person closed the picker.
#[tauri::command(async)]
fn export_numbers(app: AppHandle, when: When, kind: String) -> Result<Option<PathBuf>> {
    let store = config_dir(&app)?.join(NUMBERS);
    let game = game(&app).ok();
    let reading = numbers::read(game.as_ref(), &store, when)?;
    let told = numbers::told(&store, &reading);
    let picker = app.dialog().file();
    let path = if kind == "page" {
        let picker = picker
            .set_title("Save the numbers as a web page")
            .set_file_name(format!("{}.html", numbers::file_name(&reading)))
            .add_filter("Web page", &["html"]);
        let Some(picked) = picker.blocking_save_file() else {
            return Ok(None);
        };
        let path = picked.into_path().map_err(|e| e.to_string())?;
        let changes = numbers::changes(game.as_ref(), &store, when, Against::Update).ok();
        numbers::write_page(&reading, &told, changes.as_ref(), &path)?;
        path
    } else {
        let picker = picker.set_title("Choose where to put the folder with the tables");
        let Some(picked) = picker.blocking_pick_folder() else {
            return Ok(None);
        };
        let into = picked.into_path().map_err(|e| e.to_string())?;
        numbers::write_all(&reading, &told, &into)?
    };
    // It is there either way.
    let _ = app.opener().reveal_item_in_dir(&path);
    Ok(Some(path))
}

#[tauri::command(async)]
fn numbers_setup() -> Result<mcp::Setup> {
    mcp::setup()
}

/// Packs a mod for Nexus Mods and shows the zip. Nothing if the person closed the picker.
/// Nothing is sent anywhere.
#[tauri::command(async)]
fn developer_pack(app: AppHandle, busy: State<Busy>, key: Key) -> Result<Option<Packed>> {
    let m = find_mod(&game(&app)?, &key)?;
    let picker = app
        .dialog()
        .file()
        .set_title("Save the zip for Nexus Mods")
        .set_file_name(pack::file_name(&m))
        .add_filter("Zip", &["zip"]);
    let Some(picked) = picker.blocking_save_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let config = Config::read(&developer_file(&app)?);
    let packed = {
        let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
        pack::pack(&game(&app)?, &m, &config, &path)?
    };
    // The zip is there either way.
    let _ = app.opener().reveal_item_in_dir(&packed.path);
    Ok(Some(packed))
}

/// What mods logged since `position`.
#[tauri::command(async)]
fn developer_log(app: AppHandle, position: Position) -> Result<Log> {
    Ok(developer::log(&game(&app)?, &position))
}

/// Reloads the mods in the running game.
#[tauri::command(async)]
fn developer_reload(app: AppHandle, busy: State<Busy>) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let config = Config::read(&developer_file(&app)?);
    developer::request(&game(&app)?, &config, true)
}

/// Opens a script named in the log or the check.
#[tauri::command(async)]
fn developer_open(app: AppHandle, id: String, file: String) -> Result<()> {
    let path = developer::file_of(&game(&app)?, &id, &file)?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Changes the saved presets, and writes them only if that worked.
fn change_presets(
    app: &AppHandle,
    game: &Game,
    action: impl FnOnce(&mut Presets, &[Mod]) -> Result<()>,
) -> Result<()> {
    let file = config_dir(app)?.join(PRESETS);
    let mods = mods::list(game);
    let mut presets = Presets::read(&file, &mods)?;
    presets.can_save(&file)?;
    action(&mut presets, &mods)?;
    presets.write(&file, game)
}

#[tauri::command(async)]
fn preset_switch(app: AppHandle, busy: State<Busy>, name: String) -> Result<()> {
    change(&app, &busy, |game| {
        change_presets(&app, game, |p, _| p.switch(&name, game))
    })
}

#[tauri::command(async)]
fn preset_delete(app: AppHandle, busy: State<Busy>, name: String) -> Result<()> {
    change(&app, &busy, |game| {
        change_presets(&app, game, |p, _| p.delete(&name, game))
    })
}

#[tauri::command(async)]
fn preset_save(app: AppHandle, busy: State<Busy>) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    change_presets(&app, &game, |p, _| p.save(&game))
}

#[tauri::command(async)]
fn preset_add(app: AppHandle, busy: State<Busy>, name: String, own_settings: bool) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    change_presets(&app, &game, |p, _| {
        if p.leaves_own_settings(own_settings) {
            refuse_while_running(&game)?;
        }
        p.add(&name, own_settings, &game)
    })
}

#[tauri::command(async)]
fn preset_rename(app: AppHandle, busy: State<Busy>, from: String, to: String) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    change_presets(&app, &game(&app)?, |p, _| p.rename(&from, &to))?;
    #[cfg(feature = "lobby-mods")]
    lobby::back::renamed(&app, &from, to.trim())?;
    Ok(())
}

/// The copies made before games with mods, compared with the saves as they are now.
#[tauri::command(async)]
fn list_saves(app: AppHandle, busy: State<Busy>) -> Result<Saves> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    saves::view(&game(&app)?)
}

#[tauri::command(async)]
fn restore_saves(
    app: AppHandle,
    busy: State<Busy>,
    id: String,
    parts: Vec<saves::Kind>,
    seen: String,
) -> Result<Vec<String>> {
    change(&app, &busy, |game| saves::restore(game, &id, &parts, &seen))
}

/// The current mods as text to paste in Discord.
#[tauri::command(async)]
fn share_list(app: AppHandle, busy: State<Busy>) -> Result<Shared> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    let mods = mods::list(&game);
    let presets = Presets::read(&config_dir(&app)?.join(PRESETS), &mods)?;
    let version = extender::version(&game);
    Ok(presets.share(&mods, version.as_deref()))
}

/// Shows what a pasted list holds. Changes nothing.
#[tauri::command(async)]
fn read_list(app: AppHandle, busy: State<Busy>, text: String) -> Result<presets::Preview> {
    let list = share::read(&text)?;
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let mods = mods::list(&game(&app)?);
    let presets = Presets::read(&config_dir(&app)?.join(PRESETS), &mods)?;
    Ok(presets.preview(list, &mods))
}

#[tauri::command(async)]
fn preset_add_list(
    app: AppHandle,
    busy: State<Busy>,
    text: String,
    name: String,
    instead: Option<String>,
) -> Result<()> {
    let list = share::read(&text)?;
    change(&app, &busy, |game| {
        change_presets(&app, game, |p, _| {
            p.add_list(&name, list, instead.as_deref(), game)
        })
    })
}

/// What a preset turns on, for loading it into the running game.
#[tauri::command(async)]
fn preset_mods(app: AppHandle, busy: State<Busy>, name: String) -> Result<Vec<share::Item>> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let file = config_dir(&app)?.join(PRESETS);
    let presets = Presets::read(&file, &mods::list(&game(&app)?))?;
    presets
        .items(&name)
        .ok_or_else(|| "That preset is gone".into())
}

/// Takes a preset as the current one once exactly its mods run. Only their load order can change.
#[tauri::command(async)]
fn preset_adopt(app: AppHandle, busy: State<Busy>, name: String) -> Result<bool> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let mut done = false;
    let game = game(&app)?;
    change_presets(&app, &game, |p, _| {
        done = p.adopt(&name, &game)?;
        Ok(())
    })?;
    Ok(done)
}

/// Keeps a list as a preset without switching to it, so also while the game runs. Returns its name.
#[tauri::command(async)]
fn preset_keep_list(
    app: AppHandle,
    busy: State<Busy>,
    text: String,
    name: String,
    instead: Option<String>,
) -> Result<KeptList> {
    let list = share::read(&text)?;
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let mut kept = None;
    change_presets(&app, &game(&app)?, |p, _| {
        kept = Some(p.keep_list(&name, list, instead.as_deref())?);
        Ok(())
    })?;
    kept.ok_or_else(|| "Could not keep the list".into())
}

/// Takes a mod that isn't installed out of the current preset.
#[tauri::command(async)]
fn preset_forget(app: AppHandle, busy: State<Busy>, id: String) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    change_presets(&app, &game(&app)?, |p, mods| {
        p.forget(&id, mods);
        Ok(())
    })
}

/// Opens the page of a mod that the current preset uses but that isn't installed.
#[tauri::command(async)]
fn open_gone_page(app: AppHandle, id: String) -> Result<()> {
    let presets = Presets::read(&config_dir(&app)?.join(PRESETS), &[])?;
    let page = presets.page_of(&id);
    let page = page.ok_or("This mod's Nexus Mods page isn't known")?;
    app.opener()
        .open_url(page, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn open_mod(app: AppHandle, key: Key) -> Result<()> {
    let game = game(&app)?;
    let dir = mods::path_of(&game, &find_mod(&game, &key)?);
    // macOS treats a folder called "x.app" as a program, so opening it would start it.
    if cfg!(target_os = "macos") {
        return app
            .opener()
            .reveal_item_in_dir(dir)
            .map_err(|e| e.to_string());
    }
    open_folder(&app, &dir)
}

fn find_mod(game: &Game, key: &Key) -> Result<Mod> {
    let mut mods = mods::list(game).into_iter();
    mods.find(|m| Key::of(m) == *key)
        .ok_or_else(|| format!("\"{}\" is no longer there", key.entry))
}

/// `files` opens the page at its downloads.
#[tauri::command(async)]
fn open_mod_page(app: AppHandle, key: Key, files: bool) -> Result<()> {
    let source = find_mod(&game(&app)?, &key)?.source;
    let source = source.ok_or("This mod's Nexus Mods page isn't known")?;
    let page = match files {
        true => nexus::files(source.mod_id),
        false => source.page(),
    };
    app.opener()
        .open_url(page, None::<&str>)
        .map_err(|e| e.to_string())
}

/// Searches Defilade's mods on Nexus Mods for a mod that another one needs.
/// Whoever has no browser set up gets the address at least.
fn open_in_browser(app: &AppHandle, url: &str) -> Result<()> {
    let opened = app.opener().open_url(url, None::<&str>);
    opened.map_err(|_| format!("No browser opened. Go to this address yourself: {url}"))
}

#[tauri::command(async)]
fn open_discord(app: AppHandle) -> Result<()> {
    open_in_browser(&app, DISCORD)
}

#[tauri::command(async)]
fn find_on_nexus(app: AppHandle, name: String) -> Result<()> {
    let url = search_page(&name)?;
    open_in_browser(&app, &url)
}

/// The name comes from a mod, so it can hold anything. Often it is only an id, such as
/// "input_helper".
fn search_page(name: &str) -> Result<String> {
    let words = name.replace(['_', '-'], " ");
    let words: String = words.chars().take(80).collect();
    tauri::Url::parse_with_params(SEARCH_PAGE, [("keyword", words.trim())])
        .map(String::from)
        .map_err(|e| e.to_string())
}

fn open_folder(app: &AppHandle, dir: &Path) -> Result<()> {
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn open_mods(app: AppHandle) -> Result<()> {
    let game = game(&app)?;
    let dir = game.mod_roots.first().ok_or("No mod folder found")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    open_folder(&app, dir)
}

/// Starts the game through Steam, which also applies Proton on Linux. With DefiladeSE
/// installed, mods are on for this run only. `copy` is off if the player wants to play although
/// their saves can't be copied. Returns what wasn't copied.
#[tauri::command(async)]
fn play(app: AppHandle, busy: State<Busy>, copy: bool) -> Result<saves::LeftOut> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    let (dir, early) = (config_dir(&app)?, found_early(&app));
    let left_out = start_with(&dir, &game, early, None, false, None, copy)?;
    tell_inspector(&app, &game);
    show_splash(&app, game);
    Ok(left_out)
}

/// `ask` is what the snapshot helper does once the game is up. `close` then closes the game.
/// Steam is asked with `link`, if it has to do more than start the game.
fn start_game(
    config_dir: &Path,
    game: &Game,
    early: Option<Vec<u8>>,
    ask: Option<&Ask>,
    close: bool,
    link: Option<String>,
) -> Result<saves::LeftOut> {
    start_with(config_dir, game, early, ask, close, link, true)
}

fn start_with(
    config_dir: &Path,
    game: &Game,
    early: Option<Vec<u8>>,
    ask: Option<&Ask>,
    close: bool,
    link: Option<String>,
    copy: bool,
) -> Result<saves::LeftOut> {
    if ask.is_some() && extender::status(game) != Status::Installed {
        return Err("Snapshots need DefiladeSE".into());
    }
    session::let_close(game);
    if !session::active(game) {
        let config = Config::read(&config_dir.join(DEVELOPER));
        developer::prepare(game, &config)?;
        snapshots::prepare(game, config.on, ask, close)?;
        // Playing matters more than this list. Writing it takes time in the game, which would
        // spoil what a test measures, so it waits for a game without one.
        let store = config_dir.join(NAMES);
        let _ = match ask {
            Some(_) => names::collect(game, &store),
            None => names::prepare(game, &store),
        };
        let on = ask.is_none() && read_settings_in(config_dir).numbers;
        let _ = numbers::prepare(game, &config_dir.join(NUMBERS), on);
    } else if ask.is_some() {
        return Err("Defilade is already running or starting".into());
    }
    scenarios::say_hello(game, env!("CARGO_PKG_VERSION"));
    #[cfg(feature = "lobby-mods")]
    let (again, link) = {
        // Play while the way back to a lobby is already asked for asks for the same again.
        let again = session::waiting(game);
        let asked = || lobby::back::asked(config_dir).filter(|_| again);
        (again, link.or_else(asked))
    };
    session::play(
        game,
        copy,
        || spawn_guard(config_dir, game, early),
        || {
            // As late as this, so that only this one game finds it. A failed start takes it out.
            #[cfg(feature = "lobby-mods")]
            if !again && read_settings_in(config_dir).multiplayer_mods {
                dmm_core::lobby::prepare(game)?;
                dmm_core::lobby::set_private(game, &read_settings_in(config_dir).private_mods)?;
            }
            open_link(link.unwrap_or_else(|| format!("steam://rungameid/{APP_ID}")))
        },
    )
}

fn open_link(link: String) -> Result<()> {
    tauri_plugin_opener::open_url(link, None::<&str>).map_err(|e| e.to_string())
}

fn show_splash(app: &AppHandle, game: Game) {
    if read_settings(app).splash {
        let (own, with) = (app.clone(), game.clone());
        splash::show(app, game, move || splash_mods(&own, &with));
    }
}

/// Nothing if this game runs without mods.
fn splash_mods(app: &AppHandle, game: &Game) -> Option<splash::Mods> {
    if !session::guarded(game) {
        return None;
    }
    let mods = mods::list(game);
    let presets = view_presets(app, game, &mods).ok().filter(|p| !p.edited);
    let current = presets.and_then(|p| p.list.into_iter().find(|p| p.current));
    Some(splash::Mods {
        preset: current.map(|p| p.name),
        on: mods.iter().filter(|m| m.enabled).count(),
    })
}

/// Every scenario for The Scenario Box, and what each one needs.
#[tauri::command(async)]
fn scenario_list(app: AppHandle) -> Result<Vec<Scenario>> {
    Ok(scenarios::list(&game(&app)?))
}

/// The open lobbies that The Scenario Box saw last in the game.
#[tauri::command(async)]
fn lobby_list(app: AppHandle) -> Result<Option<Seen>> {
    Ok(scenarios::lobbies(&game(&app)?))
}

/// Asks The Scenario Box to show something, in this game or the one that is started next.
#[tauri::command(async)]
fn scenario_wish(app: AppHandle, busy: State<Busy>, wish: Wish) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    scenarios::wish(&game(&app)?, &wish)
}

/// The World Editors that we started, with what each was started for.
#[derive(Default)]
struct Editors(Mutex<Vec<(Which, std::process::Child)>>);

/// Where the World Editor is. Nothing if the player never said, or if it is gone.
#[tauri::command(async)]
fn world_editor(app: AppHandle) -> Result<Option<PathBuf>> {
    Ok(read_settings(&app).world_editor.filter(|p| p.is_file()))
}

/// Returns false if the person closed the picker.
#[tauri::command(async)]
fn choose_world_editor(app: AppHandle) -> Result<bool> {
    let picker = app.dialog().file().set_title("Choose the World Editor");
    let Some(picked) = picker.blocking_pick_file() else {
        return Ok(false);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let program = scenarios::editor_program(&path)?;
    change_settings(&app, |s| s.world_editor = Some(program))?;
    Ok(true)
}

/// Opens a scenario in the World Editor, or its first page. It needs no game and no mod. False
/// if this one is open there already.
#[tauri::command(async)]
fn edit_scenario(app: AppHandle, editors: State<Editors>, which: Option<Which>) -> Result<bool> {
    let program = world_editor(app.clone())?.ok_or("Choose the World Editor first")?;
    let mut command = scenarios::edit(&game(&app)?, &program, which.as_ref())?;
    // In its own group, so it isn't closed along with the terminal the app is in.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut open = editors.0.lock().unwrap_or_else(|e| e.into_inner());
    open.retain_mut(|(_, child)| matches!(child.try_wait(), Ok(None)));
    // Two windows on the same file would write over each other. Copies are files of their own.
    if which
        .as_ref()
        .is_some_and(|w| w.mine && open.iter().any(|(o, _)| o == w))
    {
        return Ok(false);
    }
    let child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start the World Editor: {e}"))?;
    if let Some(which) = which {
        open.push((which, child));
    }
    Ok(true)
}

/// Opens a page for Defilade on Nexus Mods. The number may come from a stranger's lobby, so it
/// can be the wrong mod, but never another website.
#[tauri::command(async)]
fn open_need_page(app: AppHandle, page: u32, files: Option<bool>) -> Result<()> {
    let url = match files {
        Some(true) => nexus::files(page),
        _ => nexus::page(page),
    };
    open_in_browser(&app, &url)
}

/// Ends the running game at once. Not under the lock, because it can take a few seconds and
/// changes no files that anything else here does.
#[tauri::command(async)]
fn stop_game(app: AppHandle) -> Result<()> {
    // Or the picture would say that the game closed by itself.
    splash::hide(&app);
    session::stop(&game(&app)?)
}

#[derive(Serialize)]
struct Snapshots {
    list: Vec<Snapshot>,
    /// What the helper in the game is doing, while the game runs.
    state: Option<snapshots::State>,
}

#[tauri::command(async)]
fn snapshot_list(app: AppHandle) -> Result<Snapshots> {
    let game = game(&app)?;
    let running = session::game_running(game.build);
    Ok(Snapshots {
        list: snapshots::list(&game, &mods::list(&game)),
        state: running.then(|| snapshots::state(&game)).flatten(),
    })
}

/// Asks the game that is running, or starts it for this.
#[tauri::command(async)]
fn snapshot_ask(app: AppHandle, busy: State<Busy>, ask: Ask) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let game = game(&app)?;
    match session::game_running(game.build) {
        true => snapshots::request(&game, &ask, false).map(|_| ()),
        false if matches!(ask, Ask::Make { .. } | Ask::Load { .. }) => {
            start_game(
                &config_dir(&app)?,
                &game,
                found_early(&app),
                Some(&ask),
                false,
                None,
            )?;
            show_splash(&app, game);
            Ok(())
        }
        false => Err("Defilade isn't running".into()),
    }
}

#[tauri::command(async)]
fn snapshot_delete(app: AppHandle, busy: State<Busy>, id: String) -> Result<()> {
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    snapshots::delete(&game(&app)?, &id)
}

/// How long the guard may take to start. Normally well under a second.
const GUARD_TIME: Duration = Duration::from_secs(20);

/// What `look_early` found last, for the guard. Nothing if it isn't done yet.
fn found_early(app: &AppHandle) -> Option<Vec<u8>> {
    let early = app.state::<Early>();
    let last = early.last.lock().unwrap_or_else(|e| e.into_inner());
    last.as_ref().and_then(|e| serde_json::to_vec(e).ok())
}

/// Sends what was found early and then all the news, a line each. Ends with the guard.
fn tell_guard(mut input: impl Write, early: Option<Vec<u8>>, told: Receiver<News>) -> Option<()> {
    let mut line = early.unwrap_or_else(|| b"null".to_vec());
    loop {
        line.push(b'\n');
        input.write_all(&line).ok()?;
        line = serde_json::to_vec(&told.recv().ok()?).ok()?;
    }
}

/// A game with mods that this window started is open, or something like adding mods isn't done.
fn at_work(app: &AppHandle) -> bool {
    let busy = matches!(
        app.state::<Busy>().0.try_lock(),
        Err(std::sync::TryLockError::WouldBlock)
    );
    busy || with_guard(|_| ()).is_some()
}

/// Makes sure that a game that is still open with mods has a guard, should that have been ended.
/// Otherwise puts back what is left to put back, and says whether that worked.
fn look_after(app: &AppHandle) -> bool {
    let busy = app.state::<Busy>();
    let _guard = busy.0.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(game) = game(app) else { return true };
    let guard = || spawn_guard(&config_dir(app)?, &game, found_early(app));
    session::tidy(&game, guard).is_ok()
}

/// Runs this program again without a window, to clean up when the game closes. Returns once
/// that is at work.
fn spawn_guard(config_dir: &Path, game: &Game, early: Option<Vec<u8>>) -> Result<()> {
    // An AppImage's own files disappear when it closes, so start the AppImage itself.
    let exe = match std::env::var_os("APPIMAGE") {
        Some(path) => PathBuf::from(path),
        None => std::env::current_exe().map_err(|e| e.to_string())?,
    };
    let trusted = Trusted::read(&config_dir.join(TRUSTED));
    // Then mods may have changed that list, so nothing is accepted by it until the game closes.
    let late = session::game_running(game.build);
    let mut command = std::process::Command::new(exe);
    // In its own group, so it isn't closed along with the app or the terminal it's in.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut guard = command
        .arg(GUARD)
        .arg(&game.dir)
        .arg(config_dir.join(TRUSTED))
        .arg(FROM_INPUT)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start a modded game: {e}"))?;
    // On its own, because it can block until the guard reads it. The pipe stays open for as long
    // as there may be more to tell.
    let input = guard.stdin.take();
    let (news, told) = channel::<News>();
    std::thread::spawn(move || tell_guard(input?, early, told));
    let begun = Instant::now();
    while !session::taken_over(game) {
        let ended = guard.try_wait().is_ok_and(|s| s.is_some());
        if ended || begun.elapsed() > GUARD_TIME {
            let _ = guard.kill();
            let _ = guard.wait();
            return Err("The part of the manager that takes mods out after a game didn't start, so Defilade wasn't started with mods. A virus scanner may have stopped it.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // Takes notice when it ends. Until then Linux and Mac go on listing it.
    let ended = Arc::new(AtomicBool::new(false));
    let link = GuardLink {
        news,
        ended: ended.clone(),
        trusted,
    };
    if !late {
        *GUARD_LINK.lock().unwrap_or_else(|e| e.into_inner()) = Some(link);
    }
    std::thread::spawn(move || {
        let _ = guard.wait();
        ended.store(true, Ordering::Relaxed);
    });
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Page {
    Extender,
    Mods,
    Godot,
    /// This app on Nexus Mods.
    Nexus,
    /// This app on GitHub.
    GitHub,
}

#[tauri::command(async)]
fn open_page(app: AppHandle, page: Page) -> Result<()> {
    let url = match page {
        Page::Extender => EXTENDER_PAGE,
        Page::Mods => MODS_PAGE,
        Page::Godot => GODOT_PAGE,
        Page::Nexus => manager::NEXUS_PAGE,
        Page::GitHub => manager::GITHUB_PAGE,
    };
    open_in_browser(&app, url)
}

/// Keeps the window on the app's own page. A link dropped on it would otherwise open there on
/// some systems, where it could pass for the app.
fn stay_here<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("stay-here")
        .on_navigation(|_, url| {
            // Windows and Mac or Linux, in that order.
            url.host_str() == Some("tauri.localhost") || url.scheme() == "tauri"
        })
        .build()
}

/// The next line that the window sends to the guard. Nothing once the window is gone.
fn next_input() -> Option<Vec<u8>> {
    let mut line = Vec::new();
    let input = std::io::stdin().lock();
    let read = input.take(MAX_INPUT).read_until(b'\n', &mut line);
    read.is_ok_and(|n| n > 0).then_some(line)
}

/// Waits for what the window tells while the game runs.
fn hear_news() -> Receiver<News> {
    let (tell, news) = channel();
    std::thread::spawn(move || {
        while let Some(line) = next_input() {
            let Ok(said) = serde_json::from_slice(&line) else {
                continue;
            };
            if tell.send(said).is_err() {
                break;
            }
        }
    });
    news
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    if first.as_ref().is_some_and(|a| a == command::NAME) {
        let args: Vec<_> = args.map(|a| a.to_string_lossy().into_owned()).collect();
        std::process::exit(command::run(&args));
    }
    if first.as_ref().is_some_and(|a| a == mcp::NAME) {
        std::process::exit(mcp::run());
    }
    if first.as_ref().is_some_and(|a| a == mcp::NUMBERS) {
        let args: Vec<_> = args.map(|a| a.to_string_lossy().into_owned()).collect();
        std::process::exit(mcp::command(&args));
    }
    if first.as_ref().is_some_and(|a| a == PUT_BACK) {
        let settings = config_dir_without_app().map(|dir| read_settings_in(&dir));
        std::process::exit(match settings.ok().and_then(|s| find_game_with(&s)) {
            None => 0,
            Some(game) => match session::put_back_for_good(&game) {
                Ok(true) => 0,
                Ok(false) => STILL_OPEN,
                Err(_) => 1,
            },
        });
    }
    if first.as_ref().is_some_and(|a| a == LOOK_AFTER) {
        let done = config_dir_without_app().and_then(|dir| {
            let game = find_game_with(&read_settings_in(&dir));
            game.map_or(Ok(()), |g| {
                session::tidy(&g, || spawn_guard(&dir, &g, None))
            })
        });
        std::process::exit(i32::from(done.is_err()));
    }
    if first.is_some_and(|a| a == GUARD) {
        let done = args.next().map(|dir| {
            let accepted = args.next().map(PathBuf::from);
            let listens = args.next().is_some_and(|a| a == FROM_INPUT);
            let early = listens.then(next_input).flatten();
            let early = early.and_then(|line| serde_json::from_slice(&line).ok());
            let news = listens.then(hear_news);
            session::guard(dir.as_ref(), accepted.as_deref(), early, news)
        });
        std::process::exit(i32::from(!matches!(done, Some(Ok(())))));
    }
    #[cfg(feature = "github")]
    let arrived = {
        let mut args = std::env::args_os().skip(1);
        let outcome = match (args.next(), args.next()) {
            (Some(how), Some(work)) if how == upgrade::FINISH => {
                std::process::exit(i32::from(upgrade::finish(work.as_ref()).is_err()))
            }
            (Some(how), Some(work)) => upgrade::Outcome::read(&how.to_string_lossy(), work),
            _ => None,
        };
        Arrived(Mutex::new(outcome))
    };
    let start = config_dir_without_app().map(|dir| once::start(&dir));
    #[cfg(feature = "github")]
    let start = match start {
        Ok(once::Start::Only(only)) if std::env::args_os().len() == 1 && updating() => {
            // Not while waiting, or the new version would find that place taken.
            drop(only);
            wait_for_update();
            config_dir_without_app().map(|dir| once::start(&dir))
        }
        start => start,
    };
    let only = match start {
        Ok(once::Start::Only(only)) => Some(only),
        // An update has to see its new version open, or it takes that for broken.
        Ok(once::Start::Another) if std::env::args_os().len() == 1 => return,
        _ => None,
    };
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    // WebView2 contacts Microsoft on its own. The window needs nothing from the internet, so
    // this stops that. The first part is Tauri's default.
    #[cfg(windows)]
    for window in &mut context.config_mut().app.windows {
        let mut args = String::from(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
             --disable-background-networking --disable-component-update --disable-sync \
             --disable-domain-reliability --no-pings \
             --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE *.localhost\"",
        );
        // These take the place of what the system sets, so the tries in dev/music couldn't reach the
        // window. Never in a download, which is always a release build.
        let more = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS");
        if let (true, Ok(more)) = (cfg!(debug_assertions), more) {
            args = format!("{args} {more}");
        }
        window.additional_browser_args = Some(args);
    }
    let builder = tauri::Builder::default();
    #[cfg(feature = "github")]
    let builder = builder.manage(arrived);
    #[cfg(feature = "lobby-mods")]
    let builder = builder
        .plugin(lobby::toggle())
        .manage(lobby::back::Left::default());
    #[cfg(feature = "music")]
    let builder = builder
        .plugin(music::page())
        .manage(music::Adding::default());
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(stay_here())
        .manage(Busy::default())
        .manage(splash::Splash::default())
        .manage(Names::default())
        .manage(Editors::default())
        .manage(Early::default())
        .manage(Inspector::default())
        .setup(|app| {
            if let Some(only) = only {
                only.listen(app.handle().clone());
            }
            #[cfg(feature = "lobby-mods")]
            lobby::fresh::watch(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if once::hide(window, at_work, look_after) {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            load,
            check_extender,
            check_mods,
            keep_mod,
            check_files,
            trust_mod,
            check_manager,
            #[cfg(feature = "github")]
            update_manager,
            #[cfg(feature = "github")]
            update_outcome,
            set_check_updates,
            set_splash,
            #[cfg(feature = "music")]
            music::music,
            #[cfg(feature = "music")]
            music::music_add,
            #[cfg(feature = "music")]
            music::music_stop,
            #[cfg(feature = "music")]
            music::music_replace,
            #[cfg(feature = "music")]
            music::music_find,
            #[cfg(feature = "music")]
            music::music_show,
            #[cfg(feature = "music")]
            music::music_choose,
            #[cfg(feature = "music")]
            music::music_do,
            #[cfg(feature = "music")]
            music::music_listen,
            #[cfg(feature = "music")]
            music::music_cover,
            #[cfg(feature = "music")]
            music::music_look,
            #[cfg(feature = "music")]
            music::stations::station_do,
            #[cfg(feature = "music")]
            music::stations::station_paste,
            set_numbers,
            numbers_state,
            numbers,
            numbers_changes,
            export_numbers,
            numbers_setup,
            #[cfg(feature = "lobby-mods")]
            lobby::multiplayer_mods,
            #[cfg(feature = "lobby-mods")]
            lobby::set_multiplayer_mods,
            #[cfg(feature = "lobby-mods")]
            lobby::can_keep_mods,
            #[cfg(feature = "lobby-mods")]
            lobby::private_mods,
            #[cfg(feature = "lobby-mods")]
            lobby::set_private_mod,
            #[cfg(feature = "lobby-mods")]
            lobby::back::lobby_here,
            #[cfg(feature = "lobby-mods")]
            lobby::back::lobby_wanted,
            #[cfg(feature = "lobby-mods")]
            lobby::back::lobby_opened,
            #[cfg(feature = "lobby-mods")]
            lobby::back::lobby_leave,
            #[cfg(feature = "lobby-mods")]
            lobby::back::lobby_return,
            #[cfg(feature = "lobby-mods")]
            lobby::back::lobby_forget,
            #[cfg(feature = "lobby-mods")]
            lobby::back::lobby_use,
            mod_tags,
            changelog,
            open_mod_page,
            find_on_nexus,
            open_discord,
            choose_game,
            choose_mods,
            scan_mods,
            install_mods,
            new_downloads,
            removed_mods,
            look_at_removed,
            undo_update,
            put_back_mod,
            set_all_enabled,
            load_now,
            take_out,
            live_places,
            live_arrange,
            live_stays,
            live_stuck,
            remove,
            reorder,
            mod_settings,
            change_setting,
            reset_settings,
            mod_pages,
            mod_page,
            press_button,
            find_clashes,
            turn_off_part,
            move_key,
            undo_part,
            undo_key,
            set_switch,
            set_solo_battles,
            hide_problems,
            take_out_files,
            put_mods_back,
            hide_game_update,
            affected_mods,
            hide_affected,
            developer_names,
            developer_mode,
            scenario_list,
            lobby_list,
            scenario_wish,
            world_editor,
            choose_world_editor,
            edit_scenario,
            open_need_page,
            listed_downloads,
            closed_pages,
            snapshot_list,
            snapshot_ask,
            snapshot_delete,
            developer_reload_on_save,
            developer_find_mistakes,
            developer_work_on,
            developer_new_mod,
            developer_notes,
            developer_guide,
            developer_look,
            developer_link,
            developer_choose_godot,
            developer_check,
            developer_log,
            developer_reload,
            developer_open,
            developer_pack,
            preset_switch,
            preset_save,
            preset_add,
            preset_rename,
            preset_delete,
            list_saves,
            restore_saves,
            preset_add_list,
            preset_keep_list,
            preset_mods,
            preset_adopt,
            preset_forget,
            start_over,
            share_list,
            read_list,
            open_gone_page,
            open_mod,
            open_mods,
            open_page,
            play,
            stop_game,
            splash::splash_state,
            splash::splash_close,
            splash::splash_report
        ])
        .build(context)
        .expect("could not start Defilade Mod Management")
        .run(|_app, _event| {
            // A Mac doesn't start a program twice, but tells the one that is there.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                once::come_up(_app);
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_same_settings_without_a_window() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], super::IDENTIFIER);
    }

    /// Doesn't exist yet, like the settings folder at the first start.
    fn folder(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("dmm-settings-{name}-{}", std::process::id()))
    }

    #[test]
    fn unreadable_settings_keep_the_app_offline_and_stay() {
        let t = folder("unreadable");
        let file = t.join(super::SETTINGS);
        let online = || super::read_settings_in(&t).check_updates;
        let change = || super::change_settings_in(&file, |s| s.splash = false);
        // The first start.
        assert!(online());
        change().unwrap();
        assert!(online() && !super::read_settings_in(&t).splash);
        std::fs::write(&file, "{ damaged").unwrap();
        assert!(!online());
        // A folder stands for a file that something else holds.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(!online());
        assert!(change().is_err() && file.is_dir());
        std::fs::remove_dir_all(t).unwrap();
    }

    #[cfg(feature = "lobby-mods")]
    #[test]
    fn modded_lobbies_are_on_until_the_player_turns_them_off() {
        let t = folder("lobbies");
        let file = t.join(super::SETTINGS);
        let on = || super::read_settings_in(&t).multiplayer_mods;
        assert!(on());
        // 0.6.2 wrote this whenever any other option was changed.
        std::fs::create_dir_all(&t).unwrap();
        std::fs::write(&file, r#"{"splash":false,"multiplayer_mods":false}"#).unwrap();
        assert!(on());
        super::change_settings_in(&file, |s| s.multiplayer_mods = false).unwrap();
        super::change_settings_in(&file, |s| s.splash = true).unwrap();
        assert!(!on());
        std::fs::write(&file, "{ damaged").unwrap();
        assert!(!on());
        std::fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn changes_made_at_once_all_count() {
        let t = folder("at-once");
        let file = t.join(super::SETTINGS);
        std::thread::scope(|s| {
            for n in 0..20 {
                let file = &file;
                s.spawn(move || {
                    super::change_settings_in(file, |s| s.kept.push(n.to_string())).unwrap()
                });
            }
        });
        assert_eq!(super::read_settings_in(&t).kept.len(), 20);
        std::fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn searches_for_any_name_on_nexus_only() {
        let search = |name: &str| super::search_page(name).unwrap();
        let start = "https://www.nexusmods.com/games/defilade/mods?keyword=";
        assert_eq!(search("input_helper"), format!("{start}input+helper"));
        assert_eq!(
            search("a&b=c#d/../é"),
            format!("{start}a%26b%3Dc%23d%2F..%2F%C3%A9")
        );
        assert!(search(&"x".repeat(5000)).len() < 200);
    }
}
