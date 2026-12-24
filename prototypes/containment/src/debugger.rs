//! Watches the game from outside, to see what was running when it crashed.
//!
//! The game's own crash reporter is gone by the time the game closes, so a crash while closing
//! leaves no report. Only for rounds that ask for it, because a watched game is a little slower
//! and behaves slightly differently.

use crate::wide;
use std::collections::BTreeMap;
use std::io::Error;
use std::mem::zeroed;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::{CloseHandle, DBG_CONTINUE, DBG_EXCEPTION_NOT_HANDLED, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, CREATE_NEW, FILE_GENERIC_WRITE};
use windows_sys::Win32::System::Diagnostics::Debug::*;
use windows_sys::Win32::System::ProcessStatus::K32GetModuleFileNameExW;
use windows_sys::Win32::System::Threading::INFINITE;

const DAMAGED_MEMORY: u32 = 0xC000_0374;
const BREAKPOINT: u32 = 0x8000_0003;
/// Everything in a context that is needed to walk a stack on x64.
const FULL: u32 = 0x10_000B;

#[repr(align(16))]
struct Aligned(CONTEXT);

/// Follows the game until it ends and says what it saw. The report files go to `folder` and
/// stay on this computer. Call it on a thread of its own, right after the game started.
pub fn follow(id: u32, folder: &Path) -> String {
    unsafe {
        if DebugActiveProcess(id) == 0 {
            return format!("couldn't watch the game: {}", Error::last_os_error());
        }
        // If this program is closed, the game goes on.
        DebugSetProcessKillOnExit(0);
        let (mut process, mut threads) = (null_mut(), BTreeMap::new());
        let (mut said, mut caught) = (String::from("watched"), 0);
        let begun = Instant::now();
        loop {
            let mut event: DEBUG_EVENT = zeroed();
            if WaitForDebugEvent(&mut event, INFINITE) == 0 {
                return format!("{said}\nstopped watching: {}", Error::last_os_error());
            }
            let mut answer = DBG_CONTINUE;
            match event.dwDebugEventCode {
                CREATE_PROCESS_DEBUG_EVENT => {
                    let info = event.u.CreateProcessInfo;
                    process = info.hProcess;
                    threads.insert(event.dwThreadId, info.hThread);
                    CloseHandle(info.hFile);
                }
                CREATE_THREAD_DEBUG_EVENT => {
                    threads.insert(event.dwThreadId, event.u.CreateThread.hThread);
                }
                EXIT_THREAD_DEBUG_EVENT => {
                    threads.remove(&event.dwThreadId);
                }
                LOAD_DLL_DEBUG_EVENT => {
                    CloseHandle(event.u.LoadDll.hFile);
                }
                EXCEPTION_DEBUG_EVENT => {
                    let code = event.u.Exception.ExceptionRecord.ExceptionCode as u32;
                    let first = event.u.Exception.dwFirstChance != 0;
                    // Windows sends one or two of these to say that watching has begun.
                    let greeting = code == BREAKPOINT && begun.elapsed().as_secs() < 3;
                    if code != BREAKPOINT {
                        answer = DBG_EXCEPTION_NOT_HANDLED;
                    }
                    // Windows also stops here just before it reports damaged memory.
                    let bad = code == DAMAGED_MEMORY || code == BREAKPOINT || !first;
                    if bad && !greeting && caught < 3 {
                        caught += 1;
                        said += &format!("\n{} {code:#x} in thread {}", crate::clock(), event.dwThreadId);
                        said += &stacks(process, &threads, event.dwThreadId);
                        said += &save(process, event.dwProcessId, folder, caught);
                    }
                }
                _ => {}
            }
            let ended = event.dwDebugEventCode == EXIT_PROCESS_DEBUG_EVENT;
            ContinueDebugEvent(event.dwProcessId, event.dwThreadId, answer);
            if ended {
                return said;
            }
        }
    }
}

/// Where each thread is, as libraries and places in them, the crashed one in full.
unsafe fn stacks(process: HANDLE, threads: &BTreeMap<u32, HANDLE>, crashed: u32) -> String {
    // An empty path, so that it doesn't look for symbols online.
    SymSetOptions(SYMOPT_DEFERRED_LOADS | SYMOPT_FAIL_CRITICAL_ERRORS);
    if SymInitializeW(process, wide("").as_ptr(), 1) == 0 {
        return format!("\n  no stack: {}", Error::last_os_error());
    }
    let mut said = String::new();
    if let Some(&h) = threads.get(&crashed) {
        for place in stack(process, h, 60) {
            said += &format!("\n  {place}");
        }
    }
    said += "\n other threads, newest call first:";
    for (id, &h) in threads.iter().filter(|(id, _)| **id != crashed) {
        said += &format!("\n  {id}: {}", stack(process, h, 14).join(" < "));
    }
    SymCleanup(process);
    said
}

unsafe fn stack(process: HANDLE, thread: HANDLE, most: usize) -> Vec<String> {
    let mut context: Aligned = zeroed();
    context.0.ContextFlags = FULL;
    if GetThreadContext(thread, &mut context.0) == 0 {
        return vec![format!("no stack: {}", Error::last_os_error())];
    }
    let at = |offset| ADDRESS64 { Offset: offset, Segment: 0, Mode: AddrModeFlat };
    let mut frame: STACKFRAME64 = zeroed();
    frame.AddrPC = at(context.0.Rip);
    frame.AddrStack = at(context.0.Rsp);
    frame.AddrFrame = at(context.0.Rbp);
    let mut places = Vec::new();
    const X64: u32 = 0x8664;
    while places.len() < most
        && StackWalk64(
            X64, process, thread, &mut frame, (&raw mut context.0).cast(), None,
            Some(SymFunctionTableAccess64), Some(SymGetModuleBase64), None,
        ) != 0
        && frame.AddrPC.Offset != 0
    {
        places.push(place(process, frame.AddrPC.Offset));
    }
    places
}

unsafe fn place(process: HANDLE, address: u64) -> String {
    let base = SymGetModuleBase64(process, address);
    if base == 0 {
        return "(no library)".into();
    }
    let mut path = [0u16; 600];
    let len = K32GetModuleFileNameExW(process, base as _, path.as_mut_ptr(), 600) as usize;
    let path = String::from_utf16_lossy(&path[..len]);
    let name = path.rsplit('\\').next().unwrap_or_default();
    format!("{name}+{:#x}", address - base)
}

unsafe fn save(process: HANDLE, id: u32, folder: &Path, n: u32) -> String {
    let _ = std::fs::create_dir_all(folder);
    let name = format!("{}-{id}-{n}.dmp", crate::clock().replace(':', "."));
    let path = wide(&folder.join(&name).to_string_lossy());
    let file = CreateFileW(path.as_ptr(), FILE_GENERIC_WRITE, 0, null(), CREATE_NEW, 0, null_mut());
    if file as isize == -1 {
        return format!("\n not saved: {}", Error::last_os_error());
    }
    // Stacks and the list of libraries only, not all of the memory.
    let ok = MiniDumpWriteDump(process, id, file, MiniDumpNormal, null(), null(), null());
    CloseHandle(file);
    format!("\n saved as {name}: {}", ok != 0)
}
