//! Ways of starting a Windows program with fewer rights than the person who starts it.
//! None of them needs administrator rights.
#![cfg(windows)]

pub mod ask;
pub mod certificates;
pub mod crash;
pub mod debugger;
pub mod outside;
pub mod overlay;
pub mod sound;
pub mod watch;

use std::ffi::c_void;
use std::io::{Error, Result};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, BOOL, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSidToSidW, GetNamedSecurityInfoW, GetSecurityInfo, SetEntriesInAclW,
    SetNamedSecurityInfoW, SetSecurityInfo, DENY_ACCESS, EXPLICIT_ACCESS_W, GRANT_ACCESS, SE_FILE_OBJECT,
    SE_WINDOW_OBJECT, TRUSTEE_IS_SID,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW};
use windows_sys::Win32::System::StationsAndDesktops::{GetProcessWindowStation, GetThreadDesktop};
use windows_sys::Win32::System::Threading::*;

/// Stands for "the modded game" in file permissions. Folders the game may use are opened to it.
pub const GAME_SID: &str = "S-1-9-5246700-1";
const APP_CONTAINER: &str = "DefiladeFenceTest";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// An ordinary program of a person who isn't an administrator.
    Medium,
    /// Can read what the person can, but change almost nothing.
    Low,
    /// Can only touch what is open to every user, or to `GAME_SID`.
    Fenced,
    /// The same, without what is only open to signed-in people, such as changing other drives.
    Tight,
    /// The same, without the id of this sign-in, which can read the memory of other programs.
    /// Steam doesn't answer without it.
    Tighter,
    AppContainer,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "medium" => Self::Medium,
            "low" => Self::Low,
            "fenced" => Self::Fenced,
            "tight" => Self::Tight,
            "tighter" => Self::Tighter,
            "appcontainer" => Self::AppContainer,
            _ => return None,
        })
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn check(ok: BOOL) -> Result<()> {
    if ok == 0 {
        Err(Error::last_os_error())
    } else {
        Ok(())
    }
}

fn sid(text: &str) -> Result<PSID> {
    let mut sid = null_mut();
    check(unsafe { ConvertStringSidToSidW(wide(text).as_ptr(), &mut sid) })?;
    Ok(sid)
}

