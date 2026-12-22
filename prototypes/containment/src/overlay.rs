//! Lets Steam's overlay work in the fence.
//!
//! The overlay's part inside the game and Steam's part outside it talk through shared memory
//! and signals that only the signed-in person may open. In the fence that isn't enough, so a
//! program outside the fence opens the overlay's own ones to the fenced game: those for this
//! game's processes, and the one that all games share. Everything else of Steam stays closed.
//!
//! With the shared one the game may only read, write and wait. It can't change who may use it, so
//! nothing remains once this program takes the game off it again. Steam's code asks for every
//! right there is, so `watch.rs` has it ask again for only these.
//! These objects live in memory only and `GAME_SID` belongs to nobody else, so nothing lasting
//! changes.

use crate::watch::{list, open, opener};
use crate::{sid, GAME_SID};
use std::ffi::c_void;
use std::io::{Error, Result};
use std::mem::zeroed;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, GENERIC_ALL, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    GetSecurityInfo, SetEntriesInAclW, SetSecurityInfo, EXPLICIT_ACCESS_W, REVOKE_ACCESS,
    SET_ACCESS, SE_KERNEL_OBJECT, TRUSTEE_IS_SID,
};
use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryObject(h: HANDLE, what: u32, buffer: *mut c_void, size: u32, used: *mut u32) -> i32;
}

/// Read and change permissions.
const PERMISSIONS: u32 = 0x60000;

/// Each is followed by the id of the game's process.
const PER_GAME: [&str; 7] = [
    "GameOverlay_InputEventStream_",
    "GameOverlay_ScreenshotStream_",
    "GameOverlayRender_PaintCmdStream_",
    "GameOverlay_InGameRenderingCompleted_",
    "GameOverlay_VGUIPaintingCompleted_",
    "GameOverlay_SerializedWorkQueued_",
    "GameOverlay_GameExitingEvent_",
];

/// How any game tells Steam that it wants the overlay.
pub(crate) const SHARED: &str = "GameOverlayRender_PIDStream";
/// Read, write and wait, for each kind of object.
pub(crate) const USE_MUTEX: u32 = 0x10_0001;
pub(crate) const USE_EVENT: u32 = 0x10_0002;
pub(crate) const USE_SECTION: u32 = 0x7;

#[derive(Debug, PartialEq)]
enum Whose {
    Shared,
    /// Belongs to this game, whichever process.
    Game,
    Process(u32),
}

fn whose(name: &str, app: &str) -> Option<Whose> {
    let name = name.strip_suffix("-IPCWrapper").unwrap_or(name);
    if name.strip_prefix("SteamOverlayRunning_") == Some(app) {
        return Some(Whose::Game);
    }
    let parts = ["_mem", "_mutex", "_avail", "_written"];
    let stem = parts.iter().find_map(|p| name.strip_suffix(p)).unwrap_or(name);
    if stem == SHARED {
        return Some(Whose::Shared);
    }
    let id = PER_GAME.iter().find_map(|p| stem.strip_prefix(p))?;
    id.bytes().all(|b| b.is_ascii_digit()).then(|| id.parse().ok().map(Whose::Process))?
}

fn program_of(id: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return None;
        }
        let (mut path, mut len) = (vec![0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| String::from_utf16_lossy(&path[..len as usize]).into())
    }
}

/// The name the object itself has. A mod could plant a link under an overlay name that leads
/// to an object of another program.
unsafe fn real_name(h: HANDLE) -> String {
    let (mut buffer, mut used) = (vec![0u64; 512], 0);
    if NtQueryObject(h, 1, buffer.as_mut_ptr().cast(), 4096, &mut used) < 0 {
        return String::new();
    }
    let (len, start) = (buffer[0] as u16 as usize / 2, buffer[1] as *const u16);
    if start.is_null() {
        return String::new();
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(start, len))
}

