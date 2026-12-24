//! Finds out which shared objects of Steam's overlay the fenced game can't reach.

use crate::overlay::{SHARED, USE_EVENT, USE_MUTEX, USE_SECTION};
use crate::{import, wide};
use std::ffi::c_void;
use std::io::Write;
use std::ptr::{null, null_mut};
use std::sync::{Once, OnceLock};
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, SetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS,
    HANDLE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION};
use windows_sys::Win32::System::Memory::{OpenFileMappingW, VirtualProtect, PAGE_READWRITE};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    GetCurrentThreadId, OpenEventW, OpenMutexW, OpenThread, ResumeThread, SuspendThread,
    THREAD_SUSPEND_RESUME,
};

#[repr(C)]
pub(crate) struct Text {
    length: u16,
    size: u16,
    start: *const u16,
}

#[repr(C)]
pub(crate) struct Attributes {
    length: u32,
    root: HANDLE,
    name: *const Text,
    flags: u32,
    descriptor: *const c_void,
    quality: *const c_void,
}

#[repr(C)]
struct Entry {
    name: Text,
    kind: Text,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtOpenDirectoryObject(h: *mut HANDLE, access: u32, a: *const Attributes) -> i32;
    fn NtQueryDirectoryObject(
        h: HANDLE, buffer: *mut c_void, size: u32, one: u8, restart: u8, at: *mut u32, used: *mut u32,
    ) -> i32;
    fn NtOpenSection(h: *mut HANDLE, access: u32, a: *const Attributes) -> i32;
    fn NtOpenEvent(h: *mut HANDLE, access: u32, a: *const Attributes) -> i32;
    fn NtOpenMutant(h: *mut HANDLE, access: u32, a: *const Attributes) -> i32;
    fn NtOpenSemaphore(h: *mut HANDLE, access: u32, a: *const Attributes) -> i32;
}

type Open = unsafe extern "system" fn(*mut HANDLE, u32, *const Attributes) -> i32;

pub(crate) fn opener(kind: &str) -> Option<Open> {
    Some(match kind {
        "Section" => NtOpenSection as Open,
        "Event" => NtOpenEvent,
        "Mutant" => NtOpenMutant,
        "Semaphore" => NtOpenSemaphore,
        _ => return None,
    })
}

pub(crate) unsafe fn open(how: Open, root: HANDLE, name: &str, access: u32) -> Option<HANDLE> {
    let letters: Vec<u16> = name.encode_utf16().collect();
    let size = (letters.len() * 2) as u16;
    let text = Text { length: size, size, start: letters.as_ptr() };
    let attributes = Attributes {
        length: size_of::<Attributes>() as u32,
        root,
        name: &text,
        flags: 0x40, // any case
        descriptor: null(),
        quality: null(),
    };
    let mut h = null_mut();
    (how(&mut h, access, &attributes) >= 0).then_some(h)
}

/// The named objects of this sign-in, as kind and name.
pub(crate) fn list() -> Option<(HANDLE, Vec<(String, String)>)> {
    unsafe {
        let mut session = 0;
        ProcessIdToSessionId(std::process::id(), &mut session);
        let folder = format!("\\Sessions\\{session}\\BaseNamedObjects");
        let root = open(NtOpenDirectoryObject, null_mut(), &folder, 3)?;
        let (mut found, mut at, mut first) = (Vec::new(), 0, 1);
        let mut buffer = vec![0u64; 8192];
        loop {
            let size = (buffer.len() * 8) as u32;
            let r = NtQueryDirectoryObject(
                root, buffer.as_mut_ptr().cast(), size, 0, first, &mut at, null_mut(),
            );
            if r < 0 || r == 0x8000_001A_u32 as i32 {
                break;
            }
            first = 0;
            let mut entry = buffer.as_ptr().cast::<Entry>();
            while !(*entry).name.start.is_null() {
                let read = |t: &Text| {
                    String::from_utf16_lossy(std::slice::from_raw_parts(t.start, t.length as usize / 2))
                };
                found.push((read(&(*entry).kind), read(&(*entry).name)));
                entry = entry.add(1);
            }
            if r == 0 {
                break;
            }
        }
        Some((root, found))
    }
}

