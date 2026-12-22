//! Lets the fenced game ask for the few things it can't do itself. The only one so far is
//! opening the mods folder, which DefiladeSE's F9 menu has a button for.
//!
//! A request is an event being set, so it carries no path, address or command: whoever sets
//! it, all that can happen is that the person sees their mods folder. The program outside the
//! fence decides what to open, and checks it first.

use crate::{own_user, wide, GAME_SID};
use std::ffi::c_void;
use std::fs;
use std::io::{Error, Result};
use std::os::windows::{fs::MetadataExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_READWRITE};
use windows_sys::Win32::System::Threading::*;

/// How often the folder may open, so that a mod can't fill the screen with windows.
const PAUSE: Duration = Duration::from_secs(3);
const MOST: u32 = 20;

/// Outside the fence: listens for requests.
pub struct Listener {
    event: HANDLE,
    mods: PathBuf,
    last: Option<Instant>,
    opened: u32,
}

impl Listener {
    pub fn new(name: &str, mods: &Path) -> Result<Self> {
        // The game may only set it.
        let sddl = format!("D:(A;;GA;;;SY)(A;;GA;;;{})(A;;0x100002;;;{GAME_SID})", own_user()?);
        unsafe {
            let mut sd = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(&sddl).as_ptr(), 1, &mut sd, null_mut(),
            ) == 0
            {
                return Err(Error::last_os_error());
            }
            let sa = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let event = CreateEventW(&sa, 0, 0, wide(name).as_ptr());
            if event.is_null() {
                return Err(Error::last_os_error());
            }
            Ok(Self { event, mods: mods.to_path_buf(), last: None, opened: 0 })
        }
    }

    /// Opens the folder if the game asked since the last call. Says what it did.
    pub fn answer(&mut self) -> Option<String> {
        // Requests made meanwhile count as one.
        if unsafe { WaitForSingleObject(self.event, 0) } != 0 {
            return None;
        }
        if self.opened >= MOST || self.last.is_some_and(|t| t.elapsed() < PAUSE) {
            return Some("ignored a repeated request to open the mods folder".into());
        }
        self.last = Some(Instant::now());
        self.opened += 1;
        Some(match open_folder(&self.mods) {
            Ok(()) => "opened the mods folder".into(),
            Err(e) => format!("didn't open the mods folder: {e}"),
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.event) };
    }
}

/// Files that can make Explorer do something merely by being shown, such as signing in to
/// another computer to fetch an icon.
fn acts_when_shown(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    // Windows leaves out dots and spaces at the end.
    let name = name.trim_end_matches(['.', ' ']);
    let end = name.rsplit('.').next().unwrap_or_default();
    name == "desktop.ini"
        || ["lnk", "url", "scf", "pif", "theme", "website"].contains(&end)
        || end.ends_with("-ms")
}

fn check(folder: &Path) -> Result<()> {
    const LINK: u32 = 0x400;
    if fs::symlink_metadata(folder)?.file_attributes() & LINK != 0 {
        return Err(Error::other("it leads somewhere else"));
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if acts_when_shown(&path) {
            return Err(Error::other(format!("a mod put {:?} there", entry.file_name())));
        }
        // Explorer reads this one in each folder it lists.
        let link = entry.metadata()?.file_attributes() & LINK != 0;
        if link || fs::symlink_metadata(path.join("desktop.ini")).is_ok() {
            return Err(Error::other(format!("{:?} is made to look special", entry.file_name())));
        }
    }
    Ok(())
}

fn open_folder(folder: &Path) -> Result<()> {
    check(folder)?;
    let windows = std::env::var_os("SystemRoot").ok_or_else(|| Error::other("no Windows folder"))?;
    // By its full path. Explorer has its own way of reading quotes, so the text is given as is.
    // A path can't contain one.
    std::process::Command::new(Path::new(&windows).join("explorer.exe"))
        .raw_arg(format!("\"{}\"", folder.display()))
        .spawn()
        .map(drop)
}

type ShellExecute = unsafe extern "system" fn(
    *mut c_void, *const u16, *const u16, *const u16, *const u16, i32,
) -> *mut c_void;