fn sid_text(sid: PSID) -> Result<String> {
    unsafe {
        let mut p = null_mut();
        check(ConvertSidToStringSidW(sid, &mut p))?;
        let len = (0..).take_while(|&i| *p.add(i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
        LocalFree(p.cast());
        Ok(text)
    }
}

/// The buffer is of u64 so that the structures in it are aligned.
fn token_info(token: HANDLE, class: TOKEN_INFORMATION_CLASS) -> Result<Vec<u64>> {
    unsafe {
        let mut len = 0;
        GetTokenInformation(token, class, null_mut(), 0, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        check(GetTokenInformation(token, class, buf.as_mut_ptr().cast(), len, &mut len))?;
        Ok(buf)
    }
}

fn user_and_logon(token: HANDLE) -> Result<(String, Option<String>)> {
    unsafe {
        let user = token_info(token, TokenUser)?;
        let user = sid_text((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid)?;
        let groups = token_info(token, TokenGroups)?;
        let groups = &*groups.as_ptr().cast::<TOKEN_GROUPS>();
        let list = std::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize);
        let logon = list
            .iter()
            .filter_map(|g| sid_text(g.Sid).ok())
            .find(|s| s.starts_with("S-1-5-5-"));
        Ok((user, logon))
    }
}

fn own_user() -> Result<String> {
    unsafe {
        let mut own = null_mut();
        check(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut own))?;
        let user = user_and_logon(own)?.0;
        CloseHandle(own);
        Ok(user)
    }
}

fn set_integrity(token: HANDLE, level: &str) -> Result<()> {
    let label = TOKEN_MANDATORY_LABEL {
        Label: SID_AND_ATTRIBUTES { Sid: sid(level)?, Attributes: 0x20 },
    };
    check(unsafe {
        SetTokenInformation(
            token,
            TokenIntegrityLevel,
            (&raw const label).cast(),
            (size_of::<TOKEN_MANDATORY_LABEL>() + 16) as u32,
        )
    })
}

fn token(mode: Mode) -> Result<HANDLE> {
    unsafe {
        let mut own = null_mut();
        check(OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut own))?;
        let (user, logon) = user_and_logon(own)?;
        let mut new = null_mut();
        let fenced = matches!(mode, Mode::Fenced | Mode::Tight | Mode::Tighter);
        if fenced {
            // Every access is checked twice: as the person, and as only these. The person's
            // own id is missing, so what only they may open stays closed.
            // Everyone, Users, and Restricted, which may read most of the person's registry.
            let mut names = vec![GAME_SID, "S-1-1-0", "S-1-5-32-545", "S-1-5-12"];
            if mode == Mode::Fenced {
                // Authenticated Users and Interactive.
                names.extend(["S-1-5-11", "S-1-5-4"]);
            }
            if mode == Mode::Tighter {
                open_screen()?;
            } else {
                names.extend(logon.as_deref());
            }
            let sids = names
                .iter()
                .map(|s| Ok(SID_AND_ATTRIBUTES { Sid: sid(s)?, Attributes: 0 }))
                .collect::<Result<Vec<_>>>()?;
            check(CreateRestrictedToken(
                own, DISABLE_MAX_PRIVILEGE, 0, null(), 0, null(),
                sids.len() as u32, sids.as_ptr(), &mut new,
            ))?;
        } else {
            check(CreateRestrictedToken(
                own, LUA_TOKEN, 0, null(), 0, null(), 0, null(), &mut new,
            ))?;
        }
        // New objects have to be open to the program that makes them.
        let mut sddl = format!("D:(A;;GA;;;SY)(A;;GA;;;{user})");
        if fenced {
            sddl += &format!("(A;;GA;;;{GAME_SID})");
        }
        if let Some(l) = &logon {
            sddl += &format!("(A;;GXGR;;;{l})");
        }
        let mut sd = null_mut();
        check(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide(&sddl).as_ptr(), 1, &mut sd, null_mut(),
        ))?;
        let (mut present, mut defaulted, mut acl) = (0, 0, null_mut());
        check(GetSecurityDescriptorDacl(sd, &mut present, &mut acl, &mut defaulted))?;
        let dacl = TOKEN_DEFAULT_DACL { DefaultDacl: acl };
        check(SetTokenInformation(
            new, TokenDefaultDacl, (&raw const dacl).cast(),
            size_of::<TOKEN_DEFAULT_DACL>() as u32 + (*acl).AclSize as u32,
        ))?;
        let owner = TOKEN_OWNER { Owner: sid(&user)? };
        check(SetTokenInformation(
            new, TokenOwner, (&raw const owner).cast(), size_of::<TOKEN_OWNER>() as u32,
        ))?;
        let level = if mode == Mode::Low {
            "S-1-16-4096"
        } else {
            "S-1-16-8192"
        };
        set_integrity(new, level)?;
        CloseHandle(own);
        Ok(new)
    }
}

fn app_container_sid() -> Result<PSID> {
    unsafe {
        let name = wide(APP_CONTAINER);
        let mut sid = null_mut();
        CreateAppContainerProfile(
            name.as_ptr(), name.as_ptr(), name.as_ptr(), null(), 0, &mut sid,
        );
        if sid.is_null() {
            let hr = DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid);
            if hr < 0 {
                return Err(Error::from_raw_os_error(hr));
            }
        }
        Ok(sid)
    }
}

/// Starts a program. The caller owns the returned process handle.
pub fn launch(mode: Mode, command: &str, folder: Option<&str>) -> Result<(HANDLE, u32)> {
    launch_with(mode, command, folder, false)
}