/// Steam's and the overlay's objects, with who may use them.
pub fn steam_objects() -> Vec<String> {
    let Some((root, found)) = list() else { return vec!["can't list objects".into()] };
    let mut lines = Vec::new();
    for (kind, name) in found {
        let lower = name.to_lowercase();
        if !["overlay", "steam", "valve"].iter().any(|w| lower.contains(w)) {
            continue;
        }
        let who = opener(&kind)
            .and_then(|how| unsafe { open(how, root, &name, 0x20000) })
            .map_or("can't look".into(), |h| unsafe {
                let who = permissions(h);
                CloseHandle(h);
                who
            });
        lines.push(format!("{kind} {name} {who}"));
    }
    unsafe { CloseHandle(root) };
    lines
}

pub(crate) unsafe fn permissions(h: HANDLE) -> String {
    let what = DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION;
    let (mut sd, mut text) = (null_mut(), null_mut());
    if GetSecurityInfo(
        h, SE_KERNEL_OBJECT, what, null_mut(), null_mut(), null_mut(), null_mut(), &mut sd,
    ) != 0
    {
        return "can't read permissions".into();
    }
    ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, 1, what, &mut text, null_mut());
    let said = wide_text(text);
    LocalFree(text.cast());
    LocalFree(sd);
    said
}