static BEFORE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Inside the fence: turns the game's own "open this folder" into a request, so DefiladeSE
/// needs no change. This is only a convenience. What a mod can do is decided by the fence.
pub fn install() -> Result<()> {
    unsafe {
        let slot = import("ShellExecuteW").ok_or_else(|| Error::other("no such import"))?;
        let mut old = 0;
        if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) == 0 {
            return Err(Error::last_os_error());
        }
        BEFORE.store(*slot, Ordering::SeqCst);
        *slot = shell_execute as *mut c_void;
        VirtualProtect(slot.cast(), 8, old, &mut old);
        Ok(())
    }
}

/// Where the game's program keeps the address of a Windows function it uses.
unsafe fn import(wanted: &str) -> Option<*mut *mut c_void> {
    let base = GetModuleHandleW(std::ptr::null()).cast::<u8>();
    let number = |at: usize| base.add(at).cast::<u32>().read_unaligned() as usize;
    let header = number(0x3C);
    // The second entry of the 64-bit header's list of tables.
    let mut dll = number(header + 24 + 112 + 8);
    while number(dll + 12) != 0 {
        let (names, slots) = (number(dll), number(dll + 16));
        let names = if names == 0 { slots } else { names };
        for i in 0.. {
            let name = base.add(names + i * 8).cast::<u64>().read_unaligned();
            if name == 0 {
                break;
            }
            // The top bit means it has a number instead of a name.
            if name >> 63 == 0 {
                let text = std::ffi::CStr::from_ptr(base.add(name as usize + 2).cast());
                if text.to_bytes() == wanted.as_bytes() {
                    return Some(base.add(slots + i * 8).cast());
                }
            }
        }
        dll += 20;
    }
    None
}

/// Whether a path is the folder or something in it.
fn is_in(path: &str, folder: &str) -> bool {
    let tidy = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let (path, folder) = (tidy(path), tidy(folder));
    path == folder || path.strip_prefix(&folder).is_some_and(|rest| rest.starts_with('\\'))
}

unsafe extern "system" fn shell_execute(
    window: *mut c_void,
    verb: *const u16,
    file: *const u16,
    args: *const u16,
    dir: *const u16,
    show: i32,
) -> *mut c_void {
    let mods = std::env::current_exe().unwrap_or_default().with_file_name("mods");
    if !file.is_null() && args.is_null() {
        let len = (0..).take_while(|&i| *file.add(i) != 0).count();
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(file, len));
        if is_in(&path, &mods.to_string_lossy()) {
            let name = std::env::var("DMM_ASK").unwrap_or_default();
            let event = OpenEventW(EVENT_MODIFY_STATE, 0, wide(&name).as_ptr());
            if !event.is_null() {
                SetEvent(event);
                CloseHandle(event);
                // Anything above 32 means it worked.
                return 42 as *mut c_void;
            }
        }
    }
    let before: ShellExecute = std::mem::transmute(BEFORE.load(Ordering::SeqCst));
    before(window, verb, file, args, dir, show)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_mods_folder() {
        let mods = "D:\\Defilade\\mods";
        for yes in ["d:/defilade/mods", "D:\\Defilade\\mods\\", "D:/Defilade/mods/DefiladeSE/dumps"] {
            assert!(is_in(yes, mods), "{yes}");
        }
        for no in ["D:\\Defilade", "D:\\Defilade\\mods2", "C:\\Windows\\System32\\cmd.exe", "https://a.b"] {
            assert!(!is_in(no, mods), "{no}");
        }
    }

    #[test]
    fn refuses_a_folder_a_mod_prepared() {
        let dir = std::env::temp_dir().join(format!("ask-{}", std::process::id()));
        fs::create_dir_all(dir.join("a_mod")).unwrap();
        fs::write(dir.join("a_mod/mod.json"), "{}").unwrap();
        assert!(check(&dir).is_ok());
        for bad in ["x.lnk", "X.LNK", "a.url", "b.library-ms", "desktop.ini", "a_mod/desktop.ini"] {
            fs::write(dir.join(bad), "").unwrap();
            assert!(check(&dir).is_err(), "{bad}");
            fs::remove_file(dir.join(bad)).unwrap();
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
