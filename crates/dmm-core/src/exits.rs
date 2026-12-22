//! How the game's processes ended. Some crashes, such as one while the game is closing,
//! leave nothing in any log, but the exit code still gives them away.
//!
//! Steam starts the game, so its processes aren't our children and the usual way to get an
//! exit code doesn't work. Every system has another one, as long as we start watching while
//! the process still runs:
//! - Windows: a handle to the process.
//! - Mac: `NOTE_EXITSTATUS`, which works for any process we are allowed to signal.
//! - Linux: a pidfd, from kernel 6.15 on. Before that only the parent can know.

use crate::game::Build;

/// What a process ended with.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Exit {
    pub crashed: bool,
    /// For the report, as the system gives it.
    pub code: String,
}

/// Follows processes from when they are first seen until they are gone.
#[derive(Default)]
pub(crate) struct Watcher(Vec<Watched>);

struct Watched {
    pid: u32,
    started: u64,
    /// Nothing if the system won't tell us about this one.
    process: Option<system::Process>,
}

impl Watcher {
    /// Takes note of a running process. False if it has in fact ended: Windows can go on
    /// listing one while someone holds a handle to it, as we do.
    pub fn see(&mut self, pid: u32, started: u64) -> bool {
        let known = |w: &&Watched| w.pid == pid && w.started == started;
        if let Some(w) = self.0.iter().find(known) {
            return !w.process.as_ref().is_some_and(|p| p.ended());
        }
        let process = system::Process::open(pid);
        self.0.push(Watched {
            pid,
            started,
            process,
        });
        true
    }

    /// How each of them ended, as far as the system tells.
    pub fn exits(self, build: Build) -> Vec<Exit> {
        let ended = self.0.into_iter().filter_map(|w| w.process?.exit(build));
        ended.collect()
    }
}

/// Windows ends a program that crashes with the number of what went wrong.
#[cfg(any(windows, test))]
fn from_windows(code: u32) -> Exit {
    let what = match code {
        0x8000_0003 => "breakpoint",
        0xC000_0005 => "access violation",
        0xC000_001D => "illegal instruction",
        0xC000_0094 => "division by zero",
        0xC000_00FD => "stack overflow",
        0xC000_0374 => "heap corruption",
        0xC000_0409 => "stopped itself after a fatal error",
        // What C's `abort` uses.
        3 => "aborted",
        // Ctrl+C, and Windows shutting down.
        0xC000_013A | 0xC000_026B => "",
        // Small negative numbers are a program's own choice.
        0x8000_0000..0xFFFF_0000 => "crash",
        _ => "",
    };
    let number = match code < 0x8000_0000 {
        true => code.to_string(),
        false => format!("0x{code:08X}"),
    };
    Exit {
        crashed: !what.is_empty(),
        code: match what {
            "" => number,
            what => format!("{number}, {what}"),
        },
    }
}