/// `same_output`: what it prints goes where this program's own output goes.
pub fn launch_with(mode: Mode, command: &str, folder: Option<&str>, same_output: bool) -> Result<(HANDLE, u32)> {
    unsafe {
        let mut command = wide(command);
        let folder = folder.map(wide);
        let folder = folder.as_ref().map_or(null(), |f| f.as_ptr());
        let mut pi: PROCESS_INFORMATION = zeroed();
        let mut si: STARTUPINFOEXW = zeroed();
        if mode == Mode::AppContainer {
            si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // Internet, being reachable from it, and the home network.
            let mut caps = ["S-1-15-3-1", "S-1-15-3-2", "S-1-15-3-3"]
                .iter()
                .map(|s| Ok(SID_AND_ATTRIBUTES { Sid: sid(s)?, Attributes: 4 }))
                .collect::<Result<Vec<_>>>()?;
            let sc = SECURITY_CAPABILITIES {
                AppContainerSid: app_container_sid()?,
                Capabilities: caps.as_mut_ptr(),
                CapabilityCount: caps.len() as u32,
                Reserved: 0,
            };
            let mut size = 0;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
            let mut list = vec![0u64; size.div_ceil(8)];
            si.lpAttributeList = list.as_mut_ptr().cast::<c_void>();
            check(InitializeProcThreadAttributeList(si.lpAttributeList, 1, 0, &mut size))?;
            check(UpdateProcThreadAttribute(
                si.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                (&raw const sc).cast(), size_of::<SECURITY_CAPABILITIES>(), null_mut(), null(),
            ))?;
            check(CreateProcessW(
                null(), command.as_mut_ptr(), null(), null(), 0, EXTENDED_STARTUPINFO_PRESENT,
                null(), folder, &si.StartupInfo, &mut pi,
            ))?;
        } else {
            si.StartupInfo.cb = size_of::<STARTUPINFOW>() as u32;
            if same_output {
                use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
                use windows_sys::Win32::System::Console::*;
                let [i, o, e] = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|h| GetStdHandle(h));
                for h in [i, o, e] {
                    SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
                }
                si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
                (si.StartupInfo.hStdInput, si.StartupInfo.hStdOutput, si.StartupInfo.hStdError) = (i, o, e);
            }
            let token = token(mode)?;
            check(CreateProcessAsUserW(
                token, null(), command.as_mut_ptr(), null(), null(), same_output as i32, 0,
                null(), folder, &si.StartupInfo, &mut pi,
            ))?;
            CloseHandle(token);
        }
        CloseHandle(pi.hThread);
        Ok((pi.hProcess, pi.dwProcessId))
    }
}

