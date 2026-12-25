//! Starting the game with mods, and making sure it goes back to vanilla afterwards.
//!
//! The loader is only in the game folder while a modded game runs. A separate guard process
//! waits for the game to close and then takes it out, so closing or crashing the app or the
//! game doesn't matter. If the guard itself is cut short (say, by a power cut), `tidy` does
//! it the next time the app opens.

use crate::{
    accepted::Accepted,
    altered,
    beside::Beside,
    check::Trusted,
    closing, ctx, exits,
    extender::{self, Before, Status},
    files,
    game::{Build, Game},
    keys,
    later::{Later, Slow},
    leaving::Leaving,
    leftovers, live, mods, names, newest, numbers, report,
    saves::{self, LeftOut},
    Result,
};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime};
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind};

/// What the window tells the guard while a game runs, a line of JSON each. It comes through the
/// guard's standard input, because mods can change every file.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum News {
    /// The player accepted what these mods can do.
    Accepted(Trusted),
    /// The player added or updated this mod.
    Added(altered::Added),
}

/// Holds the id of the process that will put things back, and `SEEN` once the game was there.
const MARKER: &str = "dmm-session";
const SEEN: &str = "seen";
/// How long a guard waits for Steam to update the game before it starts.
const LONGEST_UPDATE: Duration = Duration::from_secs(60 * 60);
/// How long Steam gets before it can be asked again.
const ASK_AGAIN: Duration = Duration::from_secs(15);
/// Tells the guard that the person ended the game with the Stop button.
/// How the error begins if `play` stopped because of the saves. The window then offers to start
/// without a copy.
pub const NOT_COPIED: &str = "Your saves weren't copied.";
const STOPPED: &str = "dmm-stopped";
/// How long Play waits for a guard that is still putting things back.
const READY_LIMIT: Duration = Duration::from_secs(20);
/// How long the system gets to end the game.
const STOP_LIMIT: Duration = Duration::from_secs(10);

fn marker(game: &Game) -> Option<PathBuf> {
    extender::folder(game).map(|d| d.join(MARKER))
}

fn mark(game: &Game) -> Result<()> {
    mark_as(game, &std::process::id().to_string())
}

fn mark_as(game: &Game, text: &str) -> Result<()> {
    let path = marker(game).ok_or("DefiladeSE isn't installed")?;
    let mut written = write_mark(&path, text);
    // A virus scanner or another guard can be at it for a moment.
    for _ in 0..5 {
        if written.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        written = write_mark(&path, text);
    }
    ctx(written, "Could not start a modded game")
}

/// Whatever else is at this name makes way.
fn write_mark(path: &Path, text: &str) -> std::io::Result<()> {
    files::make_way(path)?;
    files::replace(path, |f| std::io::Write::write_all(f, text.as_bytes()))
}

fn is_game(arg: &OsStr, build: Build) -> bool {
    let arg = arg.to_string_lossy();
    let name = arg.rsplit(['/', '\\']).next().unwrap_or_default();
    match build {
        // Under Proton this also matches Steam's wrappers, which live as long as the game.
        Build::Windows => name.eq_ignore_ascii_case("Defilade.exe"),
        // Not just the name, because the game's folder is called Defilade too and is an
        // argument of the guard.
        Build::Mac => arg
            .rsplit_once("Defilade.app/Contents/MacOS/")
            .is_some_and(|(_, program)| program == name),
    }
}

pub fn game_running(build: Build) -> bool {
    !processes(build).is_empty()
}

/// When the oldest of the game's processes started, in seconds. 0 if the system doesn't say.
#[cfg(feature = "lobby-mods")]
pub(crate) fn running_since(build: Build) -> Option<u64> {
    processes(build).iter().map(|p| p.started).min()
}

struct Process {
    pid: u32,
    /// In seconds since 1970, or zero if the system won't tell.
    started: u64,
    /// Not one of Steam's wrappers around it.
    itself: bool,
}

/// Everything that means the game is running.
fn processes(build: Build) -> Vec<Process> {
    each_process(build, |p| Process {
        pid: p.pid().as_u32(),
        started: p.start_time(),
        itself: is_itself(p, build),
    })
}

fn is_itself(p: &sysinfo::Process, build: Build) -> bool {
    build == Build::Mac || is_game(p.name(), build)
}

