//! The person's side of the doors out of the game: what a mod wants to reach, and what the
//! person said to it.
//!
//! A library inside the game (`prototypes/guard`) holds a mod's connection, link or library
//! until it hears an answer from here. The answer has to be given outside the game, because a
//! mod could press any button inside it. Everything that comes from the game may be written by
//! a mod, so it is only ever shown, compared or checked, never trusted.

use crate::{check, game::Game, mods, text, write_json, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Questions the person may get in one game. A mod that makes up addresses gets no more.
const MOST: usize = 40;
const LONGEST: usize = 2000;
const MAX_LIBRARY: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Web,
    Home,
    ThisPc,
    Udp,
    UdpHome,
    /// Match data to an address that somebody typed.
    Match,
    /// Looks for the router, to let others reach this PC.
    Router,
    Link,
    Clipboard,
    Screen,
    Microphone,
    Code,
    // Through Steam's library, which acts as the player. These always come with the word "use".
    SteamSend,
    SteamBrowser,
    SteamName,
    SteamSignIn,
    SteamFriends,
    SteamItems,
    SteamFiles,
    SteamProgress,
    SteamSettings,
    SteamOther,
}

impl Kind {
    fn parse(word: &str) -> Option<Kind> {
        serde_json::from_value(json!(word)).ok()
    }

    fn word(self) -> String {
        let word = json!(self);
        word.as_str().unwrap_or_default().into()
    }

