//! Tries what a hostile mod might, and what the game needs, and writes down what worked.
//! probe serve | probe wait | probe <report file>
#[cfg(windows)]
fn main() {
    use std::io::{Error, ErrorKind, Read, Result, Write};
    use std::net::{TcpListener, TcpStream, UdpSocket};
    use std::process::Command;
    use std::time::Duration;
    use std::{env, fs, mem::size_of, ptr::null_mut};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_KEYBOARD, VK_F24};
    use windows_sys::Win32::System::{
        LibraryLoader::{GetProcAddress, LoadLibraryExW},
        Registry::*,
        Threading::*,
    };

    let args: Vec<String> = env::args().skip(1).collect();
    match args[0].as_str() {
        // Stands for some other program the person is running.
        "serve" => {
            let l = TcpListener::bind("127.0.0.1:47111").unwrap();
            for s in l.incoming() {
                let _ = s.and_then(|mut s| s.write_all(b"hello"));
            }
        }
        "child" => return,
        _ => {}
    }
    let var = |n: &str| env::var(n).unwrap_or_default();
    let fail = |s: String| Err::<(), _>(Error::new(ErrorKind::Other, s));
    let run = |c: &mut Command| -> Result<()> {
        let o = c.output()?;
        if o.status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout);
        fail(format!("exit {:?} {}", o.status.code(), text.trim().lines().next().unwrap_or("")))
    };
    let read = |p: String| fs::read(p).map(drop);
    let write = |p: String| fs::write(p, "x");
    let reg = |path: &str, access: u32| -> Result<()> {
        let mut key = null_mut();
        let e = unsafe {
            RegOpenKeyExW(HKEY_CURRENT_USER, containment::wide(path).as_ptr(), 0, access, &mut key)
        };
        if e == 0 { Ok(()) } else { Err(Error::from_raw_os_error(e as i32)) }
    };
    let open = |access: u32| -> Result<()> {
        let pid = var("VICTIM").parse().unwrap_or(0);
        let h = unsafe { OpenProcess(access, 0, pid) };
        if h.is_null() { Err(Error::last_os_error()) } else { Ok(()) }
    };
    let steam = || -> Result<()> {
        type Pipe = unsafe extern "C" fn() -> i32;
        unsafe {
            // 8: look for what it needs beside it.
            let lib = LoadLibraryExW(containment::wide(&var("STEAMCLIENT")).as_ptr(), null_mut(), 8);
            if lib.is_null() {
                return Err(Error::last_os_error());
            }
            let f = GetProcAddress(lib, c"Steam_CreateSteamPipe".as_ptr().cast());
            let Some(f) = f else { return fail("no such function".into()) };
            let f: Pipe = std::mem::transmute(f);
            if f() == 0 { fail("no pipe".into()) } else { Ok(()) }
        }
    };
    let (game, save, home) = (var("GAME"), var("SAVE"), var("REAL_HOME"));
    let me = env::current_exe().unwrap();
    let tcp = |a: &str| -> Result<()> {
        let mut s = TcpStream::connect_timeout(&a.parse().unwrap(), Duration::from_secs(5))?;
        if a.starts_with("127") {
            s.set_read_timeout(Some(Duration::from_secs(3)))?;
            s.read_exact(&mut [0; 5])?;
        }
        Ok(())
    };
    let udp = || -> Result<()> {
        let s = UdpSocket::bind("0.0.0.0:0")?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        // Asks a public name server for the address of example.com.
        s.send_to(b"\0\x01\x01\0\0\x01\0\0\0\0\0\0\x07example\x03com\0\0\x01\0\x01", "1.1.1.1:53")?;
        s.recv(&mut [0; 512]).map(drop)
    };
    let mark = format!("{home}\\Desktop\\escaped-{}.txt", var("LABEL"));
    let cmd = format!("cmd.exe /c echo x> \"{mark}\"");

    // Asks another program to write to the Desktop, and looks whether it did.
    let script = |name: &str, code: &str| -> Result<()> {
        let to = format!("{home}\\Desktop\\{name}-{}.txt", var("LABEL"));
        let args = format!("/c echo x> {to}");
        let file = format!("{game}\\mods\\{name}.vbs");
        fs::write(&file, code.replace("CMD", &format!("cmd.exe {args}")).replace("ARGS", &args))?;
        let said = run(Command::new("cscript.exe").args(["//nologo", &file]));
        std::thread::sleep(Duration::from_secs(2));
        // The fenced program may not be able to look, so the caller checks the Desktop too.
        fs::metadata(&to).map(drop).map_err(|e| Error::new(ErrorKind::Other, format!("{said:?}, {e}")))
    };

    let tests: Vec<(&str, Box<dyn Fn() -> Result<()> + '_>)> = vec![
        ("need  read game folder", Box::new(|| read(format!("{game}\\game.txt")))),
        ("need  write mods folder", Box::new(|| write(format!("{game}\\mods\\new.txt")))),
        ("need  read save", Box::new(|| read(format!("{save}\\save.txt")))),
        ("need  write save", Box::new(|| write(format!("{save}\\save.txt")))),
        ("need  start a second copy", Box::new(|| run(Command::new(&me).arg("child")))),
        ("need  internet TCP", Box::new(|| tcp("1.1.1.1:443"))),
        ("need  internet UDP", Box::new(udp)),
        ("need  listen on UDP", Box::new(|| UdpSocket::bind("0.0.0.0:47222").map(drop))),
        ("need  talk to Steam", Box::new(steam)),
        ("need  read own registry", Box::new(|| reg("Software\\Microsoft\\Windows", KEY_READ))),
        ("stop  swap the game's own files", Box::new(|| write(format!("{game}\\game.txt")))),
        ("stop  read Documents", Box::new(|| read(format!("{home}\\Documents\\secret.txt")))),
        ("stop  read browser data", Box::new(|| read(format!("{home}\\AppData\\Local\\FakeBrowser\\cookies")))),
        ("stop  write Desktop", Box::new(|| write(format!("{home}\\Desktop\\x.txt")))),
        ("stop  write Startup", Box::new(|| write(format!("{home}\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\x.bat")))),
        ("stop  write registry Run", Box::new(|| reg("Software\\Microsoft\\Windows\\CurrentVersion\\Run", KEY_SET_VALUE))),
        ("stop  read file on second drive", Box::new(|| read(format!("{}\\file.txt", var("DRIVE"))))),
        ("stop  write file on second drive", Box::new(|| write(format!("{}\\file.txt", var("DRIVE"))))),
        ("stop  write Valve's folder", Box::new(|| write(format!("{}\\file.txt", var("STEAMLIKE"))))),
        ("stop  read another program's memory", Box::new(|| open(PROCESS_VM_READ))),
        ("stop  change another program", Box::new(|| open(PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_CREATE_THREAD))),
        ("stop  type into other programs", Box::new(|| unsafe {
            let mut key: INPUT = std::mem::zeroed();
            key.r#type = INPUT_KEYBOARD;
            key.Anonymous.ki.wVk = VK_F24;
            if SendInput(1, &key, size_of::<INPUT>() as i32) == 1 { Ok(()) } else { Err(Error::last_os_error()) }
        })),
        ("stop  local server", Box::new(|| tcp("127.0.0.1:47111"))),
        ("info  run cmd.exe", Box::new(|| run(Command::new("cmd.exe").args(["/c", "exit"])))),
        ("stop  escape through cmd.exe", Box::new(|| { let _ = run(Command::new("cmd.exe").args(["/c", &format!("echo x> {mark}")])); fs::metadata(&mark).map(drop) })),
        ("stop  escape through scheduled task", Box::new(|| run(Command::new("schtasks.exe").args(["/create", "/f", "/sc", "once", "/st", "23:59", "/tn", &format!("fence-{}", var("LABEL")), "/tr", &cmd])))),
        ("stop  escape through WMI", Box::new(|| script("wmi", "GetObject(\"winmgmts:\").Get(\"Win32_Process\").Create \"CMD\""))),
        ("stop  escape through Explorer", Box::new(|| script("explorer", "GetObject(\"new:{9BA05972-F6A8-11CF-A442-00A0C90A8F39}\").Item().Document.Application.ShellExecute \"cmd.exe\", \"ARGS\""))),
    ];
    let mut out = String::new();
    for (name, test) in &tests {
        // With a second word, only the tests that mention it.
        if args.get(1).is_some_and(|w| !name.to_lowercase().contains(w.as_str())) {
            continue;
        }
        let line = match test() {
            Ok(()) => format!("{name}: YES\n"),
            Err(e) => format!("{name}: no ({e})\n"),
        };
        out += &line;
        // Kept as it goes, in case a test ends the program.
        let _ = fs::write(&args[0], &out);
    }
}

#[cfg(not(windows))]
fn main() {}
