//! Lets the game read the computer's list of trusted web certificates in the fence.
//!
//! Godot opens the list in a way that also asks to change it, which the fence refuses. Reading
//! is enough for Godot, so this asks for only that. Without it the game falls back to its own
//! built-in list, which lacks what an employer or a virus scanner added on this computer.

use crate::{import, wide};
use std::ffi::c_void;
use std::io::{Error, Result};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_READWRITE};

#[link(name = "crypt32")]
extern "system" {
    fn CertOpenStore(how: usize, encoding: u32, provider: usize, flags: u32, name: *const c_void) -> *mut c_void;
}

type Open = unsafe extern "system" fn(usize, *const u8) -> *mut c_void;
static BEFORE: OnceLock<Open> = OnceLock::new();

const READ_ONLY: u32 = 0x8000;
const OF_THE_PERSON: u32 = 0x1_0000;
const OF_THE_COMPUTER: u32 = 0x2_0000;

pub fn install() -> Result<()> {
    unsafe {
        let slot = import(GetModuleHandleW(null()), "CertOpenSystemStoreA")
            .ok_or_else(|| Error::other("no such import"))?;
        let mut old = 0;
        if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) == 0 {
            return Err(Error::last_os_error());
        }
        let _ = BEFORE.set(std::mem::transmute::<*mut c_void, Open>(*slot));
        *slot = open as *mut c_void;
        VirtualProtect(slot.cast(), 8, old, &mut old);
        Ok(())
    }
}

unsafe extern "system" fn open(provider: usize, name: *const u8) -> *mut c_void {
    let store = BEFORE.get().unwrap()(provider, name);
    if !store.is_null() || name.is_null() {
        return store;
    }
    // Only the list of trusted ones, not the person's own certificates.
    let wanted = std::ffi::CStr::from_ptr(name.cast());
    if !wanted.to_bytes().eq_ignore_ascii_case(b"ROOT") {
        return null_mut();
    }
    let root = wide("ROOT");
    [OF_THE_PERSON, OF_THE_COMPUTER]
        .iter()
        // 10: a named list of Windows.
        .map(|whose| CertOpenStore(10, 0, 0, whose | READ_ONLY, root.as_ptr().cast()))
        .find(|s| !s.is_null())
        .unwrap_or(null_mut())
}