    /// Words in a mod's scripts that go with this, for guessing which mod it was.
    fn signs(self) -> &'static [&'static str] {
        match self {
            Kind::Clipboard => &["clipboard_get"],
            Kind::Screen => &["screen_get_image", "screen_get_pixel"],
            Kind::Microphone => &[
                "AudioStreamMicrophone",
                "input_device",
                "startVoiceRecording",
            ],
            Kind::Link => &["shell_open", "activateGameOverlayToWebPage"],
            Kind::SteamSend => &["connectP2P", "sendMessageToUser", "sendP2PPacket"],
            Kind::SteamBrowser => &["createBrowser", "loadURL"],
            Kind::SteamName => &[
                "inviteUserTo",
                "replyToFriendMessage",
                "sendClanChatMessage",
            ],
            Kind::SteamSignIn => &["getAuthSessionTicket", "EncryptedAppTicket"],
            Kind::SteamFriends => &["getFriendCount", "getFriendByIndex", "getUserSteamFriends"],
            Kind::SteamItems => &["transferItemQuantity", "consumeItem", "subscribeItem"],
            Kind::SteamFiles => &["fileWrite", "fileRead", "fileDelete", "fileForget"],
            Kind::SteamProgress => &["setAchievement", "clearAchievement", "resetAllStats"],
            Kind::SteamSettings => &["ConfigValue"],
            Kind::Router => &["UPNP"],
            _ => &[],
        }
    }

    fn is_steam(self) -> bool {
        self.word().starts_with("steam-")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Say {
    /// Until the game closes.
    Yes,
    Always,
    /// Until the game closes.
    No,
    Never,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Question {
    pub number: usize,
    pub kind: Kind,
    /// The address, link or file, fit to show.
    pub what: String,
    pub text: String,
    /// Waits for an answer. The rest was only noticed.
    pub open: bool,
    #[serde(skip)]
    raw: String,
    /// What the file was when it was asked about.
    #[serde(skip)]
    print: Option<String>,
}

/// What to do after hearing or answering something.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// A line for every running copy of the game.
    Send(String),
    /// A link the person agreed to. It is opened from here, not from the game.
    Open(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Saved {
    kind: Kind,
    what: String,
    /// Of a library's contents, so another version of it is a new question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    print: Option<String>,
    yes: bool,
}

pub struct Desk {
    mods: Vec<PathBuf>,
    file: PathBuf,
    saved: Vec<Saved>,
    questions: Vec<Question>,
    /// Answers for this game, by kind and what.
    said: BTreeMap<(Kind, String), bool>,
}

impl Desk {
    /// `file` keeps what the person answered for good. If it is damaged, everything is asked
    /// again, and it is only replaced once there is a new answer to keep.
    pub fn new(game: &Game, file: &Path) -> Desk {
        let saved = fs::read(file).ok();
        let saved = saved.and_then(|b| serde_json::from_slice(&b).ok());
        Desk {
            mods: game.mod_roots.clone(),
            file: file.into(),
            saved: saved.unwrap_or_default(),
            questions: vec![],
            said: BTreeMap::new(),
        }
    }

    pub fn questions(&self) -> &[Question] {
        &self.questions
    }

    /// Takes one line from the game.
    pub fn hear(&mut self, line: &str) -> Vec<Act> {
        let mut parts = line.trim_end_matches(['\r', '\n']).splitn(3, '\t');
        let (Some(verb), Some(kind), Some(what)) = (parts.next(), parts.next(), parts.next())
        else {
            return vec![];
        };
        let Some(kind) = Kind::parse(kind) else {
            return vec![];
        };
        let open = match verb {
            "ASK" => kind != Kind::Link,
            "LINK" => kind == Kind::Link && is_web(what),
            _ => false,
        };
        let seen = verb == "SAW";
        if what.is_empty() || what.len() > LONGEST || !(open || seen) {
            return vec![];
        }
        if kind.is_steam() && what != "use" {
            return vec![];
        }
        let print = match kind {
            Kind::Code => match self.fingerprint(what) {
                Some(print) => Some(print),
                // Nothing to say yes to. The game goes on without it.
                None => return vec![],
            },
            _ => None,
        };
        if open && kind != Kind::Link {
            let session = self.said.get(&(kind, what.into())).copied();
            let saved = self.saved.iter().find(|s| s.kind == kind && s.what == what);
            let saved = saved.filter(|s| !s.yes || s.print == print).map(|s| s.yes);
            if let Some(yes) = session.or(saved) {
                return vec![answer(kind, what, yes)];
            }
        }
        // Other copies of the game ask the same.
        let known = |q: &&mut Question| q.kind == kind && q.raw == what;
        if let Some(q) = self.questions.iter_mut().find(known) {
            // A link the person said no to doesn't come back in this game.
            let refused = self.said.get(&(kind, what.into())) == Some(&false);
            q.open |= open && !refused;
            q.print = print;
            return vec![];
        }
        // There are only a few about Steam, so they always fit, whatever a mod made up before.
        if kind.is_steam() || self.questions.len() < MOST {
            let shown = text::one_line(what, 300);
            self.questions.push(Question {
                number: self.questions.len(),
                kind,
                text: sentence(kind, &shown),
                what: shown,
                open,
                raw: what.into(),
                print,
            });
        }
        vec![]
    }

    /// What the person chose. A link is opened once, and never by itself later.
    pub fn answer(&mut self, number: usize, say: Say) -> Result<Vec<Act>> {
        let q = self.questions.get(number).filter(|q| q.open);
        let q = q.ok_or("That question is no longer open")?.clone();
        let yes = matches!(say, Say::Yes | Say::Always);
        let mut done = vec![];
        if q.kind == Kind::Link {
            if yes {
                done.push(Act::Open(q.raw.clone()));
            }
        } else if yes && q.print.is_some() && q.print != self.fingerprint(&q.raw) {
            return Err("That file has changed since the game asked. Start the game again".into());
        } else {
            done.push(answer(q.kind, &q.raw, yes));
        }
        self.questions[number].open = false;
        self.said.insert((q.kind, q.raw.clone()), yes);
        if matches!(say, Say::Always | Say::Never) && q.kind != Kind::Link {
            self.saved.retain(|s| s.kind != q.kind || s.what != q.raw);
            self.saved.push(Saved {
                kind: q.kind,
                what: q.raw,
                print: q.print,
                yes,
            });
            write_json(&self.file, &json!(self.saved), "Could not save your answer")?;
        }
        Ok(done)
    }

    /// Of a library in the mods folder, named by the game as `mod/folder/file.dll`.
    fn fingerprint(&self, what: &str) -> Option<String> {
        let parts: Vec<_> = what.split(['\\', '/']).collect();
        if parts.len() < 2 || !parts.iter().all(|p| mods::is_plain_name(p)) {
            return None;
        }
        // The guard only knows the folder beside the game, which comes first on Windows.
        let path = parts
            .iter()
            .fold(self.mods.first()?.clone(), |p, x| p.join(x));
        let file = fs::File::open(path).ok()?;
        if !file
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_LIBRARY)
        {
            return None;
        }
        let (mut file, mut hash, mut part) = (file, Sha256::new(), vec![0; 65536]);
        loop {
            match file.read(&mut part).ok()? {
                0 => break,
                n => hash.update(&part[..n]),
            }
        }
        Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }
}

fn answer(kind: Kind, what: &str, yes: bool) -> Act {
    let word = if yes { "YES" } else { "NO" };
    Act::Send(format!("{word}\t{}\t{what}\n", kind.word()))
}

/// A page for the browser. Everything else, such as `steam://run`, does more than show one.
fn is_web(link: &str) -> bool {
    let shows = link.starts_with("https://") || link.starts_with("http://");
    shows && !link.contains(|c: char| c.is_control() || c.is_whitespace() || c == '"')
}

fn sentence(kind: Kind, what: &str) -> String {
    match kind {
        Kind::Web => format!("A mod wants to connect to {what}. It could send or fetch anything."),
        Kind::Home => format!("A mod wants to connect to {what}, a device in your home network."),
        Kind::ThisPc => format!("A mod wants to connect to another program on this PC ({what})."),
        Kind::Udp => format!("The game or a mod sends data to {what}. Matches do this too."),
        Kind::UdpHome => format!("The game or a mod sends data to {what} in your home network."),
        Kind::Match => format!("The game sends match data to {what}. If you are hosting or joining by address and this is the other player, say yes."),
        Kind::Router => "The game or a mod looks for your router, to let others reach this PC. Hosting by address does this too.".into(),
        Kind::Link => format!("A mod wants to open {what} in your browser."),
        Kind::Clipboard => "A mod wants to read what you last copied.".into(),
        Kind::Screen => "A mod wants a picture of your whole screen, not just the game.".into(),
        Kind::Microphone => "A mod wants to use your microphone.".into(),
        Kind::SteamSend => "A mod wants to send data through Steam to an account outside your lobby.".into(),
        Kind::SteamBrowser => "A mod wants to use Steam's browser, where you may be signed in.".into(),
        Kind::SteamName => "A mod wants to do something on Steam in your name, such as inviting or writing to friends.".into(),
        Kind::SteamSignIn => "A mod wants a Steam sign-in ticket, which proves to others that it is you.".into(),
        Kind::SteamFriends => "A mod wants to read your Steam friends or groups.".into(),
        Kind::SteamItems => "A mod wants to change your Steam items, purchases or Workshop.".into(),
        Kind::SteamFiles => "A mod wants to read or change files in your Steam Cloud for this game.".into(),
        Kind::SteamProgress => "A mod wants to change your Steam achievements or scores for this game.".into(),
        Kind::SteamSettings => "A mod wants to change how Steam connects you. That could show others your internet address.".into(),
        Kind::SteamOther => "The game or a mod used a function of Steam that we don't know yet.".into(),
        Kind::Code => format!(
            "A mod brings program code ({what}). Once it runs, nothing can hold it back. It starts with the next game."
        ),
    }
}

/// Which mod it probably was.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    /// These have the address, or the function for it, in their files.
    Named(Vec<String>),
    /// None has it, but these can go online.
    Could(Vec<String>),
    /// Someone hides it.
    Unknown,
}

/// Goes through the files of every mod that is on, so not for the thread that answers the game.
pub fn who(game: &Game, q: &Question) -> Who {
    let on: Vec<_> = mods::list(game).into_iter().filter(|m| m.enabled).collect();
    let name = |m: &mods::Mod| text::one_line(&m.name, 80);
    if q.kind == Kind::Code {
        let folder = q.raw.split(['\\', '/']).next().unwrap_or_default();
        let own = on.iter().filter(|m| m.entry.eq_ignore_ascii_case(folder));
        return match own.map(name).collect::<Vec<_>>() {
            none if none.is_empty() => Who::Unknown,
            own => Who::Named(own),
        };
    }
    let mut words: Vec<String> = vec![];
    match q.kind {
        Kind::Link => words.extend(host(&q.raw)),
        Kind::Web | Kind::Home | Kind::Udp | Kind::UdpHome | Kind::Match => {
            words.push(q.raw.clone())
        }
        Kind::ThisPc => {}
        _ => words.extend(q.kind.signs().iter().map(|s| s.to_string())),
    }
    let has = |words: &[String]| -> Vec<String> {
        let found = on
            .iter()
            .filter(|m| mentions(&mods::path_of(game, m), words));
        found.map(name).collect()
    };
    let named = if words.is_empty() {
        vec![]
    } else {
        has(&words)
    };
    if !named.is_empty() {
        return Who::Named(named);
    }
    let could = match q.kind {
        Kind::Link => has(&q
            .kind
            .signs()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()),
        Kind::Clipboard | Kind::Screen | Kind::Microphone | Kind::Router => vec![],
        kind if kind.is_steam() => has(&["\"Steam\"".into()]),
        _ => {
            let online = |m: &&mods::Mod| {
                let found = check::folder(&mods::path_of(game, m));
                found.iter().any(|f| f.kind == check::Kind::Internet)
            };
            on.iter().filter(online).map(name).collect()
        }
    };
    if could.is_empty() {
        Who::Unknown
    } else {
        Who::Could(could)
    }
}

fn host(link: &str) -> Option<String> {
    let rest = link.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?.to_lowercase();
    (!host.is_empty()).then_some(host)
}

/// Whether one of the words is in a file of this folder, in any case. Looks at a limited amount.
fn mentions(dir: &Path, words: &[String]) -> bool {
    let words: Vec<_> = words.iter().map(|w| w.to_ascii_lowercase()).collect();
    let (mut dirs, mut left) = (vec![dir.to_path_buf()], 5000);
    while let Some(at) = dirs.pop() {
        for e in fs::read_dir(at).into_iter().flatten().flatten() {
            left -= 1;
            if left == 0 {
                return false;
            }
            let (path, kind) = (e.path(), e.file_type());
            if kind.as_ref().is_ok_and(|t| t.is_dir()) {
                dirs.push(path);
            } else if kind.is_ok_and(|t| t.is_file()) && !check::is_media(&path) {
                let mut text = vec![];
                let file = fs::File::open(&path);
                let read = file.and_then(|f| f.take(8 << 20).read_to_end(&mut text));
                text.make_ascii_lowercase();
                let there = |w: &String| memchr::memmem::find(&text, w.as_bytes()).is_some();
                if read.is_ok() && words.iter().any(there) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(windows)]
pub use pipe::Pipe;

#[cfg(windows)]
mod pipe {
    use super::{Act, Desk};
    use crate::Result;
    use std::io::Error;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::Pipes::*;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// How many copies of the game can talk at once. A battle runs in a second one.
    const COPIES: usize = 8;
    const PAUSE: Duration = Duration::from_millis(20);

    /// Full access for the person and Windows. The fenced game (`prototypes/containment`) may
    /// read and write, but not put up a pipe of the same name to answer in our place.
    /// The person is named by their id: with "OW", for the owner, Windows refuses the fenced game.
    fn who_may() -> Result<String> {
        unsafe {
            let failed = || Error::last_os_error().to_string();
            let mut own = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut own) == 0 {
                return Err(failed());
            }
            // Of u64 so that the structure in it is aligned. An id has at most 68 bytes.
            let (mut buf, mut len) = ([0u64; 32], 0);
            let size = size_of_val(&buf) as u32;
            let got = GetTokenInformation(own, TokenUser, buf.as_mut_ptr().cast(), size, &mut len);
            let why = failed();
            CloseHandle(own);
            if got == 0 {
                return Err(why);
            }
            let mut text = null_mut();
            let user = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            if ConvertSidToStringSidW(user, &mut text) == 0 {
                return Err(failed());
            }
            let n = (0..).take_while(|&i| *text.add(i) != 0).count();
            let user = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            LocalFree(text.cast());
            Ok(format!(
                "D:(A;;GA;;;SY)(A;;GA;;;{user})(A;;0x12019B;;;S-1-9-5246700-1)"
            ))
        }
    }

    /// Handles are plain numbers, and each is used by one thread at a time.
    struct End(HANDLE);
    unsafe impl Send for End {}
    impl Drop for End {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Answers the game. `open` shows a link the person agreed to.
    pub struct Pipe {
        pub name: String,
        /// What came up since the game copies last looked.
        outbox: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
        open: Box<dyn Fn(&str) + Send + Sync>,
        pub desk: Arc<Mutex<Desk>>,
    }

    fn make(name: &str, first: bool) -> Result<End> {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let may = who_may()?;
        unsafe {
            let mut sd = null_mut();
            let made = ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(&may).as_ptr(),
                1,
                &mut sd,
                null_mut(),
            );
            if made == 0 {
                return Err(Error::last_os_error().to_string());
            }
            let sa = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let flags = if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
            let pipe = CreateNamedPipeW(
                wide(name).as_ptr(),
                PIPE_ACCESS_DUPLEX | flags,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                COPIES as u32,
                65536,
                65536,
                0,
                &sa,
            );
            let e = Error::last_os_error();
            LocalFree(sd);
            if pipe == INVALID_HANDLE_VALUE {
                return Err(e.to_string());
            }
            Ok(End(pipe))
        }
    }

    impl Pipe {
        /// Listens until it is dropped.
        pub fn new(
            name: String,
            desk: Desk,
            open: impl Fn(&str) + Send + Sync + 'static,
        ) -> Result<Arc<Pipe>> {
            // The first one, so nobody else already answers under this name.
            let first = make(&name, true)?;
            let pipe = Arc::new(Pipe {
                name,
                outbox: Arc::default(),
                stop: Arc::default(),
                open: Box::new(open),
                desk: Arc::new(Mutex::new(desk)),
            });
            let mut next = Some(first);
            for _ in 0..COPIES {
                let end = match next.take() {
                    Some(end) => end,
                    None => make(&pipe.name, false)?,
                };
                let weak = Arc::downgrade(&pipe);
                let stop = pipe.stop.clone();
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let there = unsafe { ConnectNamedPipe(end.0, null_mut()) } != 0
                            || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
                        if there {
                            let mut sent = 0;
                            let mut text = vec![];
                            while weak
                                .upgrade()
                                .is_some_and(|p| p.talk(&end, &mut text, &mut sent))
                            {
                                std::thread::sleep(PAUSE);
                            }
                        } else {
                            std::thread::sleep(PAUSE);
                        }
                        unsafe { DisconnectNamedPipe(end.0) };
                    }
                });
            }
            Ok(pipe)
        }

        pub fn act(&self, acts: Vec<Act>) {
            for act in acts {
                match act {
                    Act::Send(line) => self.outbox.lock().unwrap().push(line),
                    Act::Open(link) => (self.open)(&link),
                }
            }
        }

        /// One look at one copy of the game. False once it is gone.
        fn talk(&self, end: &End, text: &mut Vec<u8>, sent: &mut usize) -> bool {
            let mut there = 0;
            unsafe {
                if PeekNamedPipe(end.0, null_mut(), 0, null_mut(), &mut there, null_mut()) == 0 {
                    return false;
                }
                if there > 0 {
                    let mut part = [0u8; 4096];
                    let mut n = 0;
                    if ReadFile(end.0, part.as_mut_ptr(), 4096, &mut n, null_mut()) == 0 {
                        return false;
                    }
                    text.extend(&part[..n as usize]);
                    if text.len() > 65536 {
                        return false;
                    }
                }
            }
            while let Some(at) = text.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = text.drain(..=at).collect();
                let acts = self
                    .desk
                    .lock()
                    .unwrap()
                    .hear(&String::from_utf8_lossy(&line));
                self.act(acts);
            }
            // Every copy hears every answer, also those given before it started.
            let new = self.outbox.lock().unwrap()[*sent..].to_vec();
            *sent += new.len();
            let new = new.concat();
            let mut n = 0;
            new.is_empty()
                || unsafe {
                    WriteFile(end.0, new.as_ptr(), new.len() as u32, &mut n, null_mut()) != 0
                }
        }
    }

    impl Drop for Pipe {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            // Wakes the threads that wait for a copy of the game.
            let wide: Vec<u16> = self.name.encode_utf16().chain([0]).collect();
            for _ in 0..COPIES {
                unsafe {
                    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, OPEN_EXISTING};
                    let h = CreateFileW(
                        wide.as_ptr(),
                        0x80000000,
                        0,
                        null(),
                        OPEN_EXISTING,
                        0,
                        null_mut(),
                    );
                    if h != INVALID_HANDLE_VALUE {
                        CloseHandle(h);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};

    fn desk(dir: &Path) -> (Game, Desk) {
        let g = game(dir);
        let d = Desk::new(&g, &dir.join("doors.json"));
        (g, d)
    }

    #[test]
    fn asks_once_and_remembers_what_was_said_for_good() {
        let t = tempfile::tempdir().unwrap();
        let (g, mut d) = desk(t.path());
        for _ in 0..3 {
            assert_eq!(d.hear("ASK\tweb\texample.com\n"), []);
        }
        assert_eq!(d.hear("ASK\tweb\tother.example"), []);
        assert_eq!(d.questions().len(), 2);
        let yes = vec![Act::Send("YES\tweb\texample.com\n".into())];
        let no = vec![Act::Send("NO\tweb\tother.example\n".into())];
        assert_eq!(d.answer(0, Say::Always).unwrap(), yes);
        assert_eq!(d.answer(1, Say::No).unwrap(), no);
        assert!(d.answer(1, Say::Yes).is_err());
        // A copy of the game hears the same.
        assert_eq!(d.hear("ASK\tweb\tother.example"), no);
        // The next game only knows the lasting one.
        let mut d = Desk::new(&g, &t.path().join("doors.json"));
        assert_eq!(d.hear("ASK\tweb\texample.com"), yes);
        assert_eq!(d.hear("ASK\tweb\tother.example"), []);
        // The same name as something else is another question.
        assert_eq!(d.hear("ASK\thome\texample.com"), []);
        assert_eq!(d.questions().len(), 2);
    }

    #[test]
    fn a_library_that_changed_is_a_new_question() {
        let t = tempfile::tempdir().unwrap();
        let (g, mut d) = desk(t.path());
        add(&g.mod_roots[0], "Fast", "");
        let dll = g.mod_roots[0].join("Fast/fast.dll");
        fs::write(&dll, "one").unwrap();
        let line = "ASK\tcode\tfast\\fast.dll";
        // Windows doesn't mind the case, other systems do.
        let line = if cfg!(windows) {
            line.into()
        } else {
            line.replace("fast\\", "Fast\\")
        };
        assert_eq!(d.hear(&line), []);
        fs::write(&dll, "two").unwrap();
        assert!(d.answer(0, Say::Always).is_err());
        assert_eq!(d.hear(&line), []);
        assert_eq!(d.answer(0, Say::Always).unwrap().len(), 1);
        assert_eq!(who(&g, &d.questions()[0]), Who::Named(vec!["Fast".into()]));
        let mut d = Desk::new(&g, &t.path().join("doors.json"));
        assert_eq!(d.hear(&line).len(), 1);
        fs::write(&dll, "three").unwrap();
        let mut d = Desk::new(&g, &t.path().join("doors.json"));
        assert_eq!(d.hear(&line), []);
        assert!(d.questions()[0].open);
        // Nothing outside the mods folder is even looked at.
        for bad in [
            "..\\x.dll",
            "C:\\x.dll",
            "\\\\server\\share\\x.dll",
            "x.dll",
            "Fast\\..\\x.dll",
        ] {
            assert_eq!(d.hear(&format!("ASK\tcode\t{bad}")), []);
        }
        assert_eq!(d.questions().len(), 1);
    }

    #[test]
    fn steam_has_its_own_questions_with_nothing_personal_in_them() {
        let t = tempfile::tempdir().unwrap();
        let (g, mut d) = desk(t.path());
        for n in 0..MOST + 5 {
            d.hear(&format!("ASK\tweb\t{n}.example"));
        }
        assert_eq!(d.questions().len(), MOST);
        // Every kind the library in the game can send.
        let header = include_str!("../../../prototypes/guard/steam.h");
        let mut kinds: Vec<_> = header
            .split('"')
            .filter(|w| w.starts_with("steam-"))
            .collect();
        kinds.sort();
        kinds.dedup();
        assert_eq!(kinds.len(), 10);
        for kind in &kinds {
            d.hear(&format!("ASK\t{kind}\t76561190000000001"));
            d.hear(&format!("ASK\t{kind}\tuse"));
        }
        assert_eq!(d.questions().len(), MOST + kinds.len());
        let yes = vec![Act::Send("YES\tsteam-browser\tuse\n".into())];
        assert_eq!(d.answer(MOST, Say::Always).unwrap(), yes);
        assert_eq!(d.hear("ASK\tsteam-browser\tuse"), yes);
        let root = &g.mod_roots[0];
        for (id, script) in [
            ("gifts", "Engine.get_singleton(\"Steam\").createBrowser()"),
            ("lobby", "Engine.get_singleton(\"Steam\").getLobbyOwner(1)"),
        ] {
            add(root, id, "");
            fs::write(root.join(id).join("main.gd"), script).unwrap();
        }
        let q = |kind| d.questions().iter().find(|q| q.kind == kind).unwrap();
        let named = who(&g, q(Kind::SteamBrowser));
        assert_eq!(named, Who::Named(vec!["gifts".into()]));
        let could = who(&g, q(Kind::SteamItems));
        assert!(matches!(could, Who::Could(both) if both.len() == 2));
    }

    #[test]
    fn opens_only_web_pages_and_only_once() {
        let t = tempfile::tempdir().unwrap();
        let (_, mut d) = desk(t.path());
        for bad in [
            "steam://run/1",
            "file:///c:/x.bat",
            "https://a b",
            "https://a\"b",
            "ms-x:y",
        ] {
            assert_eq!(d.hear(&format!("LINK\tlink\t{bad}")), []);
        }
        // Can't be passed off as something with an answer that stays.
        assert_eq!(d.hear("ASK\tlink\thttps://a.example"), []);
        assert!(d.questions().is_empty());
        d.hear("LINK\tlink\thttps://a.example/x");
        let open = vec![Act::Open("https://a.example/x".into())];
        assert_eq!(d.answer(0, Say::Always).unwrap(), open);
        assert!(!t.path().join("doors.json").exists());
        assert_eq!(d.hear("LINK\tlink\thttps://a.example/x"), []);
        assert!(d.questions()[0].open);
        d.answer(0, Say::No).unwrap();
        d.hear("LINK\tlink\thttps://a.example/x");
        assert!(!d.questions()[0].open);
    }

    /// Two copies of the game, and nobody else answering under the same name.
    #[cfg(windows)]
    #[test]
    fn talks_to_every_copy_of_the_game() {
        use std::io::{BufRead, BufReader, Write};
        let t = tempfile::tempdir().unwrap();
        let (g, d) = desk(t.path());
        let name = format!(r"\\.\pipe\dmm-test-{}", std::process::id());
        let (opened, seen) = std::sync::mpsc::channel();
        let open = move |link: &str| opened.send(link.to_string()).unwrap();
        let pipe = Pipe::new(name.clone(), d, open).unwrap();
        let second = Desk::new(&g, &t.path().join("doors.json"));
        assert!(Pipe::new(name.clone(), second, |_| ()).is_err());
        let copy = || {
            let mut file = fs::OpenOptions::new();
            file.read(true).write(true).open(&name).unwrap()
        };
        let (mut a, b) = (copy(), copy());
        a.write_all(b"ASK\tweb\ta.example\nLINK\tlink\thttps://b.example\n")
            .unwrap();
        let begun = std::time::Instant::now();
        while pipe.desk.lock().unwrap().questions().len() < 2 {
            assert!(begun.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        for number in 0..2 {
            let acts = pipe.desk.lock().unwrap().answer(number, Say::Yes).unwrap();
            pipe.act(acts);
        }
        for copy in [a, b] {
            let mut line = String::new();
            BufReader::new(copy).read_line(&mut line).unwrap();
            assert_eq!(line, "YES\tweb\ta.example\n");
        }
        assert_eq!(seen.recv().unwrap(), "https://b.example");
    }

    #[test]
    fn copes_with_whatever_a_mod_sends() {
        let t = tempfile::tempdir().unwrap();
        let (_, mut d) = desk(t.path());
        for odd in [
            "",
            "\t\t",
            "ASK",
            "ASK\tweb",
            "ASK\tweb\t",
            "ASK\tnew\tx",
            "YES\tweb\ta.example",
        ] {
            assert_eq!(d.hear(odd), []);
        }
        assert_eq!(d.hear(&format!("ASK\tweb\t{}", "a".repeat(5000))), []);
        assert!(d.questions().is_empty());
        d.hear("ASK\tweb\t\u{202e}moc.example");
        assert_eq!(d.questions()[0].what, "moc.example");
        for i in 0..500 {
            d.hear(&format!("ASK\tweb\t{i}.example"));
        }
        assert_eq!(d.questions().len(), MOST);
        fs::write(t.path().join("doors.json"), "{").unwrap();
        let mut d = Desk::new(&game(t.path()), &t.path().join("doors.json"));
        assert_eq!(d.hear("ASK\tweb\ta.example"), []);
    }

    #[test]
    fn guesses_which_mod_it_was() {
        let t = tempfile::tempdir().unwrap();
        let (g, mut d) = desk(t.path());
        let root = &g.mod_roots[0];
        for (id, script) in [
            (
                "news",
                "var h := HTTPRequest.new()\nh.request(\"https://News.example/list\")",
            ),
            ("quiet", "extends Node"),
            ("paste", "DisplayServer.clipboard_get()"),
        ] {
            add(root, id, "");
            fs::write(root.join(id).join("main.gd"), script).unwrap();
        }
        let mut ask = |line: &str| {
            d.hear(line);
            who(&g, d.questions().last().unwrap())
        };
        let named = |s: &str| Who::Named(vec![s.into()]);
        assert_eq!(ask("ASK\tweb\tnews.example"), named("news"));
        assert_eq!(
            ask("ASK\tweb\thidden.example"),
            Who::Could(vec!["news".into()])
        );
        assert_eq!(ask("ASK\tclipboard\tread"), named("paste"));
        assert_eq!(ask("ASK\tscreen\tpicture"), Who::Unknown);
        assert_eq!(ask("LINK\tlink\thttps://x@news.example/?a"), named("news"));
    }
}
