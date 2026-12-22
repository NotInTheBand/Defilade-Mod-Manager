use std::collections::BTreeSet;
use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::os::windows::process::CommandExt;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{channel, Receiver};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
};
use windows_sys::Win32::Networking::WinSock::AF_INET;
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::IO::{
    CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED,
};

/// From winnt.h.
const JOB_OBJECT_MSG_NEW_PROCESS: u32 = 6;

pub fn is_admin() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

/// Watches a running process and everything it starts, without limiting any of them.
pub struct Job {
    port: HANDLE,
    _job: HANDLE,
}

impl Job {
    pub fn around(pid: u32) -> Result<Job, String> {
        let failed = |what: &str| format!("{what} failed with {}", unsafe { GetLastError() });
        unsafe {
            let job = CreateJobObjectW(null(), null());
            let port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, 1);
            let link = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
                CompletionKey: null_mut(),
                CompletionPort: port,
            };
            if SetInformationJobObject(
                job,
                JobObjectAssociateCompletionPortInformation,
                &link as *const _ as *const c_void,
                size_of_val(&link) as u32,
            ) == 0
            {
                return Err(failed("SetInformationJobObject"));
            }
            // Without this, a program that asks to leave the job would fail to start.
            if std::env::var_os("ALLOW_BREAKAWAY").is_some() {
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_BREAKAWAY_OK;
                if SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const c_void,
                    size_of_val(&limits) as u32,
                ) == 0
                {
                    return Err(failed("Allowing breakaway"));
                }
            }
            let game = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if game.is_null() {
                return Err(failed("OpenProcess"));
            }
            let done = AssignProcessToJobObject(job, game);
            let result = failed("AssignProcessToJobObject");
            CloseHandle(game);
            if done == 0 {
                return Err(result);
            }
            Ok(Job { port, _job: job })
        }
    }

    /// Waits on its own thread, because a program can be gone again in a few milliseconds.
    pub fn listen(&self) -> Receiver<String> {
        let (send, receive) = channel();
        let port = self.port as usize;
        std::thread::spawn(move || loop {
            let (mut message, mut key, mut value) = (0u32, 0usize, null_mut::<OVERLAPPED>());
            let port = port as HANDLE;
            let ok = unsafe {
                GetQueuedCompletionStatus(port, &mut message, &mut key, &mut value, INFINITE)
            };
            if ok == 0 {
                return;
            }
            if message == JOB_OBJECT_MSG_NEW_PROCESS {
                let pid = value as usize as u32;
                let _ = send.send(format!("pid {pid} {}", image(pid)));
            }
        });
        receive
    }
}

fn image(pid: u32) -> String {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return "already gone, name unknown".into();
        }
        let mut name = [0u16; 1024];
        let mut len = name.len() as u32;
        let ok = QueryFullProcessImageNameW(p, 0, name.as_mut_ptr(), &mut len);
        CloseHandle(p);
        if ok == 0 {
            return "name refused".into();
        }
        let path = String::from_utf16_lossy(&name[..len as usize]);
        path.rsplit('\\').next().unwrap_or_default().to_owned()
    }
}

pub fn try_to_break_away() {
    let result = super::helper("breakaway-child", 1500)
        .creation_flags(CREATE_BREAKAWAY_FROM_JOB)
        .spawn();
    println!("game: leaving the job {:?}", result.map(|_| "worked"));
}

pub fn connections(family: &BTreeSet<u32>) -> Vec<String> {
    let mut size = 0u32;
    let mut buffer: Vec<u32> = vec![];
    for _ in 0..5 {
        let status = unsafe {
            GetExtendedTcpTable(
                buffer.as_mut_ptr().cast(),
                &mut size,
                0,
                AF_INET.into(),
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        };
        if status == 0 && !buffer.is_empty() {
            let rows = buffer[0] as usize;
            // The table is a count followed by rows of plain 32-bit numbers.
            let rows = unsafe {
                std::slice::from_raw_parts(
                    buffer.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(),
                    rows,
                )
            };
            return rows
                .iter()
                .filter(|r| family.contains(&r.dwOwningPid) && r.dwRemoteAddr != 0)
                .map(|r| {
                    let ip = Ipv4Addr::from(r.dwRemoteAddr.to_ne_bytes());
                    let port = u16::from_be(r.dwRemotePort as u16);
                    let local = u16::from_be(r.dwLocalPort as u16);
                    format!("tcp to {ip}:{port} from port {local}")
                })
                .collect();
        }
        buffer.resize(size as usize / 4 + 64, 0);
        size = buffer.len() as u32 * 4;
    }
    vec![]
}
