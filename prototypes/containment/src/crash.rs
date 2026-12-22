//! Lets the game's crash reporter work in the fence.
//!
//! The game and its reporter, crashpad_handler.exe, talk over a pipe that only the signed-in
//! person may open by default. Both are inside the fence, where that isn't enough. So the pipe
//! is opened to the fenced game as well, and to nothing else. The reporter stays in the fence.

use crate::{import, own_user, wide, GAME_SID};
use std::ffi::c_void;
use std::io::{Error, Result};
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_READWRITE};

type CreatePipe = unsafe extern "system" fn(
    *const u16, u32, u32, u32, u32, u32, u32, *const SECURITY_ATTRIBUTES,
) -> HANDLE;

static BEFORE: OnceLock<CreatePipe> = OnceLock::new();

/// # Safety
/// `sentry` must be the game's own Sentry library, loaded.
pub unsafe fn install(sentry: *mut c_void) -> Result<()> {
    let slot = import(sentry, "CreateNamedPipeW").ok_or_else(|| Error::other("no such import"))?;
    let mut old = 0;
    if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) == 0 {
        return Err(Error::last_os_error());
    }
    let _ = BEFORE.set(std::mem::transmute::<*mut c_void, CreatePipe>(*slot));
    *slot = create_pipe as *mut c_void;
    VirtualProtect(slot.cast(), 8, old, &mut old);
    Ok(())
}

unsafe extern "system" fn create_pipe(
    name: *const u16,
    open: u32,
    mode: u32,
    most: u32,
    out: u32,
    input: u32,
    wait: u32,
    security: *const SECURITY_ATTRIBUTES,
) -> HANDLE {
    let before = BEFORE.get().unwrap();
    let ours = "\\\\.\\pipe\\crashpad_".encode_utf16().enumerate().all(|(i, c)| *name.add(i) == c);
    let mut sd = null_mut();
    if ours && !security.is_null() {
        if let Ok(user) = own_user() {
            let sddl = format!("D:(A;;GA;;;SY)(A;;GA;;;{user})(A;;GA;;;{GAME_SID})");
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(&sddl).as_ptr(), 1, &mut sd, null_mut(),
            );
        }
    }
    if sd.is_null() {
        return before(name, open, mode, most, out, input, wait, security);
    }
    let security = SECURITY_ATTRIBUTES { lpSecurityDescriptor: sd, ..*security };
    let pipe = before(name, open, mode, most, out, input, wait, &security);
    LocalFree(sd);
    pipe
}

type OpenWeb = unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> *mut c_void;
static WEB_BEFORE: OnceLock<OpenWeb> = OnceLock::new();

/// Lets the reports be sent. The library has Windows find a proxy by asking a service that
/// doesn't answer fenced programs. This uses the proxy set for the computer, if any, instead.
///
/// # Safety
/// `sentry` must be the game's own Sentry library, loaded.
pub unsafe fn install_sending(sentry: *mut c_void) -> Result<()> {
    let slot = import(sentry, "WinHttpOpen").ok_or_else(|| Error::other("no such import"))?;
    let mut old = 0;
    if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) == 0 {
        return Err(Error::last_os_error());
    }
    let _ = WEB_BEFORE.set(std::mem::transmute::<*mut c_void, OpenWeb>(*slot));
    *slot = open_web as *mut c_void;
    VirtualProtect(slot.cast(), 8, old, &mut old);
    Ok(())
}

unsafe extern "system" fn open_web(
    agent: *const u16,
    how: u32,
    proxy: *const u16,
    around: *const u16,
    flags: u32,
) -> *mut c_void {
    // 4: find a proxy automatically. 0: use the computer's setting.
    let how = if how == 4 { 0 } else { how };
    WEB_BEFORE.get().unwrap()(agent, how, proxy, around, flags)
}
