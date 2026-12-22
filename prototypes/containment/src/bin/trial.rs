//! Tries the fence with the real game, without touching the real game.
//!
//! Everything happens in a folder called `trial` beside this program. The game's big file is
//! linked there while the game runs, and the rest, the mods and the saves are copies. No
//! permission of anything outside that folder is changed, so there is nothing to undo.
#[cfg(windows)]
fn main() {
    trial::menu();
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod trial {
    use containment::{grant, launch, wait, Access, Mode};
    use dmm_core::game::{Build, Game};
    use std::env;
    use std::fs;
    use std::io::{self, Error, Result, Write};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant, SystemTime};

    const APP: &str = "5246700";
    const PCK: &str = "Defilade.pck";
    const SENTRY: &str = "libsentry.windows.release.x86_64.dll";
    const SENTRY_KEPT: &str = "libsentry_orig.dll";

    struct Trial {
        /// The folder of this program.
        home: PathBuf,
        game: Game,
        steam: PathBuf,
        real_save: PathBuf,
    }

    fn ask(question: &str) -> String {
        print!("{question} ");
        let _ = io::stdout().flush();
        let mut answer = String::new();
        // The window was closed or the answers ran out.
        if io::stdin().read_line(&mut answer).unwrap_or(0) == 0 {
            std::process::exit(0);
        }
        answer.trim().to_string()
    }

    fn text(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    fn read(p: &Path) -> String {
        fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
    }

    fn fail<T>(why: &str) -> Result<T> {
        Err(Error::other(why))
    }

    fn copy_folder(from: &Path, to: &Path) -> Result<()> {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let (kind, to) = (entry.file_type()?, to.join(entry.file_name()));
            if kind.is_dir() {
                copy_folder(&entry.path(), &to)?;
            } else if kind.is_file() {
                fs::copy(entry.path(), to)?;
            }
        }
        Ok(())
    }

    fn is_stand_in(dll: &Path) -> bool {
        fs::read(dll).is_ok_and(|b| b.windows(14).any(|w| w == b"libsentry_orig"))
    }

    impl Trial {
        fn new() -> Result<Self> {
            if containment::is_administrator() {
                return fail("Please start this normally, not as administrator.");
            }
            let home = env::current_exe()?.parent().unwrap().to_path_buf();
            let game = match env::args_os().nth(1) {
                Some(folder) => Game::at(Path::new(&folder)),
                None => Game::detect(),
            };
            let Some(game) = game else {
                return fail("I couldn't find Defilade. Drag its folder onto this program instead.");
            };
            let steam = env::var_os("DMM_TRIAL_STEAM").map(PathBuf::from).or_else(steam_folder);
            let Some(steam) = steam else { return fail("I couldn't find Steam.") };
            let appdata = env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
            let real_save = appdata.join("Godot/app_userdata/Defilade");
            Ok(Self { home, game, steam, real_save })
        }

        fn folder(&self) -> PathBuf {
            self.home.join("trial")
        }

        fn at(&self, name: &str) -> PathBuf {
            self.folder().join(name)
        }

        fn unlink(&self) {
            let _ = fs::remove_file(self.at("game").join(PCK));
        }

        /// Makes the copies, unless an earlier run already did.
        fn prepare(&self) -> Result<()> {
            // Left behind if this was closed while the game ran.
            self.unlink();
            if self.at("ready").exists() {
                return Ok(());
            }
            self.clean()?;
            println!("Copying the game's small files, your mods and your saves...");
            for folder in ["game\\mods", "data\\Godot\\app_userdata\\Defilade", "local", "temp", "home\\AppData\\LocalLow", "home\\AppData\\Local", "home\\AppData\\Roaming"] {
                fs::create_dir_all(self.at(folder))?;
            }
            // Only new, empty folders of our own. The link comes later and is never included.
            for folder in ["game\\mods", "data", "local", "temp", "home"] {
                grant(&text(&self.at(folder)), Access::Change)?;
            }
            grant(&text(&self.at("game")), Access::Read)?;
            let (real, copy) = (&self.game.dir, self.at("game"));
            for entry in fs::read_dir(real)? {
                let entry = entry?;
                let name = entry.file_name();
                if entry.file_type()?.is_file() && name != PCK && name != SENTRY && name != SENTRY_KEPT {
                    fs::copy(entry.path(), copy.join(name))?;
                }
            }
            let sentry = [SENTRY, SENTRY_KEPT].map(|n| real.join(n)).into_iter();
            let Some(sentry) = sentry.into_iter().find(|p| p.is_file() && !is_stand_in(p)) else {
                return fail("The game's own Sentry file is missing.");
            };
            fs::copy(sentry, copy.join(SENTRY_KEPT))?;
            fs::copy(self.home.join("parts/shim.dll"), copy.join(SENTRY))?;
            fs::write(copy.join("steam_appid.txt"), APP)?;
            copy_folder(&real.join("mods"), &copy.join("mods"))?;
            if !copy.join("mods/DefiladeSE/dmm-loader.dll").is_file() {
                return fail("Install DefiladeSE with the mod manager and press Play once first.");
            }
            if self.real_save.is_dir() {
                copy_folder(&self.real_save, &self.at("data/Godot/app_userdata/Defilade"))?;
            }
            fs::write(self.at("ready"), "")
        }

        fn link(&self) -> Result<()> {
            fs::hard_link(self.game.dir.join(PCK), self.at("game").join(PCK)).map_err(|e| {
                Error::other(format!(
                    "Couldn't link the game's big file ({e}). Is this folder on the same drive as the game?"
                ))
            })
        }

        /// True if the fence holds and the game would work inside it.
        fn check(&self) -> Result<(bool, String)> {
            let report = self.at("temp/check.txt");
            let _ = fs::remove_file(&report);
            let mut command = format!("\"{}\"", text(&self.home.join("parts/check.exe")));
            let documents = env::var("USERPROFILE").unwrap_or_default() + "\\Documents";
            for a in [
                text(&report),
                text(&self.at("game").join(PCK)),
                text(&self.at("game/mods")),
                text(&self.steam.join("steamclient64.dll")),
                text(&self.real_save),
                documents,
            ] {
                command += &format!(" \"{a}\"");
            }
            let (process, _) = launch(Mode::Tight, &command, None)?;
            let code = wait(process, 60_000);
            let said = read(&report);
            let bad = said.is_empty()
                || said.lines().any(|l| {
                    (l.starts_with("need") && !l.ends_with(": YES"))
                        || (l.starts_with("stop") && l.ends_with(": YES"))
                });
            Ok((!bad, format!("exit {code:?}\n{said}")))
        }

        fn run(&self, fence: bool, guard: bool, slow: bool, watch: bool) -> Result<()> {
            while env::var_os("DMM_TRIAL_STEAM").is_none() && !steam_running() {
                ask("Please start Steam and sign in, then press Enter.");
            }
            if dmm_core::session::game_running(Build::Windows) {
                return fail("Defilade is already running. Please close it first.");
            }
            self.prepare()?;
            let game = self.at("game");
            let name = match (fence, guard) {
                (false, false) => "A - no protection",
                (true, false) => "B - fence",
                (false, true) => "C - script guard, only watching",
                (true, true) => "D - fence and script guard",
            };
            let name = format!("{name}{}", match (slow, watch) {
                (true, true) => ", slow start, watched",
                (true, false) => ", slow start",
                (false, true) => ", watched",
                _ => "",
            });
            if slow {
                let seconds = env::var("DMM_TRIAL_HOLD").unwrap_or("40".into());
                env::set_var("DMM_TRIAL_SLOW", seconds);
            } else {
                env::remove_var("DMM_TRIAL_SLOW");
            }
            let logs = ["shim.log", "guard.log"].map(|n| self.at("temp").join(n));
            for log in &logs {
                let _ = fs::remove_file(log);
            }
            // The game and Windows' own helpers then stay away from the real saves too.
            env::set_var("APPDATA", self.at("data"));
            env::set_var("LOCALAPPDATA", self.at("local"));
            env::set_var("TEMP", self.at("temp"));
            env::set_var("TMP", self.at("temp"));
            for v in ["SteamAppId", "SteamGameId", "SteamOverlayGameId"] {
                env::set_var(v, APP);
            }
            env::set_var("ENABLE_VK_LAYER_VALVE_steam_overlay_1", "1");
            env::set_var("DMM_TRIAL", "1");
            env::set_var("DMM_TRIAL_LOG", &logs[0]);
            env::set_var("DMM_TRIAL_OVERLAY", self.steam.join("GameOverlayRenderer64.dll"));
            env::set_var("DMM_TRIAL_LOADER", game.join("mods/DefiladeSE/dmm-loader.dll"));
            env::set_var("DMM_GUARD", "log");
            env::set_var("DMM_GUARD_LOG", &logs[1]);
            if guard {
                env::set_var("DMM_TRIAL_GUARD", self.home.join("parts/guard.dll"));
            } else {
                env::remove_var("DMM_TRIAL_GUARD");
            }

            self.link()?;
            let result = self.play(&game, fence, guard, watch);
            self.unlink();
            let (check, how) = result?;

            let mut answers = String::new();
            for q in [
                "Did the game open and look right?",
                "Did the F9 mod menu open?",
                "Did \"Open mods/ Folder\" in the F9 menu open the folder?",
                "Did saving and loading work?",
                "Did sound work?",
                "Did the Steam overlay open (Shift+Tab)?",
                "Did joining a lobby work?",
                "Did a battle work?",
            ] {
                let a = ask(&format!("{q} (y = yes, n = no, Enter = didn't try)"));
                answers += &format!("{q} {}\n", if a.is_empty() { "-" } else { &a });
            }
            answers += &format!("Notes: {}\n", ask("Anything else? (or Enter)"));

            let data = self.at("data/Godot/app_userdata/Defilade");
            let mut report = format!("######## {name}\n{how}\n\n{answers}");
            let crashes = self.keep_crash_reports(&data.join("sentry"));
            for (title, body) in [
                ("crash reports", crashes),
                ("fence check", check),
                ("start", read(&logs[0])),
                ("script guard", counted(&read(&logs[1]))),
                ("game log", read(&data.join("logs/godot.log"))),
                ("DefiladeSE", read(&game.join("mods/DefiladeSE/defiladese_native.log"))),
                ("DefiladeSE scripts", read(&game.join("mods/DefiladeSE/defiladese_runtime.log"))),
            ] {
                report += &format!("\n---- {title}\n{}\n", last_part(&body));
            }
            let path = self.home.join("Send this.txt");
            let mut file = fs::OpenOptions::new().append(true).create(true).open(path)?;
            file.write_all(without_names(&report).as_bytes())?;
            println!("\nSaved to \"Send this.txt\".");
            Ok(())
        }

        /// Copies the game's new crash reports next to the program, because "X" deletes the
        /// trial's own folder. Says which they are.
        fn keep_crash_reports(&self, sentry: &Path) -> String {
            let kept = self.home.join("Crash reports");
            let mut said = Vec::new();
            for entry in fs::read_dir(sentry.join("reports")).into_iter().flatten().flatten() {
                let to = kept.join(entry.file_name());
                if entry.path().extension().is_none_or(|e| e != "dmp") || to.exists() {
                    continue;
                }
                let copied = fs::create_dir_all(&kept).and_then(|()| fs::copy(entry.path(), &to));
                said.push(format!("{}: {copied:?}", entry.file_name().to_string_lossy()));
            }
            said.join("\n")
        }

        /// Returns what the check said, and how the game ended.
        fn play(&self, game: &Path, fence: bool, guard: bool, watch: bool) -> Result<(String, String)> {
            let (good, check) = self.check()?;
            if fence && !good {
                println!("{check}");
                let path = self.home.join("Send this.txt");
                let mut file = fs::OpenOptions::new().append(true).create(true).open(path)?;
                file.write_all(without_names(&format!("######## fence not used\n{check}")).as_bytes())?;
                return fail("The fence didn't pass its check, so the game wasn't started. Please send back \"Send this.txt\".");
            }
            let command = format!("\"{}\"", text(&game.join("Defilade.exe")));
            // The fence and the guard keep the game from opening Explorer, so it asks this
            // program to.
            let event = format!("Local\\defilade-ask-{}", std::process::id());
            let mut asked = containment::ask::Listener::new(&event, &game.join("mods"))?;
            // The graphics driver keeps compiled shaders in the person's profile, which is closed
            // to the fenced game. This leads it to a folder of the copy instead.
            let profile = env::var_os("USERPROFILE").unwrap_or_default();
            let fix = fence && env::var_os("DMM_TRIAL_NO_FIX").is_none();
            if fix {
                env::set_var("USERPROFILE", self.at("home"));
                env::set_var("DMM_TRIAL_FIX", "1");
            } else {
                env::remove_var("DMM_TRIAL_FIX");
            }
            if fence || guard {
                env::set_var("DMM_ASK", &event);
            } else {
                env::remove_var("DMM_ASK");
            }
            // Steam's overlay is closed to the fenced game too, so this opens the overlay's own
            // objects to it, from before the game starts until it ends.
            let stop = Arc::new(AtomicBool::new(false));
            let stopped = stop.clone();
            let mut helper = fix
                .then(|| containment::overlay::Helper::new(&game.join("Defilade.exe"), APP));
            let begun = Instant::now();
            let overlay = std::thread::spawn(move || {
                let mut said = Vec::new();
                while !stopped.load(Ordering::Relaxed) {
                    if let Some(h) = &mut helper {
                        let ms = begun.elapsed().as_millis();
                        said.extend(h.look().into_iter().map(|l| format!("{ms} ms: {l}")));
                    }
                    std::thread::sleep(Duration::from_millis(30));
                }
                said.join("\n")
            });
            std::thread::sleep(Duration::from_millis(200));
            let since = SystemTime::now();
            // Windows gives a game that is watched from its first moment a much slower way of
            // keeping memory, and Defilade then hangs at the start. This turns that off.
            if watch {
                env::set_var("_NO_DEBUG_HEAP", "1");
            } else {
                env::remove_var("_NO_DEBUG_HEAP");
            }
            let mode = if fence { Mode::Tight } else { Mode::Medium };
            let launched = launch(mode, &command, Some(&text(game)));
            env::set_var("USERPROFILE", &profile);
            if launched.is_err() {
                stop.store(true, Ordering::Relaxed);
            }
            let (process, id) = launched?;
            let watcher = watch.then(|| {
                let folder = self.home.join("Crash reports");
                std::thread::spawn(move || containment::debugger::follow(id, &folder))
            });
            println!("The game is starting. Keep this window open until you have closed the game.");
            let mut requests = String::new();
            let mut objects: Vec<String> = Vec::new();
            let mut looked = Instant::now();
            let code = loop {
                if looked.elapsed().as_secs() >= 2 {
                    looked = Instant::now();
                    for o in containment::watch::steam_objects() {
                        if !objects.contains(&o) {
                            objects.push(o);
                        }
                    }
                }
                if let Some(what) = asked.answer() {
                    println!("{what}");
                    requests += &format!("\n{what}");
                }
                if let Some(code) = wait(process, 300) {
                    break code;
                }
            };
            // Battles run in copies of the game that can outlive the first.
            while dmm_core::session::game_running(Build::Windows) {
                std::thread::sleep(Duration::from_secs(1));
            }
            let seconds = begun.elapsed().as_secs();
            stop.store(true, Ordering::Relaxed);
            let opened = overlay.join().unwrap_or_default();
            let seen = watcher.map_or("not asked to".into(), |w| w.join().unwrap_or_default());
            Ok((
                check,
                format!(
                    "closed after {seconds}s with code {code} (0 = normal){requests}\n\n---- watching for a crash\n{seen}\n\n---- overlay objects opened to the game\n{opened}\n\n---- shader caches changed in this round\n{}\n\n---- Steam objects\n{}\n\n---- Steam's overlay logs\n{}",
                    self.shader_caches(Path::new(&profile), since),
                    objects.join("\n"),
                    self.overlay_logs(since)
                ),
            ))
        }

        /// Where the graphics driver kept shaders, to see whether it can in the fence.
        fn shader_caches(&self, profile: &Path, since: SystemTime) -> String {
            let real = profile.join("AppData");
            let mut said = String::new();
            for (name, folder) in [
                ("yours, LocalLow", real.join("LocalLow/NVIDIA")),
                ("yours, Local", real.join("Local/NVIDIA")),
                ("the copy's, home", self.at("home")),
                ("the copy's, local", self.at("local")),
                ("the copy's, game data", self.at("data")),
            ] {
                let mut found = Vec::new();
                changed(&folder, since, &mut found);
                found.retain(|(p, _)| text(p).to_lowercase().contains("cache"));
                let size: u64 = found.iter().map(|(_, s)| s).sum();
                said += &format!("{name}: {} files, {size} bytes\n", found.len());
                let mut folders: Vec<_> = found
                    .iter()
                    .filter_map(|(p, _)| p.strip_prefix(&folder).ok()?.parent().map(text))
                    .collect();
                folders.dedup();
                for f in folders.iter().take(5) {
                    said += &format!("   {f}\n");
                }
            }
            said
        }

        /// What Steam's overlay wrote about this round, without its lists of loaded files.
        fn overlay_logs(&self, since: SystemTime) -> String {
            let mut all = String::new();
            for entry in fs::read_dir(self.steam.join("logs")).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                let new = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= since);
                if new && name.contains("overlay") {
                    all += &format!("## {name}\n");
                    let log = read(&entry.path());
                    let lines: Vec<_> = log.lines().filter(|l| !is_module(l)).collect();
                    for line in &lines[lines.len().saturating_sub(150)..] {
                        all += &format!("{line}\n");
                    }
                }
            }
            all
        }

        fn clean(&self) -> Result<()> {
            self.unlink();
            match fs::remove_dir_all(self.folder()) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        }
    }

    fn changed(folder: &Path, since: SystemTime, found: &mut Vec<(PathBuf, u64)>) {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(about) = entry.metadata() else { continue };
            if about.is_dir() {
                changed(&entry.path(), since, found);
            } else if about.modified().is_ok_and(|t| t >= since) {
                found.push((entry.path(), about.len()));
            }
        }
    }

    /// "… - 07: user32.dll - (00007FFF07750000 to 00007FFF07915000)"
    fn is_module(line: &str) -> bool {
        line.ends_with(')') && line.contains("dll - (0000")
    }

    fn steam_folder() -> Option<PathBuf> {
        let key = "HKCU\\Software\\Valve\\Steam";
        let out = std::process::Command::new("reg").args(["query", key, "/v", "SteamPath"]).output().ok()?;
        let out = String::from_utf8_lossy(&out.stdout).into_owned();
        Some(PathBuf::from(out.split("REG_SZ").nth(1)?.trim().replace('/', "\\")))
    }

    fn steam_running() -> bool {
        let out = std::process::Command::new("tasklist").args(["/fi", "imagename eq steam.exe"]).output();
        out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("steam.exe"))
    }

    /// The guard writes a line per call, so the same one can be there thousands of times.
    fn counted(log: &str) -> String {
        let mut seen: Vec<(&str, usize)> = Vec::new();
        for line in log.lines() {
            match seen.iter_mut().find(|(l, _)| *l == line) {
                Some((_, n)) => *n += 1,
                None => seen.push((line, 1)),
            }
        }
        seen.iter().map(|(l, n)| format!("{n} x {l}\n")).collect()
    }

    fn last_part(s: &str) -> &str {
        let mut start = s.len().saturating_sub(60_000);
        while !s.is_char_boundary(start) {
            start += 1;
        }
        &s[start..]
    }

    /// Takes out the Windows user name and Steam ids.
    fn without_names(s: &str) -> String {
        let mut s = s.to_string();
        if let Some(user) = env::var("USERNAME").ok().filter(|u| u.len() > 2) {
            s = s.replace(&user, "<user>").replace(&user.to_lowercase(), "<user>");
        }
        while let Some(at) = s.find("7656119") {
            let len = s[at..].chars().take_while(char::is_ascii_digit).count();
            s.replace_range(at..at + len, "<steam id>");
        }
        s
    }

    pub fn menu() {
        println!("Fence trial for Defilade\n\nThis plays a separate copy. Your game, mods and saves stay as they are.\n");
        let trial = match Trial::new() {
            Ok(t) => t,
            Err(e) => {
                ask(&format!("{e}\n\nPress Enter to close."));
                return;
            }
        };
        trial.unlink();
        loop {
            println!("\nA  Play without protection (to compare with)\nB  Play inside the fence\nC  Play with the script guard, which only watches\nD  Play with both\nX  Delete the copy and close");
            let choice = ask("\nType a letter and press Enter:").to_lowercase();
            let words: Vec<&str> = choice.split_whitespace().collect();
            // "b slow" is for finding out why the overlay sometimes comes late, and "b watch"
            // for what runs when the game crashes.
            let (slow, watch) = (words.contains(&"slow"), words.contains(&"watch"));
            let result = match words.first().copied().unwrap_or_default() {
                "a" => trial.run(false, false, slow, watch),
                "b" => trial.run(true, false, slow, watch),
                "c" => trial.run(false, true, slow, watch),
                "d" => trial.run(true, true, slow, watch),
                "x" => match trial.clean() {
                    Ok(()) => return println!("Deleted. You can now delete this folder too."),
                    e => e,
                },
                _ => continue,
            };
            if let Err(e) = result {
                println!("\n{e}");
            }
        }
    }
}
