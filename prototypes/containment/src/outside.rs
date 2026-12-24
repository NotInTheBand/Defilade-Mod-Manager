//! What the trials do outside the game while it runs: hear the guard's doors, help the overlay in
//! the fence, open the mods folder, and put together a report that can be sent around.
//!
//! The doors only report here. Nothing a mod does is held up or refused.

use crate::{ask, overlay, watch, GAME_SID};
use dmm_core::doors::{who, Desk, Pipe};
use dmm_core::game::Game;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Result;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Settings that change what the guard and the fence do. One left over from another round would
/// make a report say the wrong thing.
const OURS: [&str; 16] = [
    "DMM_GUARD", "DMM_GUARD_LOG", "DMM_GUARD_APP", "DMM_DOORS", "DMM_DOORS_UDP", "DMM_DOORS_PIPE", "DMM_DOORS_NET",
    "DMM_DOORS_WAYS", "DMM_STEAM", "DMM_ASK", "DMM_TRIAL_GUARD", "DMM_TRIAL_FIX", "DMM_TRIAL_OVERLAY",
    "DMM_FENCED", "DMM_MODE", "DMM_TRIAL_LOG",
];

pub struct Outside {
    game: Game,
    temp: PathBuf,
    pipe: Option<Arc<Pipe>>,
    asked: ask::Listener,
    stop: Arc<AtomicBool>,
    overlay: Option<JoinHandle<String>>,
    objects: Vec<String>,
    looked: Instant,
    said: Vec<String>,
    signs: String,
}