/// Lets the fenced game show windows. Lasts until the person signs out.
fn open_screen() -> Result<()> {
    unsafe {
        let ok = |e: u32| if e == 0 { Ok(()) } else { Err(Error::from_raw_os_error(e as i32)) };
        for (handle, rights) in [
            (GetProcessWindowStation(), 0x2037F),
            (GetThreadDesktop(GetCurrentThreadId()), 0x201FF),
        ] {
            let (mut old, mut sd, mut new) = (null_mut(), null_mut(), null_mut());
            ok(GetSecurityInfo(
                handle, SE_WINDOW_OBJECT, DACL_SECURITY_INFORMATION,
                null_mut(), null_mut(), &mut old, null_mut(), &mut sd,
            ))?;
            let mut entry: EXPLICIT_ACCESS_W = zeroed();
            entry.grfAccessPermissions = rights;
            entry.grfAccessMode = GRANT_ACCESS;
            entry.Trustee.TrusteeForm = TRUSTEE_IS_SID;
            entry.Trustee.ptstrName = sid(GAME_SID)?.cast();
            ok(SetEntriesInAclW(1, &entry, old, &mut new))?;
            ok(SetSecurityInfo(
                handle, SE_WINDOW_OBJECT, DACL_SECURITY_INFORMATION,
                null_mut(), null_mut(), new, null(),
            ))?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Access {
    Read,
    Change,
    /// For folders every user may change, such as Steam's own.
    NoChange,
}

/// Sets what the fenced game may do with a folder and everything in it. Needs no
/// administrator rights where the person has full control.
pub fn grant(folder: &str, access: Access) -> Result<()> {
    grant_to(folder, access, sid(GAME_SID)?)
}

/// The same for the app sandbox. Leaves a profile for it on the computer.
pub fn grant_app_container(folder: &str, access: Access) -> Result<()> {
    grant_to(folder, access, app_container_sid()?)
}

fn grant_to(folder: &str, access: Access, who: PSID) -> Result<()> {
    let ok = |e: u32| if e == 0 { Ok(()) } else { Err(Error::from_raw_os_error(e as i32)) };
    unsafe {
        let (path, mut old, mut sd) = (wide(folder), null_mut(), null_mut());
        ok(GetNamedSecurityInfoW(
            path.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION,
            null_mut(), null_mut(), &mut old, null_mut(), &mut sd,
        ))?;
        let mut entry: EXPLICIT_ACCESS_W = zeroed();
        (entry.grfAccessMode, entry.grfAccessPermissions) = match access {
            Access::Read => (GRANT_ACCESS, 0x1200A9),
            Access::Change => (GRANT_ACCESS, 0x1301BF),
            // Write, append, attributes, delete, permissions and owner.
            Access::NoChange => (DENY_ACCESS, 0xD0156),
        };
        entry.grfInheritance = SUB_CONTAINERS_AND_OBJECTS_INHERIT;
        entry.Trustee.TrusteeForm = TRUSTEE_IS_SID;
        entry.Trustee.ptstrName = who.cast();
        let mut new = null_mut();
        ok(SetEntriesInAclW(1, &entry, old, &mut new))?;
        ok(SetNamedSecurityInfoW(
            path.as_ptr().cast_mut(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION,
            null_mut(), null_mut(), new, null(),
        ))
    }
}

/// The exit code, or `None` if it was still running after `ms`.
pub fn wait(process: HANDLE, ms: u32) -> Option<u32> {
    unsafe {
        let mut code = 0;
        let done = WaitForSingleObject(process, ms) == 0;
        GetExitCodeProcess(process, &mut code);
        done.then_some(code)
    }
}

/// Whether the running Steam answers this program. Takes the path of steamclient64.dll.
pub fn ask_steam(client: &str) -> Result<()> {
    unsafe {
        // 8: look for what it needs beside it.
        let lib = LoadLibraryExW(wide(client).as_ptr(), null_mut(), 8);
        if lib.is_null() {
            return Err(Error::last_os_error());
        }
        let connect = GetProcAddress(lib, c"Steam_CreateSteamPipe".as_ptr().cast())
            .ok_or_else(|| Error::other("no such function"))?;
        let connect: unsafe extern "C" fn() -> i32 = std::mem::transmute(connect);
        if connect() == 0 {
            return Err(Error::other("no answer"));
        }
        Ok(())
    }
}

/// Programs started by an administrator can't talk to a Steam that wasn't.
pub fn is_administrator() -> bool {
    unsafe {
        let mut own = null_mut();
        check(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut own))
            .and_then(|()| token_info(own, TokenElevation))
            .is_ok_and(|t| t[0] as u32 != 0)
    }
}

/// Where a program or library keeps the address of a Windows function it uses.
unsafe fn import(module: *mut c_void, wanted: &str) -> Option<*mut *mut c_void> {
    let base = module.cast::<u8>();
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

#[repr(C)]
pub struct GdInit {
    minimum_level: i32,
    userdata: *mut c_void,
    initialize: extern "C" fn(*mut c_void, i32),
    deinitialize: extern "C" fn(*mut c_void, i32),
}

extern "C" fn nothing(_: *mut c_void, _: i32) {}

/// What the game calls first in the library that the loader replaces. The game Steam started
/// gets no further than this: it starts itself again inside the fence and waits.
///
/// # Safety
/// Only for Godot to call.
#[no_mangle]
pub unsafe extern "C" fn sentry_gdextension_init(
    get_proc_address: *mut c_void,
    library: *mut c_void,
    init: *mut GdInit,
) -> u8 {
    if std::env::var_os("DMM_FENCED").is_none() && std::env::var_os("DMM_TRIAL").is_none() {
        std::env::set_var("DMM_FENCED", "1");
        let line = GetCommandLineW();
        let len = (0..).take_while(|&i| *line.add(i) != 0).count();
        let line = String::from_utf16_lossy(std::slice::from_raw_parts(line, len));
        let mode = std::env::var("DMM_MODE").ok().and_then(|m| Mode::parse(&m));
        // Never carry on without the fence.
        let code = match launch(mode.unwrap_or(Mode::Tight), &line, None) {
            Ok((process, _)) => wait(process, INFINITE).unwrap_or(1),
            Err(e) => {
                eprintln!("fence failed: {e}");
                99
            }
        };
        std::process::exit(code as i32);
    }
    if std::env::var_os("DMM_TRIAL").is_some() {
        return trial_init(get_proc_address, library, init);
    }
    (*init).minimum_level = 0;
    (*init).userdata = null_mut();
    (*init).initialize = nothing;
    (*init).deinitialize = nothing;
    1
}

/// The time as Steam's own logs give it (UTC).
pub(crate) fn clock() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let s = now.unwrap_or_default().as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60)
}

/// Keeps this library loaded until the game has ended. The game unloads it while closing, and
/// the sound thread and the calls that lead here would then run into nothing.
unsafe fn stay() -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleExW;
    let mut own = null_mut();
    // 5: for good, and the library this address is in.
    GetModuleHandleExW(5, (stay as *const ()).cast(), &mut own) != 0
}

/// Damages the memory on purpose after a while, to test whether that leaves a crash report.
fn damage_memory() {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapAlloc, HeapFree};
    std::thread::spawn(|| unsafe {
        std::thread::sleep(std::time::Duration::from_secs(8));
        let heap = GetProcessHeap();
        let p = HeapAlloc(heap, 0, 100_000);
        HeapFree(heap, 0, p);
        HeapFree(heap, 0, p);
    });
}

