//! The picture shown between pressing Play and Defilade's own window. It never takes the
//! focus, and the game can always go over it. Nothing waits for it, and if it can't be made,
//! the game starts all the same.

use dmm_core::game::Game;
use dmm_core::starting::{has_window, Start, Watch};
use dmm_core::{report, session};
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::webview::Color;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LABEL: &str = "splash";
const SIZE: (f64, f64) = (720.0, 405.0);
const STEP: Duration = Duration::from_millis(250);
/// Going through every process takes a while longer than looking for the window, so that
/// happens only once in this many steps.
const PROCESS_STEPS: u32 = 6;
/// How long the guard may take to write its report after the game closed.
const REPORT_LIMIT: Duration = Duration::from_secs(60);

/// What the picture says about the mods in this game.
#[derive(Clone, Serialize)]
pub struct Mods {
    /// The current preset, if the mods still match it.
    pub preset: Option<String>,
    pub on: usize,
}

struct Shown {
    begun: Instant,
    mods: Option<Mods>,
    start: Start,
    /// Steam has to update the game first.
    updating: bool,
    /// There is a report of this very game.
    report: bool,
}

/// The game being started, if any.
#[derive(Default)]
pub struct Splash(Mutex<Option<Shown>>);

#[derive(Serialize)]
pub struct View {
    /// Since Play was pressed.
    seconds: u64,
    /// Nothing for a game without mods.
    mods: Option<Mods>,
    updating: bool,
    failed: bool,
    /// How long the game was open before it closed again.
    lasted: Option<u64>,
    report: bool,
}

impl Splash {
    /// Does something with the game started at `begun`, unless another has taken its place.
    fn with(&self, begun: Instant, action: impl FnOnce(&mut Shown)) -> bool {
        let mut shown = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let shown = shown.as_mut().filter(|s| s.begun == begun);
        shown.map(action).is_some()
    }
}

/// Returns at once. The rest happens on a thread of its own.
pub fn show(app: &AppHandle, game: Game, mods: impl FnOnce() -> Option<Mods> + Send + 'static) {
    let app = app.clone();
    let (begun, since) = (Instant::now(), SystemTime::now());
    std::thread::spawn(move || {
        let splash = app.state::<Splash>();
        *splash.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Shown {
            begun,
            mods: mods(),
            start: Start::Waiting,
            updating: false,
            report: false,
        });
        // One that still shows how the last start failed is used again.
        let window = match app.get_webview_window(LABEL) {
            Some(window) => window,
            None => match open(&app) {
                Ok(window) => window,
                Err(_) => return,
            },
        };
        let _ = window.set_focusable(false);
        watch(&app, &game, begun, since);
    });
}

fn open(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let main = app.config().app.windows.first();
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("splash.html".into()))
        .title("Starting Defilade")
        .inner_size(SIZE.0, SIZE.1)
        .resizable(false)
        .decorations(false)
        .shadow(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .background_color(Color(0x15, 0x17, 0x1b, 0xff));
    // Windows of one app must agree on these, or the second one doesn't open.
    if let Some(args) = main.and_then(|w| w.additional_browser_args.as_deref()) {
        builder = builder.additional_browser_args(args);
    }
    builder = match middle(app) {
        Some((x, y)) => builder.position(x, y),
        None => builder.center(),
    };
    let window = builder.build()?;
    // Windows puts a window that isn't given the focus below the one that has it. This lifts
    // it to the top once, and doesn't keep it there.
    window.set_always_on_top(true)?;
    window.set_always_on_top(false)?;
    Ok(window)
}

/// Where the picture goes to be in the middle of the screen that the manager is on.
fn middle(app: &AppHandle) -> Option<(f64, f64)> {
    let screen = app.get_webview_window("main")?.current_monitor().ok()??;
    let (at, size, scale) = (screen.position(), screen.size(), screen.scale_factor());
    let from = |at: i32, size: u32, own: f64| (at as f64 + size as f64 / 2.0) / scale - own / 2.0;
    Some((
        from(at.x, size.width, SIZE.0),
        from(at.y, size.height, SIZE.1),
    ))
}

/// Closes the picture once the game is there, or lets it say that the game isn't coming.
fn watch(app: &AppHandle, game: &Game, begun: Instant, since: SystemTime) {
    let splash = app.state::<Splash>();
    let mut watch = Watch::default();
    let (mut turn, mut running, mut updating) = (0, false, false);
    // An update can take any time, so that doesn't count.
    let (mut updated, mut last) = (Duration::ZERO, Duration::ZERO);
    let start = loop {
        if turn % PROCESS_STEPS == 0 {
            running = session::game_running(game.build);
            updating = !running && !game.steam_is_done();
        }
        turn += 1;
        let now = begun.elapsed();
        if updating {
            updated += now - last;
        }
        last = now;
        let start = watch.look(now - updated, running, has_window());
        // Hidden by the person, or another start has taken over.
        if !splash.with(begun, |s| (s.start, s.updating) = (start, updating)) {
            return;
        }
        if start != Start::Waiting {
            break start;
        }
        std::thread::sleep(STEP);
    };
    if start == Start::Opened {
        close(app, begun);
        return;
    }
    // Its buttons can now be reached with the keyboard too.
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.set_focusable(true);
    }
    let since = since.duration_since(UNIX_EPOCH).unwrap_or_default();
    let failed = Instant::now();
    while failed.elapsed() < REPORT_LIMIT {
        let ended = report::last(game, &[]).map(|r| r.ended);
        let there = ended.is_some_and(|ended| ended >= since.as_secs());
        if !splash.with(begun, |s| s.report = there) || there {
            return;
        }
        std::thread::sleep(STEP);
    }
}

fn close(app: &AppHandle, begun: Instant) {
    let splash = app.state::<Splash>();
    let mut shown = splash.0.lock().unwrap_or_else(|e| e.into_inner());
    if shown.as_ref().is_none_or(|s| s.begun != begun) {
        return;
    }
    *shown = None;
    drop(shown);
    destroy(app);
}

fn destroy(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.destroy();
    }
}

#[tauri::command(async)]
pub fn splash_state(app: AppHandle, splash: State<Splash>) -> Option<View> {
    let shown = splash.0.lock().unwrap_or_else(|e| e.into_inner());
    let shown = shown.as_ref()?;
    let lasted = match shown.start {
        Start::Closed(lasted) => Some(lasted.as_secs()),
        _ => None,
    };
    Some(View {
        seconds: shown.begun.elapsed().as_secs(),
        mods: shown.mods.clone(),
        updating: shown.updating,
        failed: lasted.is_some() || shown.start == Start::NeverStarted,
        lasted,
        // The report opens in the manager's own window, which may be closed by now.
        report: shown.report && app.get_webview_window("main").is_some(),
    })
}

/// Closes the picture for this start.
pub fn hide(app: &AppHandle) {
    let splash = app.state::<Splash>();
    *splash.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    destroy(app);
}

#[tauri::command(async)]
pub fn splash_close(app: AppHandle) {
    hide(&app);
}

/// Shows the report of the game that didn't open, in the manager.
#[tauri::command(async)]
pub fn splash_report(app: AppHandle) -> Result<(), String> {
    let main = app.get_webview_window("main");
    let main = main.ok_or("The manager is closed")?;
    let shown = main
        .unminimize()
        .and_then(|()| main.set_focus())
        .and_then(|()| app.emit_to("main", "show-report", ()));
    hide(&app);
    shown.map_err(|e| e.to_string())
}
