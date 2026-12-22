//! Notes who was running when Windows found the game's memory damaged (0xC0000374).
//!
//! Windows then ends the game at once and no crash report is saved, so this writes down the
//! libraries and places in the call that ran into it. That shows where the damage was noticed.
//! What caused it may have run earlier.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::{Error, Result, Write};
use std::path::Path;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, RtlCaptureStackBackTrace, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameA, GetModuleHandleExA};
use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapAlloc, HeapFree};

const DAMAGED: u32 = 0xC000_0374;

/// Opened in advance, because nothing may ask for memory once it is damaged.
static LOG: OnceLock<File> = OnceLock::new();

/// Text in a fixed place.
struct Line([u8; 400], usize);

impl std::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let n = s.len().min(self.0.len() - self.1);
        self.0[self.1..self.1 + n].copy_from_slice(&s.as_bytes()[..n]);
        self.1 += n;
        Ok(())
    }
}

pub fn watch(log: &Path) -> Result<()> {
    let _ = LOG.set(OpenOptions::new().append(true).create(true).open(log)?);
    if unsafe { AddVectoredExceptionHandler(1, Some(note)) }.is_null() {
        return Err(Error::last_os_error());
    }
    Ok(())
}

unsafe extern "system" fn note(what: *mut EXCEPTION_POINTERS) -> i32 {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if (*(*what).ExceptionRecord).ExceptionCode as u32 == DAMAGED
        && !ONCE.swap(true, Ordering::SeqCst)
    {
        let mut out = LOG.get().unwrap();
        let _ = out.write_all(b"damaged memory was found, in:\n");
        let mut places = [null_mut(); 60];
        let n = RtlCaptureStackBackTrace(0, 60, places.as_mut_ptr(), null_mut());
        for &place in &places[..n as usize] {
            let (mut library, mut name) = (null_mut(), [0u8; 300]);
            // 6: the one this address is in, without holding on to it.
            GetModuleHandleExA(6, place.cast(), &mut library);
            let len = GetModuleFileNameA(library, name.as_mut_ptr(), 300) as usize;
            let name = if library.is_null() { &b"(made while running)"[..] } else { &name[..len] };
            let start = name.iter().rposition(|&c| c == b'\\').map_or(0, |i| i + 1);
            let name = std::str::from_utf8(&name[start..]).unwrap_or("?");
            let mut line = Line([0; 400], 0);
            let _ = writeln!(line, "  {name}+{:#x}", place as usize - library as usize);
            let _ = out.write_all(&line.0[..line.1]);
        }
    }
    0 // go on as without this
}

/// Damages the memory on purpose after a while, to test the above.
pub fn cause() {
    std::thread::spawn(|| unsafe {
        std::thread::sleep(Duration::from_secs(8));
        let heap = GetProcessHeap();
        let p = HeapAlloc(heap, 0, 100_000);
        HeapFree(heap, 0, p);
        HeapFree(heap, 0, p);
    });
}
