//! Starts a separate copy of Defilade with the guard and the doors, or with the fence as well,
//! with nobody at the keyboard. It behaves like the game's own program: it takes the same
//! settings, prints what the game prints and ends with the game's code. So a script that
//! starts `Defilade.exe` in a copy can start this instead.
//!
//!   joined.exe --prepare     puts our library in place in the copy this is in
//!   joined.exe --undo        takes it out again
//!   joined.exe [settings]    plays. JOINED=guard (default), fence, both or none
//!
//! It belongs into the copy's `game` folder, with `joined-parts` beside it. Everything only
//! reports. Reports appear in `joined-reports` beside the `game` folder.
#[cfg(windows)]
fn main() {
    match joined::go() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("joined: {e}");
            std::process::exit(90);
        }
    }
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod joined {
    use containment::outside::{check, is_linked, only_errors, steam_folder, without_names, Outside, Round};
    use containment::{grant, launch_with, wait, Access, Mode};
    use std::env;
    use std::fs;
    use std::io::{Error, Result};
    use std::path::{Path, PathBuf};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    const SENTRY: &str = "libsentry.windows.release.x86_64.dll";
    const KEPT: &str = "libsentry_orig.dll";
    /// What was in the library's place before `--prepare`.
    const BEFORE: &str = "joined-before.dll";
    const LOADER: &str = "mods/DefiladeSE/dmm-loader.dll";

    fn fail<T>(why: impl Into<String>) -> Result<T> {
        Err(Error::other(why.into()))
    }

    fn has(file: &Path, word: &[u8]) -> bool {
        fs::read(file).is_ok_and(|b| b.windows(word.len()).any(|w| w == word))
    }

    fn prepare(game: &Path, parts: &Path) -> Result<()> {
        let (sentry, kept, before) = (game.join(SENTRY), game.join(KEPT), game.join(BEFORE));
        if before.exists() {
            return fail("already prepared. Use --undo first");
        }
        let stand_in = has(&sentry, b"libsentry_orig");
        if stand_in && !kept.is_file() {
            return fail("the game's own Sentry library is missing");
        }
        let loader = game.join(LOADER);
        if !loader.is_file() {
            if !(stand_in && has(&sentry, b"DefiladeSE")) {
                return fail("DefiladeSE isn't in this copy");
            }
            fs::copy(&sentry, &loader)?;
        }
        if !stand_in {
            fs::copy(&sentry, &kept)?;
        }
        fs::rename(&sentry, &before)?;
        fs::copy(parts.join("shim.dll"), &sentry)?;
        fs::write(game.join("steam_appid.txt"), "5246700")?;
        println!("Prepared.");
        Ok(())
    }

    fn undo(game: &Path) -> Result<()> {
        let before = game.join(BEFORE);
        if !before.is_file() {
            return fail("nothing to undo");
        }
        let _ = fs::remove_file(game.join(SENTRY));
        fs::rename(before, game.join(SENTRY))?;
        println!("Undone.");
        Ok(())
    }

    pub fn go() -> Result<i32> {
        let me = env::current_exe()?;
        let game = me.parent().unwrap().to_path_buf();
        let copy = game.parent().unwrap().to_path_buf();
        // Both ways of writing it, in case a link leads into Steam's folder.
        let real = fs::canonicalize(&game)?.to_string_lossy().to_lowercase();
        if real.contains("steamapps") || game.to_string_lossy().to_lowercase().contains("steamapps") {
            return fail("not in the real game. Use a separate copy");
        }
        if containment::is_administrator() {
            return fail("please don't start this as administrator");
        }
        let parts = game.join("joined-parts");
        let args: Vec<String> = env::args().skip(1).collect();
        match args.first().map(String::as_str) {
            Some("--prepare") => return prepare(&game, &parts).map(|()| 0),
            Some("--undo") => return undo(&game).map(|()| 0),
            _ => {}
        }
        if !game.join(BEFORE).is_file() {
            return fail("run joined.exe --prepare first");
        }
        let mode = env::var("JOINED").unwrap_or("guard".into());
        let (fence, guard) = match mode.as_str() {
            "none" => (false, false),
            "guard" => (false, true),
            "fence" => (true, false),
            "both" => (true, true),
            _ => return fail(format!("JOINED can't be {mode}")),
        };
        // Its own saves, never the player's.
        let folder = |name: &str| env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let (Some(data), Some(local)) = (folder("APPDATA"), folder("LOCALAPPDATA")) else {
            return fail("APPDATA and LOCALAPPDATA have to be set");
        };
        for f in [&data, &local] {
            fs::create_dir_all(f)?;
            if !fs::canonicalize(f)?.starts_with(fs::canonicalize(&copy)?) {
                return fail(format!("{} isn't in this copy. Set APPDATA and LOCALAPPDATA to folders in it", f.display()));
            }
        }
        let id = format!("{}-{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(), std::process::id());
        let temp = local.join(format!("joined-temp-{id}"));
        let home = local.join("joined-home");
        for f in ["AppData/LocalLow", "AppData/Local", "AppData/Roaming"] {
            fs::create_dir_all(home.join(f))?;
        }
        fs::create_dir_all(&temp)?;
        let reports = copy.join("joined-reports");
        fs::create_dir_all(&reports)?;
        let Some(steam) = steam_folder() else { return fail("I couldn't find Steam") };
        if fence {
            for f in [&game.join("mods"), &data, &local] {
                no_links(f)?;
                grant(&f.to_string_lossy(), Access::Change)?;
            }
            // Where a script beside the game puts its signals, if it has such a folder.
            if copy.join("results").is_dir() {
                no_links(&copy.join("results"))?;
                grant(&copy.join("results").to_string_lossy(), Access::Change)?;
            }
        }
        env::set_var("TEMP", &temp);
        env::set_var("TMP", &temp);
        let round = Round { game: &game, temp: &temp, parts: &parts, steam: &steam, fence, guard };
        let profile = env::var("USERPROFILE").unwrap_or_default();
        let mut said = String::new();
        if fence {
            let (good, how) = check(&round, &[format!("{profile}\\Documents")])?;
            said = format!("\n---- fence check\n{how}\n");
            if !good {
                return fail(format!("the fence didn't pass its check, so the game wasn't started\n{how}"));
            }
        }
        let mut outside = Outside::new(&round)?;
        if fence {
            env::set_var("USERPROFILE", &home);
        }
        let mut command = format!("\"{}\"", game.join("Defilade.exe").display());
        for a in &args {
            if a.contains('"') {
                return fail("settings with quotes don't work here");
            }
            command += &format!(" \"{}\"", a.trim_end_matches('\\'));
        }
        let begun = Instant::now();
        let (process, _) = launch_with(if fence { Mode::Tight } else { Mode::Medium }, &command, Some(&game.to_string_lossy()), true)?;
        let code = loop {
            outside.look();
            if let Some(code) = wait(process, 300) {
                break code as i32;
            }
        };
        let seconds = begun.elapsed().as_secs();
        let (report, own) = outside.end();
        let log = fs::read(data.join("Godot/app_userdata/Defilade/logs/godot.log")).unwrap_or_default();
        let log = only_errors(&String::from_utf8_lossy(&log));
        let text = format!("{mode}, closed after {seconds} s with code {code}\n{said}{report}\n---- game log\n{log}\n");
        fs::write(reports.join(format!("{id}.txt")), without_names(&text))?;
        if !own.is_empty() {
            fs::write(reports.join(format!("{id}-only-for-you.txt")), own)?;
        }
        Ok(code)
    }

    /// Permissions reach everything in a folder, also a file that has a second name in the real
    /// game, or what a link leads to.
    fn no_links(folder: &Path) -> Result<()> {
        for e in fs::read_dir(folder)? {
            let e = e?;
            let kind = e.file_type()?;
            let link = kind.is_symlink() || std::os::windows::fs::MetadataExt::file_attributes(&e.metadata()?) & 0x400 != 0;
            if link || (kind.is_file() && is_linked(&e.path())) {
                return fail(format!("{} is a link to somewhere else, so the fence isn't used", e.path().display()));
            }
            if kind.is_dir() {
                no_links(&e.path())?;
            }
        }
        Ok(())
    }
}