pub struct Round<'a> {
    /// The copy's game folder.
    pub game: &'a Path,
    /// Where the logs go. The game has to be allowed to write there.
    pub temp: &'a Path,
    /// With `guard.dll` and `ways.txt`.
    pub parts: &'a Path,
    pub steam: &'a Path,
    pub fence: bool,
    pub guard: bool,
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn read(p: &Path) -> String {
    fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

impl Outside {
    /// Sets what the game will read when it starts, which has to happen right after this.
    pub fn new(round: &Round) -> Result<Self> {
        let game = Game::at(round.game).ok_or_else(|| std::io::Error::other("no Defilade in the copy"))?;
        for v in OURS {
            env::remove_var(v);
        }
        for old in fs::read_dir(round.temp)?.flatten() {
            let name = old.file_name().to_string_lossy().into_owned();
            if ["shim.log", "guard.log"].contains(&name.as_str()) || name.starts_with("net-") {
                fs::remove_file(old.path())?;
            }
        }
        env::set_var("DMM_TRIAL", "1");
        env::set_var("DMM_TRIAL_LOG", round.temp.join("shim.log"));
        env::set_var("DMM_TRIAL_OVERLAY", round.steam.join("GameOverlayRenderer64.dll"));
        env::set_var("DMM_TRIAL_LOADER", round.game.join("mods/DefiladeSE/dmm-loader.dll"));
        env::set_var("ENABLE_VK_LAYER_VALVE_steam_overlay_1", "1");
        for v in ["SteamAppId", "SteamGameId", "SteamOverlayGameId"] {
            env::set_var(v, "5246700");
        }
        // The fence and the guard keep the game from opening Explorer, so it asks for that.
        let event = format!("Local\\defilade-ask-{}", std::process::id());
        let asked = ask::Listener::new(&event, &round.game.join("mods"))?;
        if round.fence || round.guard {
            env::set_var("DMM_ASK", &event);
        }
        let mut pipe = None;
        if round.guard {
            let name = format!("\\\\.\\pipe\\defilade-doors-{}", std::process::id());
            // Nothing is ever answered here, so there is nothing to keep.
            let desk = Desk::new(&game, &round.temp.join("no-answers.json"));
            pipe = Some(Pipe::new(name.clone(), desk, |_| ()).map_err(std::io::Error::other)?);
            env::set_var("DMM_TRIAL_GUARD", round.parts.join("guard.dll"));
            env::set_var("DMM_GUARD", "log");
            env::set_var("DMM_GUARD_LOG", round.temp.join("guard.log"));
            env::set_var("DMM_DOORS", "tell");
            env::set_var("DMM_STEAM", "tell");
            env::set_var("DMM_DOORS_PIPE", name);
            env::set_var("DMM_DOORS_NET", round.temp.join("net"));
            env::set_var("DMM_DOORS_WAYS", round.parts.join("ways.txt"));
        }
        // Steam's overlay is closed to the fenced game, so this opens the overlay's own objects
        // to it, from before the game starts until it ends.
        let stop = Arc::new(AtomicBool::new(false));
        let overlay = round.fence.then(|| {
            env::set_var("DMM_TRIAL_FIX", "1");
            let (stop, exe) = (stop.clone(), round.game.join("Defilade.exe"));
            std::thread::spawn(move || {
                let mut helper = overlay::Helper::new(&exe, "5246700");
                let (begun, mut said) = (Instant::now(), Vec::new());
                while !stop.load(Ordering::Relaxed) {
                    let ms = begun.elapsed().as_millis();
                    said.extend(helper.look().into_iter().map(|l| format!("{ms} ms: {l}")));
                    std::thread::sleep(Duration::from_millis(30));
                }
                said.join("\n")
            })
        });
        Ok(Self {
            game, temp: round.temp.into(), pipe, asked, stop, overlay,
            objects: vec![], looked: Instant::now(), said: vec![], signs: String::new(),
        })
    }

    /// To be called a few times a second while the game runs.
    pub fn look(&mut self) {
        if self.looked.elapsed().as_secs() >= 2 {
            self.looked = Instant::now();
            self.read_signs();
            for o in watch::steam_objects() {
                if !self.objects.contains(&o) {
                    self.objects.push(o);
                }
            }
        }
        if let Some(what) = self.asked.answer() {
            println!("{what}");
            self.said.push(what);
        }
    }

    /// Read again and again, because a mod can change or remove the file later.
    fn read_signs(&mut self) {
        let now = read(&self.game.dir.join("mods/dmm_signin/seen.jsonl"));
        if now.len() > self.signs.len() && now.len() < 100_000 {
            self.signs = now;
        }
    }

    /// What was seen, once for sending around and once for the player alone.
    pub fn end(mut self) -> (String, String) {
        self.stop.store(true, Ordering::Relaxed);
        let overlay = self.overlay.take().and_then(|t| t.join().ok()).unwrap_or_default();
        let (mut kinds, mut own) = (BTreeMap::<String, usize>::new(), String::new());
        if let Some(pipe) = &self.pipe {
            let questions = pipe.desk.lock().unwrap().questions().to_vec();
            for q in &questions {
                *kinds.entry(format!("{:?}", q.kind)).or_default() += 1;
                own += &format!("{} ({:?})\n", q.text, who(&self.game, q));
            }
        }
        let mut nets = String::new();
        for e in fs::read_dir(&self.temp).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("net-") {
                nets += &format!("{}\n", read(&e.path()));
            }
        }
        self.read_signs();
        let mut report = String::new();
        for (title, body) in [
            ("start", read(&self.temp.join("shim.log"))),
            ("script guard and doors", counted(&read(&self.temp.join("guard.log")))),
            ("network, without addresses", nets),
            ("what a player would have been told, by kind", kinds.iter().map(|(k, n)| format!("{n} x {k}\n")).collect()),
            ("sign-in windows", self.signs.lines().take(200).map(|l| format!("{l}\n")).collect()),
            ("mods folder", self.said.join("\n")),
            ("overlay objects opened to the game", overlay),
            ("Steam objects", self.objects.join("\n")),
        ] {
            report += &format!("\n---- {title}\n{}\n", last_part(&body));
        }
        (without_names(&report), own)
    }
}

/// The guard writes a line per call, so the same one can be there thousands of times.
pub fn counted(log: &str) -> String {
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for line in log.lines() {
        match seen.iter_mut().find(|(l, _)| *l == line) {
            Some((_, n)) => *n += 1,
            None => seen.push((line, 1)),
        }
    }
    seen.iter().map(|(l, n)| format!("{n} x {l}\n")).collect()
}

pub fn last_part(s: &str) -> &str {
    let mut start = s.len().saturating_sub(60_000);
    while !s.is_char_boundary(start) {
        start += 1;
    }
    &s[start..]
}

/// The game's log names the other players and their addresses, so only its errors are kept.
pub fn only_errors(log: &str) -> String {
    let keep = |l: &&str| {
        let l = l.trim_start();
        ["ERROR", "SCRIPT ERROR", "WARNING", "USER ERROR", "at:"].iter().any(|w| l.starts_with(w))
    };
    let lines: Vec<_> = log.lines().filter(keep).collect();
    format!("{} lines, of which errors and warnings:\n{}", log.lines().count(), lines.join("\n"))
}