/// How Unix systems pack an exit code or a signal in one number.
#[cfg(unix)]
fn from_unix(status: i32, build: Build) -> Exit {
    if libc::WIFSIGNALED(status) {
        let signal = libc::WTERMSIG(status);
        let what = match signal {
            libc::SIGSEGV => "SIGSEGV",
            libc::SIGABRT => "SIGABRT",
            libc::SIGBUS => "SIGBUS",
            libc::SIGILL => "SIGILL",
            libc::SIGFPE => "SIGFPE",
            libc::SIGTRAP => "SIGTRAP",
            // Someone stopped it, for example with Steam's Stop button.
            _ => "",
        };
        let code = format!("signal {signal} {what}").trim_end().to_string();
        return Exit {
            crashed: !what.is_empty(),
            code,
        };
    }
    let code = libc::WEXITSTATUS(status);
    let what = match (build, code) {
        // Wine passes on only the last two digits of what Windows would give. The game
        // itself ends with 0 or 1.
        (Build::Windows, 0x03) => "aborted or breakpoint",
        (Build::Windows, 0x05) => "access violation",
        (Build::Windows, 0x09) => "stopped itself after a fatal error",
        (Build::Windows, 0x1D) => "illegal instruction",
        (Build::Windows, 0x74) => "heap corruption",
        (Build::Windows, 0x94) => "division by zero",
        (Build::Windows, 0xFD) => "stack overflow",
        _ => "",
    };
    Exit {
        crashed: !what.is_empty(),
        code: match what {
            "" => code.to_string(),
            what => format!("0x{code:02X} from Proton, {what}"),
        },
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE,
    };

    pub struct Process(OwnedHandle);

    impl Process {
        pub fn open(pid: u32) -> Option<Process> {
            let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
            // SAFETY: no pointers go in, and a handle that isn't null is ours to close.
            unsafe {
                let handle = OpenProcess(access, 0, pid);
                (!handle.is_null()).then(|| Process(OwnedHandle::from_raw_handle(handle)))
            }
        }

        pub fn ended(&self) -> bool {
            // SAFETY: the handle is open for as long as `self` exists.
            unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_OBJECT_0 }
        }

        pub fn exit(self, _: Build) -> Option<Exit> {
            let mut code = 0;
            // SAFETY: as above, and `code` outlives the call.
            let told = unsafe { GetExitCodeProcess(self.0.as_raw_handle(), &mut code) } != 0;
            (told && self.ended()).then(|| from_windows(code))
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::ptr::{null, null_mut};

    /// A queue that gets one message, when the process ends.
    pub struct Process(OwnedFd);

    impl Process {
        pub fn open(pid: u32) -> Option<Process> {
            let ask = libc::kevent {
                ident: pid as usize,
                filter: libc::EVFILT_PROC,
                flags: libc::EV_ADD,
                fflags: libc::NOTE_EXIT | libc::NOTE_EXITSTATUS,
                data: 0,
                udata: null_mut(),
            };
            // SAFETY: a queue that isn't negative is ours to close, and `ask` outlives the call.
            unsafe {
                let queue = libc::kqueue();
                if queue < 0 {
                    return None;
                }
                let queue = OwnedFd::from_raw_fd(queue);
                let added = libc::kevent(queue.as_raw_fd(), &ask, 1, null_mut(), 0, null());
                (added == 0).then_some(Process(queue))
            }
        }

        pub fn ended(&self) -> bool {
            false // It leaves the list by itself.
        }

        pub fn exit(self, build: Build) -> Option<Exit> {
            let now = libc::timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            // SAFETY: all zeros is a valid message, there is room for the one we ask for, and
            // everything outlives the call.
            let (count, event) = unsafe {
                let mut event: libc::kevent = std::mem::zeroed();
                let count = libc::kevent(self.0.as_raw_fd(), null(), 0, &mut event, 1, &now);
                (count, event)
            };
            let told = count == 1 && event.fflags & libc::NOTE_EXITSTATUS != 0;
            told.then(|| from_unix(event.data as i32, build))
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    /// From the kernel's `linux/pidfd.h`.
    #[repr(C)]
    #[derive(Default)]
    struct Info {
        mask: u64,
        cgroup: u64,
        ids: [u32; 11],
        exit_code: i32,
    }
    const GET_INFO: u32 = 0xC040_FF0B;
    const INFO_EXIT: u64 = 1 << 3;

    pub struct Process(OwnedFd);

    impl Process {
        pub fn open(pid: u32) -> Option<Process> {
            // SAFETY: no pointers go in, and a descriptor that isn't negative is ours to close.
            unsafe {
                let fd = libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0);
                (fd >= 0).then(|| Process(OwnedFd::from_raw_fd(fd as i32)))
            }
        }

        pub fn ended(&self) -> bool {
            false // It leaves the list by itself.
        }

        /// Nothing on kernels that don't know the question, or know it but not this answer.
        pub fn exit(self, build: Build) -> Option<Exit> {
            let mut info = Info {
                mask: INFO_EXIT,
                ..Info::default()
            };
            // SAFETY: `info` has the layout and size that the number in `GET_INFO` stands for.
            let asked = unsafe { libc::ioctl(self.0.as_raw_fd(), GET_INFO as _, &mut info) };
            let told = asked == 0 && info.mask & INFO_EXIT != 0;
            told.then(|| from_unix(info.exit_code, build))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::process::Command;
    use std::time::{Duration, Instant};

    #[test]
    fn tells_a_crash_from_a_normal_end() {
        for code in [0xC000_0374, 0xC000_0005, 0xC000_0409, 0x8000_0003, 3] {
            assert!(from_windows(code).crashed, "{code:X}");
        }
        // Closed, failed, stopped by the task manager, ended with -1, Ctrl+C.
        for code in [0, 1, 0xFFFF_FFFF, 0xC000_013A] {
            assert!(!from_windows(code).crashed, "{code:X}");
        }
        assert_eq!(
            from_windows(0xC000_0374).code,
            "0xC0000374, heap corruption"
        );
        assert_eq!(from_windows(0).code, "0");
    }

    #[cfg(unix)]
    #[test]
    fn understands_what_wine_and_mac_pass_on() {
        // Seen with Wine 9 for heap corruption, an access violation and `abort`.
        for status in [0x7400, 0x0500, 0x0300] {
            assert!(from_unix(status, Build::Windows).crashed);
            assert!(!from_unix(status, Build::Mac).crashed);
        }
        for build in [Build::Windows, Build::Mac] {
            assert!(from_unix(libc::SIGSEGV, build).crashed);
            for status in [0, 0x0100, libc::SIGKILL, libc::SIGTERM] {
                assert!(!from_unix(status, build).crashed);
            }
        }
    }

    /// Starts a process that isn't our child, like the game. It ends once there is a file
    /// called `go` in `dir`, or after a minute if this test fails before that.
    fn stranger(dir: &Path, end: &str) -> u32 {
        let mut command = if cfg!(windows) {
            let wait = "@echo off\r\n\
                        for /l %%i in (1,1,60) do (\r\n\
                        if exist go exit %1\r\n\
                        ping -n 2 127.0.0.1 >nul\r\n\
                        )\r\n";
            // Once, because the process started before this one may be reading it just now, and
            // would end at once if it found the file empty.
            let script = dir.join("wait.cmd");
            if !script.exists() {
                std::fs::write(script, wait).unwrap();
            }
            let start = format!(
                "(Start-Process cmd -WindowStyle Hidden -PassThru \
                 -ArgumentList '/c .\\wait.cmd {end}').Id"
            );
            let mut command = Command::new("powershell");
            command.args(["-NoProfile", "-Command", &start]);
            command
        } else {
            let wait = "for i in $(seq 600); do [ -e go ] && break; sleep 0.1; done";
            let start = format!("sh -c '{wait}; {end}' >/dev/null 2>&1 & echo $!");
            let mut command = Command::new("sh");
            command.args(["-c", &start]);
            command
        };
        let out = command.current_dir(dir).output().unwrap();
        let out = String::from_utf8(out.stdout).unwrap();
        out.trim().parse().unwrap()
    }

    #[test]
    fn learns_how_a_process_we_did_not_start_ended() {
        let (crash, build) = match cfg!(windows) {
            true => ("-1073740940", Build::Windows),
            false => ("kill -SEGV $$", Build::Mac),
        };
        let normal = if cfg!(windows) { "0" } else { "exit 0" };
        let dir = tempfile::tempdir().unwrap();
        let pids = [stranger(dir.path(), crash), stranger(dir.path(), normal)];
        let mut watcher = Watcher::default();
        assert!(pids.iter().all(|pid| watcher.see(*pid, 0)));
        // Only now, so that a slow computer can't let them end unwatched.
        std::fs::write(dir.path().join("go"), "").unwrap();

        let begun = Instant::now();
        let mut system = sysinfo::System::new().unwrap();
        loop {
            system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
            let listed = |pid: &&u32| system.process(sysinfo::Pid::from_u32(**pid)).is_some();
            let mut running = 0;
            for pid in pids.iter().filter(listed) {
                running += usize::from(watcher.see(*pid, 0));
            }
            if running == 0 {
                break;
            }
            assert!(begun.elapsed() < Duration::from_secs(90), "still running");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(watcher.0.len(), 2);
        let exits = watcher.exits(build);
        if cfg!(target_os = "linux") && exits.is_empty() {
            return; // A kernel from before 6.15.
        }
        let crashed: Vec<bool> = exits.iter().map(|e| e.crashed).collect();
        assert_eq!(crashed, [true, false], "{exits:?}");
    }
}
