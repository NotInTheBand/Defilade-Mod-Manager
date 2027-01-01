//! One window for each settings folder. Opening the manager again brings up the one that is there,
//! because two would answer each other's questions to the game. Closing the window while the game it
//! started runs only hides it: a new one couldn't add mods to that game any more.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Window};

const LOCK: &str = "window.lock";
/// Made by the second start, and deleted by the window once it has come up.
const SHOW: &str = "window.show";
const MAIN: &str = "main";
const LOOK_NOW: &str = "look-at-game";
const STEP: Duration = Duration::from_millis(250);
/// A window that hangs doesn't answer. Then a second one is better than none.
const PATIENCE: Duration = Duration::from_secs(4);
/// The game can be started again right after it closed, to come back to a lobby.
const LINGER: Duration = Duration::from_secs(15);
/// How often a hidden window is told to look at the game.
const LOOK: Duration = Duration::from_secs(5);
/// How long to go on trying to put everything back, should something hold on to a file.
const LONGEST: Duration = Duration::from_secs(600);

/// Holds the place of the only window until this program ends, however it ends.
pub struct Only {
    _lock: File,
    show: PathBuf,
}

pub enum Start {
    /// This is the only one.
    Only(Only),
    /// Another one was there and has come up.
    Another,
    /// It can't be told, or the other one doesn't answer.
    Unknown,
}

pub fn start(dir: &Path) -> Start {
    start_within(dir, PATIENCE)
}

fn start_within(dir: &Path, patience: Duration) -> Start {
    let show = dir.join(SHOW);
    let lock = fs::create_dir_all(dir).and_then(|()| {
        let mut how = File::options();
        how.create(true).write(true).truncate(false);
        how.open(dir.join(LOCK))
    });
    let Ok(lock) = lock else {
        return Start::Unknown;
    };
    match lock.try_lock() {
        Ok(()) => {
            let _ = fs::remove_file(&show);
            Start::Only(Only { _lock: lock, show })
        }
        Err(TryLockError::WouldBlock) => {
            if fs::write(&show, "").is_err() {
                return Start::Unknown;
            }
            let begun = Instant::now();
            while begun.elapsed() < patience {
                if !show.exists() {
                    return Start::Another;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = fs::remove_file(&show);
            Start::Unknown
        }
        Err(TryLockError::Error(_)) => Start::Unknown,
    }
}

impl Only {
    /// True once for each time that somebody tried to open the manager again.
    fn asked(&self) -> bool {
        self.show.exists() && fs::remove_file(&self.show).is_ok()
    }

    pub fn listen(self, app: AppHandle) {
        std::thread::spawn(move || loop {
            if self.asked() {
                come_up(&app);
            }
            std::thread::sleep(STEP);
        });
    }
}

pub fn come_up(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Hides the window instead of closing it if `needed` says so, and ends the program once it isn't
/// needed any more and hasn't come up again. `leave` is the last look before that, and says
/// whether everything is as it should be. True if the window stays.
pub fn hide(
    window: &Window,
    needed: fn(&AppHandle) -> bool,
    leave: fn(&AppHandle) -> bool,
) -> bool {
    if window.label() != MAIN || !needed(window.app_handle()) || window.hide().is_err() {
        return false;
    }
    let window = window.clone();
    std::thread::spawn(move || {
        let mut last = Instant::now();
        let mut in_use = last;
        let mut looked = last;
        while last.elapsed() < LINGER {
            std::thread::sleep(STEP);
            // Whoever closes it again starts another one of these.
            if window.is_visible().unwrap_or(true) {
                return;
            }
            // Browsers slow the clocks of a hidden page down to one look a minute. Mods that wait
            // for the end of a battle, or for the game to close, would miss it.
            if looked.elapsed() >= LOOK {
                looked = Instant::now();
                let _ = window.emit(LOOK_NOW, ());
            }
            let again = last.elapsed() >= LINGER
                && !needed(window.app_handle())
                && !leave(window.app_handle());
            if needed(window.app_handle()) {
                in_use = Instant::now();
                last = in_use;
            } else if again && in_use.elapsed() < LONGEST {
                last = Instant::now();
            }
        }
        window.app_handle().exit(0);
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_start_brings_up_the_first() {
        let t = std::env::temp_dir().join(format!("dmm-once-{}", std::process::id()));
        let dir = t.join("new");
        let Start::Only(only) = start(&dir) else {
            panic!("nobody else is there")
        };
        assert!(!only.asked());
        // It hangs, so the second one opens all the same and leaves nothing behind.
        let soon = Duration::from_millis(100);
        assert!(matches!(start_within(&dir, soon), Start::Unknown));
        assert!(!only.asked());
        let second = {
            let dir = dir.clone();
            std::thread::spawn(move || start(&dir))
        };
        // Longer than the second one waits before it gives up.
        let begun = Instant::now();
        while !only.asked() {
            assert!(begun.elapsed() < PATIENCE * 5, "nobody asked for the first");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(second.join().unwrap(), Start::Another));
        drop(only);
        assert!(matches!(start(&dir), Start::Only(_)));
        fs::remove_dir_all(t).unwrap();
    }
}
