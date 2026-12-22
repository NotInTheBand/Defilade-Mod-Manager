//! Finds out which shared objects of Steam's overlay the fenced game can't reach.

use crate::import;
use std::ffi::c_void;
use std::io::Write;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, LocalFree, SetLastError, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION};
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_READWRITE};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;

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
                let _ = writeln!(f, "[{}] overlay {call} {name}: {how}", std::process::id());
            }
        }
    }
    unsafe { SetLastError(error) };
}

/// Makes stand-ins that note the name and the result, then lists them for `spy`.
macro_rules! spies {
    ($($name:ident $text:ident $which:tt ($($a:ident: $t:ty),*) $bad:expr;)*) => {
        #[allow(non_upper_case_globals)]
        mod was { use super::*; $(pub static $name: OnceLock<usize> = OnceLock::new();)* }
        $(#[allow(non_snake_case, clippy::too_many_arguments)]
        unsafe extern "system" fn $name($($a: $t),*) -> isize {
            type F = unsafe extern "system" fn($($t),*) -> isize;
            let f: F = std::mem::transmute(*was::$name.get().unwrap());
            let r = f($($a),*);
            log(stringify!($name), &$text($which.cast()), r == $bad);
            r
        })*
        fn spy_list() -> Vec<(&'static str, usize, &'static OnceLock<usize>)> {
            vec![$((stringify!($name), $name as *const () as usize, &was::$name)),*]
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
    for (name, new, was) in spy_list() {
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