type EntryPoint = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut GdInit) -> u8;

/// In the trial: loads the Steam overlay and the script guard if asked to, then hands over to
/// DefiladeSE, which hands over to the game's own library.
unsafe fn trial_init(get: *mut c_void, library: *mut c_void, init: *mut GdInit) -> u8 {
    let log = |text: String| {
        use std::io::Write;
        let Some(path) = std::env::var_os("DMM_TRIAL_LOG") else { return };
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(path) {
            let _ = writeln!(f, "{} [{}] {text}", clock(), std::process::id());
        }
    };
    let load = |path: &str| {
        // 8: look for what it needs beside it.
        let lib = LoadLibraryExW(wide(path).as_ptr(), null_mut(), 8);
        let result = if lib.is_null() { Error::last_os_error().to_string() } else { "ok".into() };
        log(format!("load {path}: {result}"));
        lib
    };
    let entry = |lib: *mut c_void, name: &std::ffi::CStr| {
        (!lib.is_null())
            .then(|| GetProcAddress(lib, name.as_ptr().cast()))
            .flatten()
            .map(|f| std::mem::transmute::<_, EntryPoint>(f))
    };
    if std::env::var_os("DMM_TRIAL_NO_STAY").is_none() {
        log(format!("stay loaded: {}", stay()));
    }
    if let Ok(path) = std::env::var("DMM_TRIAL_OVERLAY") {
        let overlay = load(&path);
        if !overlay.is_null() {
            log(format!("watching {} overlay calls", watch::spy(overlay)));
            log(format!("change who may use Steam's shared part: {}", watch::try_to_keep_access()));
        }
    }
    if let Ok(path) = std::env::var("DMM_TRIAL_GUARD") {
        match entry(load(&path), c"guard_init") {
            Some(f) => log(format!("guard said {}", f(get, library, init))),
            None => log("no guard".into()),
        }
    }
    if std::env::var_os("DMM_ASK").is_some() {
        log(format!("mods folder button: {:?}", ask::install()));
        let sentry = std::env::current_exe().unwrap_or_default().with_file_name("libsentry_orig.dll");
        let sentry = load(&sentry.to_string_lossy());
        if !sentry.is_null() && std::env::var_os("DMM_TRIAL_FIX").is_some() {
            log(format!("crash reporting: {:?}", crash::install(sentry)));
            log(format!("web certificates: {:?}", certificates::install()));
            log(format!("sound device changes: {:?}", sound::install()));
        }
    }
    let loader = std::env::var("DMM_TRIAL_LOADER").unwrap_or_default();
    let Some(f) = entry(load(&loader), c"sentry_gdextension_init") else {
        log("DefiladeSE didn't load, so the game was closed".into());
        std::process::exit(96);
    };
    let said = f(get, library, init);
    log(format!("DefiladeSE said {said}"));
    if std::env::var_os("DMM_TRIAL_BREAK").is_some() {
        damage_memory();
    }
    said
}