/// Gives the game these rights and no others, or with 0 none.
unsafe fn change(h: HANDLE, rights: u32) -> Result<()> {
    let ok = |e: u32| if e == 0 { Ok(()) } else { Err(Error::from_raw_os_error(e as i32)) };
    let (mut old, mut sd, mut new) = (null_mut(), null_mut(), null_mut());
    ok(GetSecurityInfo(
        h, SE_KERNEL_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), &mut old,
        null_mut(), &mut sd,
    ))?;
    let who = sid(GAME_SID)?;
    let mut entry: EXPLICIT_ACCESS_W = zeroed();
    entry.grfAccessPermissions = rights;
    entry.grfAccessMode = if rights == 0 { REVOKE_ACCESS } else { SET_ACCESS };
    entry.Trustee.TrusteeForm = TRUSTEE_IS_SID;
    entry.Trustee.ptstrName = who.cast();
    // Without a list everyone has access already, and adding one would take that away.
    let result = if old.is_null() {
        Ok(())
    } else {
        ok(SetEntriesInAclW(1, &entry, old, &mut new)).and_then(|()| {
            ok(SetSecurityInfo(
                h, SE_KERNEL_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), new, null(),
            ))
        })
    };
    LocalFree(new.cast());
    LocalFree(who);
    LocalFree(sd);
    result
}

pub struct Helper {
    game: PathBuf,
    app: String,
    /// Kept open, so that a name can't come to stand for another object.
    done: Vec<(String, HANDLE)>,
    refused: Vec<String>,
}

// The handles belong to the whole program.
unsafe impl Send for Helper {}

impl Helper {
    /// `game` is the game's program file, as Windows spells it, and `app` its Steam number.
    pub fn new(game: &Path, app: &str) -> Self {
        Self { game: game.into(), app: app.into(), done: Vec::new(), refused: Vec::new() }
    }

    fn is_game(&self, id: u32) -> bool {
        let same = |p: PathBuf| p.as_os_str().eq_ignore_ascii_case(&self.game);
        program_of(id).is_some_and(same)
    }

    /// Opens what is new to the fenced game and says what it did. Call it often: the overlay
    /// makes its objects while the game starts.
    pub fn look(&mut self) -> Vec<String> {
        let Some((root, found)) = list() else { return Vec::new() };
        let mut said = Vec::new();
        // Steam may have made one anew under the same name.
        self.done.retain(|(name, h)| {
            let there = found.iter().any(|(_, n)| n == name);
            if !there {
                unsafe { CloseHandle(*h) };
            }
            there
        });
        for (kind, name) in &found {
            let Some(whose) = whose(name, &self.app) else { continue };
            if self.done.iter().any(|(n, _)| n == name) || self.refused.contains(name) {
                continue;
            }
            if matches!(&whose, Whose::Process(id) if !self.is_game(*id)) {
                continue;
            }
            let Some(how) = opener(kind) else { continue };
            let rights = match (whose, kind.as_str()) {
                (Whose::Shared, "Mutant") => USE_MUTEX,
                (Whose::Shared, "Event") => USE_EVENT,
                (Whose::Shared, "Section") => USE_SECTION,
                (Whose::Shared, _) => continue,
                _ => GENERIC_ALL,
            };
            let result = unsafe {
                match open(how, root, name, PERMISSIONS) {
                    None => Err(Error::other("can't open it")),
                    Some(h) if !real_name(h).ends_with(&format!("\\BaseNamedObjects\\{name}")) => {
                        CloseHandle(h);
                        Err(Error::other("it leads somewhere else"))
                    }
                    Some(h) => change(h, rights).map(|()| h).inspect_err(|_| {
                        CloseHandle(h);
                    }),
                }
            };
            said.push(match result {
                Ok(h) => {
                    self.done.push((name.clone(), h));
                    format!("opened {name}")
                }
                Err(e) => {
                    self.refused.push(name.clone());
                    format!("left {name} closed: {e}")
                }
            });
        }
        unsafe { CloseHandle(root) };
        said
    }
}

