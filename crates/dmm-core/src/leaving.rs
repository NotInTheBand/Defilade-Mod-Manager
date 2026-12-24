//! Hears that the computer shuts down or the player signs out, so that the guard can put
//! Defilade's own files back before it has to go. Otherwise Steam would start the game with mods
//! until somebody opened the manager again.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static ASKED: AtomicBool = AtomicBool::new(false);
/// If the computer is still on after this, it wasn't a shutdown, or somebody called it off.
const HURRY: Duration = Duration::from_secs(30);

/// Exists for as long as the shutdown should wait for this process.
pub struct Leaving {
    asked: Cell<Option<Instant>>,
}

impl Leaving {
    pub fn listen() -> Leaving {
        system::listen();
        Leaving {
            asked: Cell::new(None),
        }
    }

    /// Whether there are only seconds left.
    pub fn hurry(&self) -> bool {
        if ASKED.swap(false, Ordering::Relaxed) {
            self.asked.set(Some(Instant::now()));
        }
        self.asked.get().is_some_and(|at| at.elapsed() < HURRY)
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        system::done();
    }
}

/// The system asks with a signal, and ends what is left some time later.
#[cfg(unix)]
mod system {
    use super::{Ordering, ASKED};

    extern "C" fn heard(_: libc::c_int) {
        ASKED.store(true, Ordering::Relaxed);
    }

    pub fn listen() {
        let act = heard as extern "C" fn(libc::c_int) as libc::sighandler_t;
        for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
            // SAFETY: the handler only sets an atomic.
            unsafe { libc::signal(signal, act) };
        }
    }

    pub fn done() {}
}

/// Windows tells programs through their windows, so this has one that nobody sees.
#[cfg(windows)]
mod system {
    use super::{AtomicBool, Duration, Instant, Ordering, ASKED};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Shutdown::{
        ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy,
    };
    use windows_sys::Win32::System::Threading::SetProcessShutdownParameters;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, MSG,
        WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW,
    };

    static DONE: AtomicBool = AtomicBool::new(false);
    /// How long Windows is kept waiting. It lets the person shut down anyway.
    const PATIENCE: Duration = Duration::from_secs(10);
    /// Programs start with 0x280, and higher ones go first. So Defilade is closed before this.
    const AFTER_THE_GAME: u32 = 0x100;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    unsafe extern "system" fn hear(window: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match what {
            WM_QUERYENDSESSION => {
                let why = wide("Putting Defilade's own files back");
                // SAFETY: the window is ours, and the text ends with a zero.
                unsafe { ShutdownBlockReasonCreate(window, why.as_ptr()) };
                1
            }
            WM_ENDSESSION => {
                if w != 0 {
                    ASKED.store(true, Ordering::Relaxed);
                    // Windows may end this process as soon as this returns.
                    let begun = Instant::now();
                    while !DONE.load(Ordering::Relaxed) && begun.elapsed() < PATIENCE {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                // SAFETY: the window is ours.
                unsafe { ShutdownBlockReasonDestroy(window) };
                0
            }
            // SAFETY: these are what Windows handed over.
            _ => unsafe { DefWindowProcW(window, what, w, l) },
        }
    }

    pub fn listen() {
        DONE.store(false, Ordering::Relaxed);
        std::thread::spawn(|| {
            let name = wide("dmm-guard");
            // SAFETY: a class of zeros is valid, the names outlive the calls, and the window
            // belongs to this thread, which hears its messages.
            unsafe {
                SetProcessShutdownParameters(AFTER_THE_GAME, 0);
                let mut class: WNDCLASSW = std::mem::zeroed();
                class.lpfnWndProc = Some(hear);
                class.lpszClassName = name.as_ptr();
                RegisterClassW(&raw const class);
                let none = std::ptr::null_mut();
                let title = wide("Defilade Mod Management");
                let (name, title) = (name.as_ptr(), title.as_ptr());
                CreateWindowExW(
                    0,
                    name,
                    title,
                    0,
                    0,
                    0,
                    0,
                    0,
                    none,
                    none,
                    none,
                    std::ptr::null(),
                );
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&raw mut message, none, 0, 0) > 0 {
                    DispatchMessageW(&raw const message);
                }
            }
        });
    }

    pub fn done() {
        DONE.store(true, Ordering::Relaxed);
    }
}