unsafe fn wide_text(p: *const u16) -> String {
    if p.is_null() {
        return "(no name)".into();
    }
    let len = (0..).take_while(|&i| *p.add(i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

unsafe fn narrow_text(p: *const u8) -> String {
    if p.is_null() {
        return "(no name)".into();
    }
    std::ffi::CStr::from_ptr(p.cast()).to_string_lossy().into_owned()
}

fn log(call: &str, name: &str, failed: bool) {
    let error = unsafe { GetLastError() };
    if name != "(no name)" {
        if let Some(path) = std::env::var_os("DMM_TRIAL_LOG") {
            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(path) {
                let how = if failed { format!("FAILED {error}") } else { "ok".into() };
                let _ = writeln!(f, "{} [{}] overlay {call} {name}: {how}", crate::clock(), std::process::id());
            }
        }
    }
    if name.starts_with("GameOverlay_CompositionLayersChanged") {
        hold();
    }
    unsafe { SetLastError(error) };
}

/// To compare slow starts: holds the thread that draws for `DMM_TRIAL_SLOW` seconds, once, when
/// the overlay has set itself up and before the first picture.
fn hold() {
    static ONCE: Once = Once::new();
    let Some(seconds) = std::env::var("DMM_TRIAL_SLOW").ok().and_then(|s| s.parse().ok()) else {
        return;
    };
    ONCE.call_once(|| unsafe {
        let drawing = OpenThread(THREAD_SUSPEND_RESUME, 0, GetCurrentThreadId()) as usize;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            SuspendThread(drawing as HANDLE);
            std::thread::sleep(Duration::from_secs(seconds));
            ResumeThread(drawing as HANDLE);
            log("held the start", &format!("{seconds} s"), false);
        });
    });
}

static OPEN_PROCESS: OnceLock<usize> = OnceLock::new();

/// Notes when the overlay can't reach another program, such as its own part outside the game.
unsafe extern "system" fn open_process(access: u32, inherit: i32, id: u32) -> HANDLE {
    type F = unsafe extern "system" fn(u32, i32, u32) -> HANDLE;
    let h = std::mem::transmute::<usize, F>(*OPEN_PROCESS.get().unwrap())(access, inherit, id);
    if h.is_null() {
        log("OpenProcess", &format!("{id} for {access:#x}"), true);
    }
    h
}

/// Steam's code asks for every right to what all games share, and the fenced game has only the
/// ones needed to use it (see `overlay.rs`). This asks again for just those.
unsafe fn ask_for_less(call: &str, name: &str) -> isize {
    let name = wide(name);
    let h = match call.trim_end_matches(['A', 'W']) {
        "CreateMutex" => OpenMutexW(USE_MUTEX, 0, name.as_ptr()),
        "CreateEvent" => OpenEventW(USE_EVENT, 0, name.as_ptr()),
        "CreateFileMapping" => OpenFileMappingW(USE_SECTION, 0, name.as_ptr()),
        _ => null_mut(),
    };
    if !h.is_null() {
        // What the call it stands in for says about one that is there.
        SetLastError(ERROR_ALREADY_EXISTS);
    }
    h as isize
}

/// Tries to get the right to change who may use what all games share. It should fail.
pub fn try_to_keep_access() -> String {
    const CHANGE_PERMISSIONS: u32 = 0x4_0000;
    let mutex = wide(&format!("{SHARED}_mutex-IPCWrapper"));
    unsafe {
        let h = OpenMutexW(CHANGE_PERMISSIONS, 0, mutex.as_ptr());
        if h.is_null() {
            return format!("refused, {}", std::io::Error::last_os_error());
        }
        CloseHandle(h);
        "ALLOWED".into()
    }
}

/// Makes stand-ins that note the name and the result, then lists them for `spy`.
macro_rules! spies {
    ($($name:ident $text:ident $which:tt ($($a:ident: $t:ty),*) $bad:expr;)*) => {
        #[allow(non_upper_case_globals)]
        mod was { use super::*; $(pub static $name: OnceLock<usize> = OnceLock::new();)* }
        #[allow(non_snake_case, clippy::too_many_arguments)]
        mod stand_in { use super::*; $(pub unsafe extern "system" fn $name($($a: $t),*) -> isize {
            type F = unsafe extern "system" fn($($t),*) -> isize;
            let f: F = std::mem::transmute(*was::$name.get().unwrap());
            let mut r = f($($a),*);
            let name = $text($which.cast());
            if r == $bad && GetLastError() == ERROR_ACCESS_DENIED && name.starts_with(SHARED) {
                r = ask_for_less(stringify!($name), &name);
            }
            log(stringify!($name), &name, r == $bad);
            r
        })* }
        fn spy_list() -> Vec<(&'static str, usize, &'static OnceLock<usize>)> {
            vec![$((stringify!($name), stand_in::$name as *const () as usize, &was::$name)),*]
        }
    };
}

type P = *const c_void;
spies! {
    CreateFileMappingW wide_text f (a: P, b: P, c: u32, d: u32, e: u32, f: P) 0;
    CreateFileMappingA narrow_text f (a: P, b: P, c: u32, d: u32, e: u32, f: P) 0;
    OpenFileMappingW wide_text c (a: u32, b: i32, c: P) 0;
    OpenFileMappingA narrow_text c (a: u32, b: i32, c: P) 0;
    CreateEventW wide_text d (a: P, b: i32, c: i32, d: P) 0;
    CreateEventA narrow_text d (a: P, b: i32, c: i32, d: P) 0;
    OpenEventW wide_text c (a: u32, b: i32, c: P) 0;
    OpenEventA narrow_text c (a: u32, b: i32, c: P) 0;
    CreateMutexW wide_text c (a: P, b: i32, c: P) 0;
    CreateMutexA narrow_text c (a: P, b: i32, c: P) 0;
    OpenMutexW wide_text c (a: u32, b: i32, c: P) 0;
    OpenMutexA narrow_text c (a: u32, b: i32, c: P) 0;
    CreateFileW wide_text a (a: P, b: u32, c: u32, d: P, e: u32, f: u32, g: P) -1;
    CreateFileA narrow_text a (a: P, b: u32, c: u32, d: P, e: u32, f: u32, g: P) -1;
}

/// Notes which named things a library opens, by standing in for the functions it imports.
/// Returns how many it found.
///
/// # Safety
/// `library` must be a loaded library.
pub unsafe fn spy(library: *mut c_void) -> usize {
    let mut n = 0;
    let mut all = spy_list();
    all.push(("OpenProcess", open_process as *const () as usize, &OPEN_PROCESS));
    for (name, new, was) in all {
        let Some(slot) = import(library, name) else { continue };
        let mut old = 0;
        if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) != 0 {
            let _ = was.set(*slot as usize);
            *slot = new as *mut c_void;
            VirtualProtect(slot.cast(), 8, old, &mut old);
            n += 1;
        }
    }
    n
}