impl Drop for Helper {
    /// The shared ones last as long as Steam runs, so take the game off them again.
    fn drop(&mut self) {
        for (_, h) in self.done.drain(..) {
            unsafe {
                let _ = change(h, 0);
                CloseHandle(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::permissions;
    use crate::wide;
    use windows_sys::Win32::System::Threading::CreateEventW;

    #[repr(C)]
    struct Text(u16, u16, *const u16);
    #[repr(C)]
    struct Attributes(u32, HANDLE, *const Text, u32, *const c_void, *const c_void);
    #[link(name = "ntdll")]
    extern "system" {
        fn NtCreateSymbolicLinkObject(
            h: *mut HANDLE, access: u32, a: *const Attributes, target: *const Text,
        ) -> i32;
    }

    fn event(name: &str) -> HANDLE {
        let h = unsafe { CreateEventW(null(), 0, 0, wide(name).as_ptr()) };
        assert!(!h.is_null());
        h
    }

    fn is_open(h: HANDLE) -> bool {
        unsafe { permissions(h) }.contains(GAME_SID)
    }

    #[test]
    fn knows_the_overlays_names() {
        let is = |n| whose(n, "5246700");
        assert_eq!(is("GameOverlayRender_PIDStream_mutex-IPCWrapper"), Some(Whose::Shared));
        assert_eq!(is("SteamOverlayRunning_5246700-IPCWrapper"), Some(Whose::Game));
        assert_eq!(is("GameOverlay_InputEventStream_12_mem-IPCWrapper"), Some(Whose::Process(12)));
        assert_eq!(is("GameOverlay_GameExitingEvent_12-IPCWrapper"), Some(Whose::Process(12)));
        for n in [
            "SteamOverlayRunning_10-IPCWrapper",
            "SteamChrome_MasterStream_spid3156_mutex-IPCWrapper",
            "Steam3Master_SharedMemFile",
            "SteamWebHelper_GPUProcPIDStream_mem-IPCWrapper",
            "GameOverlay_InputEventStream_12x_mem-IPCWrapper",
            "GameOverlay_InputEventStream__mem-IPCWrapper",
            "GameOverlay_InputEventStream_+12_mem-IPCWrapper",
        ] {
            assert_eq!(is(n), None, "{n}");
        }
    }

    #[test]
    fn opens_only_the_games_own_and_closes_them_again() {
        let me = std::process::id();
        let mine = event(&format!("GameOverlay_GameExitingEvent_{me}-IPCWrapper"));
        // Process 4 is Windows itself.
        let other = event("GameOverlay_GameExitingEvent_4-IPCWrapper");
        let secret = event("DMM test of another program");
        // The link a mod could plant.
        let link = format!("GameOverlay_VGUIPaintingCompleted_{me}-IPCWrapper");
        let (root, _) = list().unwrap();
        let target = unsafe { real_name(secret) };
        let (l, t): (Vec<u16>, Vec<u16>) =
            (link.encode_utf16().collect(), target.encode_utf16().collect());
        let text = |v: &Vec<u16>| Text(v.len() as u16 * 2, v.len() as u16 * 2, v.as_ptr());
        let (l, t) = (text(&l), text(&t));
        let attributes =
            Attributes(size_of::<Attributes>() as u32, root, &l, 0x40, null(), null());
        let mut planted = null_mut();
        let made = unsafe { NtCreateSymbolicLinkObject(&mut planted, 0xF0001, &attributes, &t) };
        assert!(made >= 0, "{made:x}");
        // The link does lead there.
        let through = unsafe { open(opener("Event").unwrap(), root, &link, PERMISSIONS) };
        assert_eq!(unsafe { real_name(through.unwrap()) }, target);

        let mut helper = Helper::new(&program_of(me).unwrap(), "5246700");
        let shared = event(&format!("{SHARED}_avail-IPCWrapper"));
        helper.look();
        let sddl = unsafe { permissions(shared) };
        assert!(sddl.contains(&format!("(A;;0x100002;;;{GAME_SID})")), "{sddl}");
        assert!(is_open(mine));
        assert!(!is_open(other) && !is_open(secret));
        drop(helper);
        assert!(!is_open(mine) && !is_open(shared));
    }
}
