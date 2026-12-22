//! Tells when a game that was just started is there to be seen, or isn't coming.
//!
//! The process shows up some time before its window. Only Windows lets us look for the window,
//! so elsewhere a game that stays open for a moment counts as opened.

use std::time::Duration;

/// How long Steam may take to start the game. The guard gives up after the same time.
const START_LIMIT: Duration = Duration::from_secs(300);
/// After this long without a window, it must have one that we can't see.
const WINDOW_LIMIT: Duration = Duration::from_secs(180);
/// Where windows can't be looked for.
const SETTLED: Duration = Duration::from_secs(3);
/// The game can close and reopen itself, so it has to stay closed.
const GONE: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start {
    Waiting,
    Opened,
    /// It closed again after this long.
    Closed(Duration),
    NeverStarted,
}

#[derive(Default)]
pub struct Watch {
    /// When the process was first and last seen, counted from the start.
    seen: Option<(Duration, Duration)>,
}

impl Watch {
    /// `at` is the time since the game was asked for. `window` is what `has_window` says.
    pub fn look(&mut self, at: Duration, running: bool, window: Option<bool>) -> Start {
        if window == Some(true) {
            return Start::Opened;
        }
        if running {
            let first = self.seen.map_or(at, |(first, _)| first);
            self.seen = Some((first, at));
            let limit = if window.is_some() {
                WINDOW_LIMIT
            } else {
                SETTLED
            };
            return if at - first >= limit {
                Start::Opened
            } else {
                Start::Waiting
            };
        }
        match self.seen {
            Some((first, last)) if at - last >= GONE => Start::Closed(last - first),
            None if at >= START_LIMIT => Start::NeverStarted,
            _ => Start::Waiting,
        }
    }
}

/// Whether Defilade shows a window. Nothing where that can't be found out.
#[cfg(not(windows))]
pub fn has_window() -> Option<bool> {
    None
}

/// Whether Defilade shows a window. Nothing where that can't be found out.
#[cfg(windows)]
pub fn has_window() -> Option<bool> {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };

    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: Windows hands over a window, and `found` is the bool below, which outlives this.
        unsafe {
            if IsWindowVisible(window) == 0 {
                return 1;
            }
            let mut area: RECT = std::mem::zeroed();
            GetWindowRect(window, &mut area);
            // Programs also keep tiny windows that nobody is meant to see.
            let big = area.right - area.left >= 200 && area.bottom - area.top >= 100;
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            if (big || IsIconic(window) != 0) && is_defilade(pid) {
                *(found as *mut bool) = true;
                return 0;
            }
        }
        1
    }
    let mut found = false;
    // SAFETY: `each` only uses the pointer during this call.
    unsafe { EnumWindows(Some(each), &raw mut found as LPARAM) };
    Some(found)
}

#[cfg(windows)]
fn is_defilade(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the handle is closed here, and `length` is the size of `path`.
    let known = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let known = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length);
        CloseHandle(process);
        known != 0
    };
    let path = String::from_utf16_lossy(&path[..length as usize]);
    let name = path.rsplit('\\').next().unwrap_or_default();
    known && name.eq_ignore_ascii_case("Defilade.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn waits_for_the_window() {
        let mut w = Watch::default();
        assert_eq!(w.look(secs(1), false, Some(false)), Start::Waiting);
        assert_eq!(w.look(secs(20), true, Some(false)), Start::Waiting);
        assert_eq!(w.look(secs(90), true, Some(false)), Start::Waiting);
        assert_eq!(w.look(secs(91), true, Some(true)), Start::Opened);
    }

    #[test]
    fn gives_up_on_a_window_it_cannot_see() {
        let mut w = Watch::default();
        w.look(secs(10), true, Some(false));
        assert_eq!(w.look(secs(189), true, Some(false)), Start::Waiting);
        assert_eq!(w.look(secs(190), true, Some(false)), Start::Opened);
    }

    #[test]
    fn goes_by_the_process_where_windows_cannot_be_found() {
        let mut w = Watch::default();
        assert_eq!(w.look(secs(10), true, None), Start::Waiting);
        assert_eq!(w.look(secs(13), true, None), Start::Opened);
    }

    #[test]
    fn tells_a_restart_from_a_game_that_closed() {
        let mut w = Watch::default();
        w.look(secs(10), true, Some(false));
        w.look(secs(48), true, Some(false));
        assert_eq!(w.look(secs(52), false, Some(false)), Start::Waiting);
        assert_eq!(w.look(secs(53), true, Some(false)), Start::Waiting);
        assert_eq!(w.look(secs(58), false, Some(false)), Start::Waiting);
        assert_eq!(
            w.look(secs(59), false, Some(false)),
            Start::Closed(secs(43))
        );
    }

    #[test]
    fn notices_that_steam_never_started_it() {
        let mut w = Watch::default();
        assert_eq!(w.look(secs(299), false, None), Start::Waiting);
        assert_eq!(w.look(secs(300), false, None), Start::NeverStarted);
    }

    #[test]
    #[cfg(windows)]
    fn can_look_for_windows() {
        assert!(has_window().is_some());
        assert!(!is_defilade(std::process::id()));
    }
}