fn each_process<T>(build: Build, look: impl FnMut(&sysinfo::Process) -> T) -> Vec<T> {
    let Ok(mut system) = System::new() else {
        return Vec::new();
    };
    let what = ProcessRefreshKind::nothing()
        .with_cmd(UpdateKind::Always)
        .with_exe(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    // Only the program itself counts, not something that was given its path. Steam's wrappers
    // under Proton do, because they live as long as the game.
    let args = match build {
        Build::Windows if cfg!(windows) => 1,
        Build::Windows => usize::MAX,
        Build::Mac => 1,
    };
    let there = system.processes().values();
    // One that has ended can stay listed until the program that started it takes notice.
    let there = there.filter(|p| p.status() != ProcessStatus::Zombie);
    let game = there.filter(|p| {
        is_game(p.name(), build)
            || p.exe().is_some_and(|e| is_game(e.as_os_str(), build))
            || p.cmd().iter().take(args).any(|a| is_game(a, build))
    });
    game.map(look).collect()
}

/// Ends a game with mods at once, such as one that is frozen. What wasn't saved is lost, so
/// only the person may ask for this. The guard then cleans up as after any game.
pub fn stop(game: &Game) -> Result<()> {
    let folder = extender::folder(game).filter(|_| guarded(game));
    let folder = folder.ok_or("No game with mods is running")?;
    if !game_running(game.build) {
        return Err("Defilade isn't running".into());
    }
    // First, because the guard may notice the end before this gets any further.
    // It is only for the report, so without it the game is stopped all the same.
    let _ = write_mark(&folder.join(STOPPED), "");
    if end_all(game.build, STOP_LIMIT) {
        return Ok(());
    }
    let _ = take_stopped(game);
    Err("Defilade didn't stop. Try Stop in Steam, or restart your computer.".into())
}

/// The game runs battles in processes of its own, so all of them have to go. Steam's wrappers
/// around it close by themselves. False if something is still there in the end.
fn end_all(build: Build, limit: Duration) -> bool {
    let begun = Instant::now();
    // Windows goes on listing a process that has ended while the guard holds a handle to it.
    let mut watcher = exits::Watcher::default();
    loop {
        let left = each_process(build, |p| {
            let runs = is_itself(p, build) && watcher.see(p.pid().as_u32(), p.start_time());
            runs && {
                p.kill();
                true
            }
        });
        if !left.contains(&true) {
            return true;
        }
        if begun.elapsed() > limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Whether the person stopped the game. Forgets it again.
fn take_stopped(game: &Game) -> bool {
    extender::folder(game).is_some_and(|d| fs::remove_file(d.join(STOPPED)).is_ok())
}

/// True while a guard, or an app about to start one, is looking after a modded game.
pub fn guarded(game: &Game) -> bool {
    let Some(pid) = holder(game).map(Pid::from_u32) else {
        return false;
    };
    let Ok(mut system) = System::new() else {
        return false;
    };
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
    );
    // The id may have been reused by some other program.
    let own = std::env::current_exe().ok();
    let own = own.as_deref().and_then(Path::file_name);
    system.process(pid).is_some_and(|p| {
        // The name alone can be cut short, or be that of what started an AppImage.
        let program = p.exe().and_then(Path::file_name).unwrap_or(p.name());
        pid.as_u32() == std::process::id() || is_manager(program, own)
    })
}

/// The process that will put things back.
fn holder(game: &Game) -> Option<u32> {
    let text = fs::read_to_string(marker(game)?).ok()?;
    text.split_whitespace().next()?.parse().ok()
}

fn seen_by_us() -> String {
    format!("{} {SEEN}", std::process::id())
}

/// Whether the game was there since the last Play, as far as the marker says.
fn seen(game: &Game) -> bool {
    let text = marker(game).and_then(|m| fs::read_to_string(m).ok());
    text.is_some_and(|t| t.split_whitespace().nth(1).is_some())
}

/// Whether the guard still waits for Steam to start the game. Afterwards it cleans up, and a game
/// that started just then could end up with half of what it needs.
pub fn waiting(game: &Game) -> bool {
    !seen(game) && guarded(game) && !game_running(game.build)
}

/// Steam can lose a start, such as when the player closes its question. `launch` asks it again
/// for the game that is `waiting`.
pub fn ask_again(game: &Game, launch: impl FnOnce() -> Result<()>) -> Result<()> {
    let path = marker(game).ok_or("DefiladeSE isn't installed")?;
    let asked = fs::metadata(&path).and_then(|m| m.modified()).ok();
    let since = asked.and_then(|t| t.elapsed().ok());
    if since.is_some_and(|s| s < ASK_AGAIN) {
        return Err("Defilade is starting. If it doesn't open, try again in a moment.".into());
    }
    // The guard then waits from now on. The text stays, because the guard may change it.
    let file = fs::File::options().write(true).open(&path);
    let _ = file.and_then(|f| f.set_modified(SystemTime::now()));
    launch()
}

/// Whether the guard this process started is at work. Only then can the game start with mods,
/// because nothing else would take them out again.
pub fn taken_over(game: &Game) -> bool {
    holder(game).is_some_and(|pid| pid != std::process::id())
}

/// Whether a program is this app. Its file name differs between the downloads, and people
/// can rename it, so `own`, the name this copy runs under, counts too.
fn is_manager(program: &OsStr, own: Option<&OsStr>) -> bool {
    let name = program.to_string_lossy().to_lowercase();
    let letters: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
    letters.starts_with("defilademodmanage") || own == Some(program)
}

/// Before a start. If the last game has only just closed, this waits until its guard has put
/// everything back. A guard that waits for Steam goes on doing so.
pub fn let_close(game: &Game) {
    close_within(game, READY_LIMIT);
}

fn close_within(game: &Game, limit: Duration) {
    let begun = Instant::now();
    while begun.elapsed() < limit && guarded(game) && !waiting(game) && !game_running(game.build) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn active(game: &Game) -> bool {
    guarded(game) || game_running(game.build)
}

/// Makes the game vanilla again if a modded run was cut short, or if DefiladeSE was
/// installed by hand. If the game is running with mods and nothing is looking after it,
/// `spawn_guard` starts a process that calls `guard`, which does this when it closes.
pub fn tidy(game: &Game, spawn_guard: impl FnOnce() -> Result<()>) -> Result<()> {
    tidy_when(game, game_running(game.build), spawn_guard)
}

fn tidy_when(game: &Game, running: bool, spawn_guard: impl FnOnce() -> Result<()>) -> Result<()> {
    if guarded(game) {
        return Ok(());
    }
    if !running {
        return restore(game);
    }
    // Without its folder there is no place to mark, so that waits until the game closes.
    if !extender::is_live(game) {
        return Ok(());
    }
    extender::adopt(game)?;
    // The game can close before the guard has looked. It mustn't wait for it to start then.
    mark_as(game, &seen_by_us())?;
    let started = spawn_guard();
    if let (Err(_), Some(m)) = (&started, marker(game)) {
        let _ = fs::remove_file(m);
    }
    started
}

/// Before the manager is uninstalled, because nobody comes back later to tidy up. False if the
/// game is open with mods, so that nothing could be put back.
pub fn put_back_for_good(game: &Game) -> Result<bool> {
    leave_for_good(game, game_running(game.build))
}

fn leave_for_good(game: &Game, running: bool) -> Result<bool> {
    if running && extender::is_live(game) {
        return Ok(false);
    }
    let_close(game);
    // A guard that still waits for Steam gives up without its marker, and leaves the rest to us.
    if let Some(marker) = marker(game) {
        let _ = fs::remove_file(marker);
    }
    // What is live then is ours, not a loader that somebody installed by hand.
    extender::disarm(game, false)?;
    restore(game).map(|()| true)
}

fn restore(game: &Game) -> Result<()> {
    let marker = marker(game);
    // With a marker, the loader in the game folder is one we put there, not a newer one.
    let ours = marker.as_ref().is_some_and(|m| m.is_file());
    extender::disarm(game, !ours)?;
    closing::clean(game);
    live::clean(game);
    #[cfg(feature = "lobby-mods")]
    crate::lobby::clean(game);
    leftovers::clear(game);
    if let Some(m) = marker {
        let _ = fs::remove_file(m);
    }
    Ok(())
}

/// Starts the game, with mods if DefiladeSE is installed. `spawn_guard` starts a process
/// that calls `guard`; `launch` asks Steam to start the game. The saves
/// are copied first if `copy` says so. Returns what that copy doesn't have.
pub fn play(
    game: &Game,
    copy: bool,
    spawn_guard: impl FnOnce() -> Result<()>,
    launch: impl FnOnce() -> Result<()>,
) -> Result<LeftOut> {
    if waiting(game) {
        return ask_again(game, launch).map(|()| LeftOut::default());
    }
    if active(game) {
        return Err(match game_running(game.build) {
            true => "Defilade is already running".into(),
            false => "Defilade has just closed. Try again in a few seconds.".into(),
        });
    }
    if extender::status(game) != Status::Installed {
        return launch().map(|()| LeftOut::default());
    }
    // First, so that a full disk stops this before anything else has changed.
    let left_out = if copy {
        copy_saves(game)?
    } else {
        LeftOut::default()
    };
    // Takes in a loader installed by hand. If the original is missing, mods still work.
    let _ = extender::disarm(game, true);
    let _ = take_stopped(game);
    mark(game)?;
    // Mods also run without it.
    let _ = closing::prepare(game);
    let _ = live::prepare(game);
    let _ = keys::renew(game);
    let started = extender::arm(game)
        .and_then(|()| spawn_guard())
        .and_then(|()| launch());
    if started.is_err() {
        let _ = restore(game);
    }
    started.map(|()| left_out)
}

/// Something like a virus scanner can lock a file for a moment, so this tries more than once.
fn copy_saves(game: &Game) -> Result<LeftOut> {
    let mut kept = saves::keep(game);
    for _ in 0..2 {
        if kept.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(400));
        kept = saves::keep(game);
    }
    kept.map_err(|e| format!("{NOT_COPIED} {e}"))
}

/// Waits for the game to start and close again, then makes it vanilla. `accepted` is the file
/// with what the person accepted for each mod, which mods mustn't change. `early` is from before
/// Play was pressed. `news` is what the window tells while the game runs.
pub fn guard(
    dir: &Path,
    accepted: Option<&Path>,
    early: Option<Slow>,
    news: Option<Receiver<News>>,
) -> Result<()> {
    // First, because the computer can also shut down while a guard that has ended is replaced.
    let leaving = Leaving::listen();
    let game = Game::at(dir).ok_or("Defilade isn't in that folder")?;
    // Before `play` hears from us and starts the game, so before any mod runs. Unless this
    // replaces a guard that has ended.
    let late = seen(&game) || game_running(game.build);
    let before = RefCell::new(Before::take(&game, late));
    let beside = RefCell::new(Beside::take(&game));
    let altered = RefCell::new(altered::Mods::take(&game));
    let later = Later::take(early);
    let accepted = accepted.map(|file| Accepted::new(file, late));
    let accepted = RefCell::new(accepted);
    let played = newest::lineup(&game, &mods::list(&game));
    match late {
        true => mark_as(&game, &seen_by_us())?,
        false => mark(&game)?,
    }
    // When the game started, and which version of it. Steam may update it before that.
    let first = OnceCell::new();
    // Whether another guard looks after this game, and was here before it.
    let second = Cell::new(false);
    let watcher = RefCell::new(exits::Watcher::default());
    let hear = || {
        for said in news.iter().flat_map(|n| n.try_iter()) {
            match said {
                News::Accepted(more) => {
                    if let Some(accepted) = accepted.borrow_mut().as_mut() {
                        accepted.add(more);
                    }
                }
                News::Added(added) => altered.borrow_mut().add(&game, added),
            }
        }
    };
    let running = || {
        // First, so that what the player accepted isn't taken for something a mod wrote.
        hear();
        let mut found = processes(game.build);
        let mut watcher = watcher.borrow_mut();
        found.retain(|p| !p.itself || watcher.see(p.pid, p.started));
        let since = found.iter().map(|p| p.started).min();
        if let Some(since) = since {
            let new = first.get().is_none();
            let since = if since > 0 { since } else { report::now() };
            first.get_or_init(|| {
                if let Some(before) = before.borrow_mut().as_mut() {
                    before.game_started(&game);
                }
                beside.borrow_mut().game_started(&game);
                (since, game.steam_build())
            });
            // Without its mark, a window starts another guard, which knows nothing from before
            // the game.
            if holder(&game) != Some(std::process::id()) {
                if late && guarded(&game) {
                    second.set(true);
                } else {
                    let _ = mark_as(&game, &seen_by_us());
                }
            } else if new {
                let _ = mark_as(&game, &seen_by_us());
            }
        }
        if let Some(accepted) = accepted.borrow_mut().as_mut() {
            accepted.look(since.is_some());
        }
        since.is_some()
    };
    let wanted = || {
        let there = marker(&game).is_some_and(|m| m.is_file());
        // Not being able to read it for a moment means nothing.
        there && holder(&game).is_none_or(|pid| pid == std::process::id())
    };
    let stopped = || late || extender::folder(&game).is_some_and(|d| d.join(STOPPED).is_file());
    let begun = Instant::now();
    let asked = || match game.steam_is_done() || begun.elapsed() > LONGEST_UPDATE {
        true => fs::metadata(marker(&game)?).ok()?.modified().ok(),
        // It downloads an update first, and starts the game after that.
        false => Some(SystemTime::now()),
    };
    wait_for_end(
        running,
        wanted,
        stopped,
        asked,
        || leaving.hurry(),
        Duration::from_secs(300),
        Duration::from_secs(2),
    );
    if first.get().is_none() && holder(&game).is_some() && !wanted() {
        return Ok(()); // Starting the game failed, and another guard has the next try.
    }
    // From here on, a game that Steam starts wouldn't have its mods.
    if wanted() {
        let _ = mark_as(&game, &seen_by_us());
    }
    let mut changed = Vec::new();
    let mut put_back = || {
        // On a drive that is gone, or being moved. Writing would make a second folder with only
        // these files, and the real one would keep its mods.
        if !game.dir.is_dir() {
            return Err("Defilade's folder is gone".into());
        }
        let mut before = before.borrow_mut();
        if let Some(before) = before.as_mut() {
            before.repair_library(&game, &mut changed)?;
        }
        extender::disarm(&game, false)?;
        match before.as_ref() {
            Some(before) => before.repair_rest(&game, &mut changed),
            None => Ok(()),
        }
    };
    let mut result = put_back();
    for _ in 0..15 {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
        result = put_back();
    }
    if second.get() {
        return result; // The one that was here before the game knows more and does the rest.
    }
    // Only now, because this reads what mods wrote and nothing in there may get in the way of
    // the above. The window goes on watching until the marker is gone.
    let stopped = take_stopped(&game);
    hear();
    if let Some((started, build)) = first.into_inner() {
        let loaded = live::loaded(&game);
        let _ = names::played(&game, build.as_deref());
        let _ = numbers::played(&game, build.as_deref());
        let mut beside = beside.borrow().changes(&game);
        beside
            .different
            .extend(before.into_inner().into_iter().flat_map(|b| b.left));
        beside.different.sort();
        beside.different.dedup();
        let seen = report::Seen {
            started,
            build,
            exits: watcher.into_inner().exits(game.build),
            played,
            stopped,
            changed,
            beside,
            altered: altered.borrow().changes(&game, &loaded),
            loaded,
            later: later.changes(started),
            accepted: accepted.into_inner().map(|a| a.changed).unwrap_or_default(),
        };
        let _ = report::record(&game, seen);
    }
    result.and_then(|()| restore(&game))
}

/// Without a `hurry`, because the computer shuts down, it looks once in every `step`.
/// `start_limit` is how long Steam may take to start the game before giving up. Until then it
/// also stops once this isn't `wanted` any more. It counts from when Steam was last `asked`. A
/// game that the person `stopped` did start, even if it was gone again before anyone here saw it.
fn wait_for_end(
    running: impl Fn() -> bool,
    wanted: impl Fn() -> bool,
    stopped: impl Fn() -> bool,
    asked: impl Fn() -> Option<SystemTime>,
    hurry: impl Fn() -> bool,
    start_limit: Duration,
    step: Duration,
) {
    let wait = |step: Duration| {
        let begun = Instant::now();
        while begun.elapsed() < step && !hurry() {
            std::thread::sleep(step.min(Duration::from_millis(50)));
        }
        // Each look goes through all processes, so not without a break.
        std::thread::sleep(step.min(Duration::from_millis(200)));
    };
    let mut begun = Instant::now();
    let mut last = asked();
    while !running() && !stopped() {
        let now = asked();
        if now != last {
            (begun, last) = (Instant::now(), now);
        }
        if begun.elapsed() > start_limit || !wanted() || hurry() {
            return;
        }
        // A game that crashes at once is only there for a moment.
        wait(step / 4);
    }
    // The game can close and reopen itself, so wait until it has stayed closed. It won't come
    // back if the computer shuts down.
    let mut quiet = 0;
    while quiet < 3 {
        wait(step);
        quiet = match running() {
            true => 0,
            false if hurry() => 3,
            false => quiet + 1,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extender::{DLL, EXTENDER_FOLDER, MAC_DYLIB, MAC_FRAMEWORKS};
    use crate::mods::tests::{game, mac_game};

    const LOADER: &str = "DefiladeSE -> libsentry_orig";

    /// A game with DefiladeSE installed by hand, the way its own guide describes.
    fn by_hand(dir: &Path) -> Game {
        let g = game(dir);
        fs::create_dir_all(g.mod_roots[0].join(EXTENDER_FOLDER)).unwrap();
        fs::write(dir.join(DLL), LOADER).unwrap();
        fs::write(dir.join("libsentry_orig.dll"), "game").unwrap();
        g
    }

    fn live(g: &Game) -> String {
        fs::read_to_string(g.dir.join(DLL)).unwrap()
    }

    #[test]
    fn is_vanilla_except_while_playing() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        restore(&g).unwrap();
        assert_eq!(live(&g), "game");
        assert_eq!(extender::status(&g), Status::Installed);

        let helper = g.mod_roots[0].join(closing::FOLDER);
        // A Steam update in between must survive the round trip.
        fs::write(t.path().join(DLL), "game v2").unwrap();
        play(
            &g,
            true,
            || Ok(()),
            || {
                assert_eq!(live(&g), LOADER);
                assert!(helper.is_dir());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(live(&g), LOADER);
        assert!(guarded(&g));
        restore(&g).unwrap();
        assert_eq!(live(&g), "game v2");
        assert!(!helper.exists());
        assert!(!guarded(&g));
    }

    #[test]
    fn looks_after_a_game_that_was_already_running_with_mods() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        let guards = Cell::new(0);
        let spawn = || {
            guards.set(guards.get() + 1);
            Ok(())
        };
        assert!(tidy_when(&g, true, || Err("no guard".into())).is_err());
        for _ in 0..2 {
            tidy_when(&g, true, spawn).unwrap();
            assert_eq!((live(&g).as_str(), guards.get()), (LOADER, 1));
        }
        // What the guard does once the game has closed.
        restore(&g).unwrap();
        assert_eq!(live(&g), "game");
        assert_eq!(extender::status(&g), Status::Installed);
        tidy_when(&g, true, || panic!("already vanilla")).unwrap();
    }

    #[test]
    fn uninstalling_leaves_the_game_as_steam_made_it() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        restore(&g).unwrap();
        play(&g, false, || Ok(()), || Ok(())).unwrap();
        assert_eq!(leave_for_good(&g, true), Ok(false));
        assert!(live(&g) == LOADER && guarded(&g));
        // Steam never started it.
        assert_eq!(leave_for_good(&g, false), Ok(true));
        assert!(live(&g) == "game" && !guarded(&g));
        assert_eq!(leave_for_good(&g, true), Ok(true));
    }

    #[test]
    fn a_new_guard_does_not_wait_for_a_game_that_has_closed() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        for name in ["Defilade.exe", "Defilade.pck"] {
            fs::write(g.dir.join(name), "").unwrap();
        }
        tidy_when(&g, true, || Ok(())).unwrap();
        assert!(!waiting(&g));
        let begun = Instant::now();
        guard(&g.dir, None, None, None).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(60));
        assert_eq!(live(&g), "game");
        assert!(!guarded(&g));
    }

    #[test]
    fn goes_back_to_vanilla_when_starting_fails() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        assert!(play(&g, true, || Err("no guard".into()), || Ok(())).is_err());
        assert_eq!(live(&g), "game");
        assert!(play(&g, true, || Ok(()), || Err("no Steam".into())).is_err());
        assert_eq!(live(&g), "game");
        assert!(!guarded(&g));
    }

    #[test]
    fn recovers_after_the_guard_was_cut_short() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        play(&g, true, || Ok(()), || Ok(())).unwrap();
        // No process has this id.
        fs::write(marker(&g).unwrap(), "4294967290").unwrap();
        assert!(!guarded(&g));
        restore(&g).unwrap();
        assert_eq!(live(&g), "game");
    }

    /// The program's file name in every download: from the installer and the .deb, and in the
    /// AppImage and the Mac app, then from the Windows .zip that `.github/nexus-zip.py` packs.
    const PROGRAMS: [&str; 2] = ["defilade-mod-manager", "Defilade Mod Management"];

    #[test]
    fn the_guard_counts_under_every_name_the_app_has() {
        let t = tempfile::tempdir().unwrap();
        for (name, ours) in PROGRAMS
            .map(|n| (n, true))
            .into_iter()
            .chain([("Steam", false)])
        {
            let g = by_hand(&t.path().join(name).join("game"));
            restore(&g).unwrap();
            play(&g, true, || Ok(()), || Ok(())).unwrap();
            // A real process, because each system has its own way of naming them.
            let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
            let program = t.path().join(name).join(file);
            fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
            let mut guard = std::process::Command::new(&program)
                .args(["--ignored", "--exact", "session::tests::stays_open"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            // Until it runs, Linux can still show it as this program.
            let out = guard.stdout.as_mut().unwrap();
            std::io::Read::read_exact(out, &mut [0]).unwrap();
            fs::write(marker(&g).unwrap(), guard.id().to_string()).unwrap();
            let counted = guarded(&g);
            // What the window does while the game is still starting.
            let tidied = tidy_when(&g, false, || panic!("nothing to look after"));
            let now = live(&g);
            guard.kill().unwrap();
            guard.wait().unwrap();
            tidied.unwrap();
            assert_eq!((counted, now == LOADER), (ours, ours), "{name}");
        }
    }

    #[test]
    #[ignore = "stands in for the guard in another test"]
    fn stays_open() {
        let _ = std::io::stdin().read_line(&mut String::new());
    }

    #[test]
    fn knows_a_renamed_copy_of_itself() {
        let is = |name: &str, own: &str| is_manager(OsStr::new(name), Some(OsStr::new(own)));
        assert!(is("Defilade Mod Management (1).exe", "x.exe"));
        assert!(is("mods.exe", "mods.exe"));
        assert!(!is("mods.exe", "x.exe") && !is("Defilade.exe", "x.exe"));
    }

    #[test]
    fn never_loses_the_loader_or_another_mods_file() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        fs::remove_file(t.path().join("libsentry_orig.dll")).unwrap();
        assert!(restore(&g).is_err());
        assert_eq!(live(&g), LOADER);

        restore(&by_hand(t.path())).unwrap();
        fs::write(t.path().join(DLL), "other mod -> libsentry_orig").unwrap();
        restore(&g).unwrap();
        assert!(play(&g, true, || Ok(()), || Ok(())).is_err());
        assert_eq!(live(&g), "other mod -> libsentry_orig");
    }

    #[test]
    fn copies_the_saves_before_mods_can_touch_them() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        let save = t.path().join("user/campaigns/front.json");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        fs::write(&save, "before").unwrap();
        let launch = || {
            fs::write(&save, "spoiled by a mod").unwrap();
            Ok(())
        };
        play(&g, true, || Ok(()), launch).unwrap();
        // The game counts as starting until the guard is done.
        let v = saves::view(&g).unwrap();
        let undo = || saves::restore(&g, &v.copies[0].id, &[saves::Kind::Campaign], &v.seen);
        assert!(undo().is_err());
        restore(&g).unwrap();
        undo().unwrap();
        assert_eq!(fs::read_to_string(&save).unwrap(), "before");
    }

    #[test]
    fn leaves_the_mac_app_as_steam_installed_it() {
        let t = tempfile::tempdir().unwrap();
        let g = mac_game(t.path());
        let frameworks = t.path().join(MAC_FRAMEWORKS);
        let (live, original) = (
            frameworks.join(MAC_DYLIB),
            frameworks.join("libsentry_orig.macos.release.dylib"),
        );
        let read = |p: &Path| fs::read_to_string(p).unwrap();

        // Installed by hand, the way DefiladeSE's page describes.
        fs::create_dir_all(g.mod_roots[0].join(EXTENDER_FOLDER)).unwrap();
        fs::rename(&live, &original).unwrap();
        fs::write(&live, LOADER).unwrap();
        assert_eq!(extender::status(&g), Status::Installed);
        restore(&g).unwrap();
        assert_eq!((read(&live).as_str(), original.exists()), ("game", false));
        assert_eq!(extender::status(&g), Status::Installed);

        // The same, but found while the game is already running with mods.
        fs::rename(&live, &original).unwrap();
        fs::write(&live, LOADER).unwrap();
        let spawned = Cell::new(false);
        let spawn = || {
            spawned.set(true);
            Ok(())
        };
        tidy_when(&g, true, spawn).unwrap();
        assert!(spawned.get() && guarded(&g));
        assert_eq!(read(&live), LOADER);
        restore(&g).unwrap();
        assert_eq!((read(&live).as_str(), original.exists()), ("game", false));

        play(
            &g,
            true,
            || Ok(()),
            || {
                assert_eq!(
                    (read(&live), read(&original)),
                    (LOADER.into(), "game".into())
                );
                Ok(())
            },
        )
        .unwrap();
        // Steam can update the game while the loader is in place.
        fs::write(&live, "game v2").unwrap();
        restore(&g).unwrap();
        assert_eq!(
            (read(&live).as_str(), original.exists()),
            ("game v2", false)
        );

        assert!(play(&g, true, || Ok(()), || Err("no Steam".into())).is_err());
        assert_eq!(
            (read(&live).as_str(), original.exists()),
            ("game v2", false)
        );

        // That step of the guide is optional, so the original can be gone.
        fs::write(&live, LOADER).unwrap();
        assert!(restore(&g).is_err());
        assert_eq!(read(&live), LOADER);
    }

    #[test]
    fn waits_through_a_restart_and_gives_up_on_a_failed_start() {
        let ms = Duration::from_millis;
        let step = Cell::new(0);
        let running = || {
            step.set(step.get() + 1);
            matches!(step.get(), 3..=5 | 7..=9)
        };
        let never = || false;
        wait_for_end(running, || true, never, || None, no_hurry, ms(5000), ms(1));
        assert_eq!(step.get(), 12);
        wait_for_end(never, || true, never, || None, no_hurry, ms(5), ms(1));
        wait_for_end(never, never, never, || None, no_hurry, ms(60_000), ms(1));
    }

    #[test]
    fn steam_can_be_asked_again_until_the_game_was_there() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        restore(&g).unwrap();
        let asked = Cell::new(0);
        let ask = || {
            asked.set(asked.get() + 1);
            Ok(())
        };
        play(&g, false, || Ok(()), ask).unwrap();
        assert!(waiting(&g));
        let again = play(&g, false, || panic!("a second guard"), ask);
        assert!(again.unwrap_err().contains("is starting"));
        let file = marker(&g).unwrap();
        let old = SystemTime::now() - Duration::from_secs(60);
        let set = |t| fs::File::options().write(true).open(&file)?.set_modified(t);
        set(old).unwrap();
        play(&g, false, || panic!("a second guard"), ask).unwrap();
        assert_eq!(asked.get(), 2);
        // The guard waits from then on, and may still clean up.
        assert!(fs::metadata(&file).unwrap().modified().unwrap() > old);
        assert!(guarded(&g));

        mark_as(&g, &seen_by_us()).unwrap();
        set(old).unwrap();
        assert!(guarded(&g) && !waiting(&g));
        let closed = play(&g, false, || Ok(()), ask);
        assert!(closed.unwrap_err().contains("just closed"));
        assert_eq!(asked.get(), 2);
    }

    #[test]
    fn a_start_waits_for_the_last_game_to_be_put_away() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        let ms = Duration::from_millis;
        let within = |limit| {
            let begun = Instant::now();
            close_within(&g, ms(limit));
            begun.elapsed()
        };
        assert!(within(5000) < ms(2000));
        // Steam hasn't started it yet.
        mark(&g).unwrap();
        assert!(within(5000) < ms(2000));

        mark_as(&g, &seen_by_us()).unwrap();
        assert!(within(300) >= ms(300));
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(ms(200));
                fs::remove_file(marker(&g).unwrap()).unwrap();
            });
            assert!((ms(200)..ms(5000)).contains(&within(10_000)));
        });
    }

    #[test]
    fn asking_again_gives_steam_the_whole_time_again() {
        let ms = Duration::from_millis;
        let begun = Instant::now();
        let asked = || {
            let second = u64::from(begun.elapsed() > ms(100));
            Some(SystemTime::UNIX_EPOCH + ms(second))
        };
        wait_for_end(|| false, || true, || false, asked, no_hurry, ms(200), ms(1));
        assert!(begun.elapsed() >= ms(300));
    }

    fn no_hurry() -> bool {
        false
    }

    #[test]
    fn hurries_when_the_computer_shuts_down() {
        let ms = Duration::from_millis;
        let (begun, long) = (Instant::now(), ms(20_000));
        let running = || begun.elapsed() < ms(300);
        let hurry = || begun.elapsed() > ms(100);
        wait_for_end(running, || true, || false, || None, hurry, long, long);
        assert!((ms(300)..ms(5000)).contains(&begun.elapsed()));
        // The game never started.
        wait_for_end(|| false, || true, || false, || None, || true, long, long);
        assert!(begun.elapsed() < ms(10_000));
    }

    #[test]
    fn a_stop_right_after_the_start_ends_the_wait() {
        let ms = Duration::from_millis;
        let begun = Instant::now();
        wait_for_end(
            || false,
            || true,
            || true,
            || None,
            no_hurry,
            ms(60_000),
            ms(1),
        );
        assert!(begun.elapsed() < ms(30_000));
        // Should the game come back all the same, this still waits for its end.
        let step = Cell::new(0);
        let running = || {
            step.set(step.get() + 1);
            matches!(step.get(), 3..=5)
        };
        wait_for_end(
            running,
            || true,
            || true,
            || None,
            no_hurry,
            ms(60_000),
            ms(1),
        );
        assert_eq!(step.get(), 8);
    }

    #[test]
    fn a_stop_the_guard_only_heard_of_still_cleans_up() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        for name in ["Defilade.exe", "Defilade.pck"] {
            fs::write(g.dir.join(name), "").unwrap();
        }
        let begun = Instant::now();
        play(
            &g,
            true,
            || {
                let dir = g.dir.clone();
                std::thread::spawn(move || guard(&dir, None, None, None));
                Ok(())
            },
            || Ok(()),
        )
        .unwrap();
        // The game came and went between two looks of the guard.
        fs::write(extender::folder(&g).unwrap().join(STOPPED), "").unwrap();
        while guarded(&g) {
            assert!(begun.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(live(&g), "game");
        assert!(!take_stopped(&g));
    }

    #[test]
    fn recognises_the_game_process() {
        let yes = [
            "Defilade.exe",
            "/games/Defilade/Defilade.exe",
            "Z:\\g\\Defilade.exe",
        ];
        assert!(yes.iter().all(|a| is_game(OsStr::new(a), Build::Windows)));
        let no = [
            "defilade-mod-manager.exe",
            "/games/Defilade",
            "NotDefilade.exe",
        ];
        assert!(!no.iter().any(|a| is_game(OsStr::new(a), Build::Windows)));

        let mac = "/Users/a/Library/Application Support/Steam/steamapps/common/Defilade";
        let yes = format!("{mac}/Defilade.app/Contents/MacOS/Defilade");
        assert!(is_game(OsStr::new(&yes), Build::Mac));
        // The guard is started with the game's folder.
        assert!(!is_game(OsStr::new(mac), Build::Mac));
    }

    #[test]
    fn stops_only_a_game_it_looks_after() {
        let t = tempfile::tempdir().unwrap();
        let g = by_hand(t.path());
        assert!(stop(&g).is_err());
        play(&g, true, || Ok(()), || Ok(())).unwrap();
        // Marked by this test, but there is no game to end.
        assert!(stop(&g).is_err() && !take_stopped(&g));

        // A stop that the guard never got to see mustn't count for the next game.
        restore(&g).unwrap();
        fs::write(extender::folder(&g).unwrap().join(STOPPED), "").unwrap();
        play(&g, true, || Ok(()), || Ok(())).unwrap();
        assert!(!take_stopped(&g));
    }
}