/// Takes out the Windows user name, Steam ids and internet addresses.
pub fn without_names(s: &str) -> String {
    let mut s = s.to_string();
    if let Some(user) = env::var("USERNAME").ok().filter(|u| u.len() > 2) {
        s = s.replace(&user, "<user>").replace(&user.to_lowercase(), "<user>");
    }
    while let Some(at) = s.find("7656119") {
        let len = s[at..].chars().take_while(char::is_ascii_digit).count();
        s.replace_range(at..at + len, "<steam id>");
    }
    let is_part = |c: char| c.is_ascii_hexdigit() || c == '.' || c == ':';
    let mut out = String::new();
    let mut rest = s.as_str();
    while !rest.is_empty() {
        let word = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
        let (word, after) = if word == 0 {
            let next = rest.chars().next().unwrap().len_utf8();
            out += &rest[..next];
            rest = &rest[next..];
            continue;
        } else {
            rest.split_at(word)
        };
        let bare = word.trim_end_matches([':', '.']);
        let host = bare.rsplit_once(':').map_or(bare, |x| x.0);
        let is = |t: &str| t.parse::<std::net::IpAddr>().is_ok_and(|a| !a.is_loopback() && !a.is_unspecified());
        if is(bare) || is(host) {
            out += "<address>";
            out += &word[bare.len()..];
        } else {
            out += word;
        }
        rest = after;
    }
    out
}

/// Whether the file has a second name elsewhere, as the trial's link to the game's big file
/// does. Permissions belong to the file, so changing them here would change them there.
pub fn is_linked(file: &Path) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
    let Ok(f) = fs::File::open(file) else { return true };
    unsafe {
        let mut about: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        GetFileInformationByHandle(f.as_raw_handle().cast(), &mut about) == 0 || about.nNumberOfLinks > 1
    }
}

/// True if the fence holds and the game would work inside it. Uses `check.exe` in `parts`.
pub fn check(round: &Round, closed: &[String]) -> Result<(bool, String)> {
    let report = round.temp.join("check.txt");
    let _ = fs::remove_file(&report);
    let mut command = format!("\"{}\"", text(&round.parts.join("check.exe")));
    let open = [
        text(&report), text(&round.game.join("Defilade.pck")), text(&round.game.join("mods")),
        text(&round.steam.join("steamclient64.dll")),
    ];
    for a in open.iter().chain(closed) {
        command += &format!(" \"{a}\"");
    }
    let (process, _) = crate::launch(crate::Mode::Tight, &command, None)?;
    let code = crate::wait(process, 60_000);
    let said = read(&report);
    let bad = said.is_empty()
        || said.lines().any(|l| {
            (l.starts_with("need") && !l.ends_with(": YES")) || (l.starts_with("stop") && l.ends_with(": YES"))
        });
    Ok((!bad, format!("exit {code:?} for {GAME_SID}\n{said}")))
}

pub fn steam_folder() -> Option<PathBuf> {
    if let Some(steam) = env::var_os("DMM_TRIAL_STEAM") {
        return Some(steam.into());
    }
    let key = "HKCU\\Software\\Valve\\Steam";
    let out = std::process::Command::new("reg").args(["query", key, "/v", "SteamPath"]).output().ok()?;
    let out = String::from_utf8_lossy(&out.stdout).into_owned();
    Some(PathBuf::from(out.split("REG_SZ").nth(1)?.trim().replace('/', "\\")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_addresses_out_and_leaves_the_rest() {
        let said = without_names("joining 203.0.113.9:25650. at 12:30:05, v0.1.261 [2001:db8::7]:25650 on 127.0.0.1:25850 0xdead:beef add: face");
        assert_eq!(said, "joining <address>. at 12:30:05, v0.1.261 [<address>]:25650 on 127.0.0.1:25850 0xdead:beef add: face");
    }

    #[test]
    fn keeps_only_errors_of_the_game_log() {
        let said = only_errors("[net] Ann joined\nERROR: no\n   at: x (y.gd:3)\nAnn: hello\n");
        assert_eq!(said, "4 lines, of which errors and warnings:\nERROR: no\n   at: x (y.gd:3)");
    }
}
