//! Tries the list of names and the update check in a copy of the game, with nobody at the
//! keyboard: `try_names <copy of the game> <new results folder> [arguments for the game]`
//!
//! It starts the copy twice, to the main menu only, and closes it again. Between the two it
//! acts as if Steam had updated the game: it raises the build number and adds a made-up name
//! to the first list, which is then "gone" in the second. A small mod of its own uses that name.
//! Set APPDATA to a throwaway folder first, and never give it the real install.
//!
//! The results folder is also a `DMM_CONFIG_DIR`, for looking at the outcome in the window.
//! Its `names` folder comes from the game, so it stays on that computer.

use dmm_core::{extender, game::Game, names, session};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const MAIN: &str = "res://scripts/core/game.gd";
const MADE_UP: &str = "dmm_made_up_name";
const LONGEST: Duration = Duration::from_secs(240);

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(dir), Some(results)) = (args.next(), args.next()) else {
        return Err("Give a copy of the game and a folder for the results".into());
    };
    let extra: Vec<_> = args.collect();
    let (dir, results) = (std::path::absolute(dir)?, PathBuf::from(results));
    let game = Game::at(&dir).ok_or("Defilade isn't in that folder")?;
    if dir.components().any(|c| c.as_os_str() == "steamapps") {
        return Err("That is a Steam install. Use a copy elsewhere".into());
    }
    if session::active(&game) {
        return Err("A Defilade is running. Close it first".into());
    }
    if extender::status(&game) != extender::Status::Installed {
        return Err("DefiladeSE isn't ready in that copy".into());
    }
    let outer = dir
        .parent()
        .and_then(Path::parent)
        .ok_or("No room for Steam's file")?;
    let steam = outer.join("appmanifest_5246700.acf");
    let own_mod = game.mod_roots[0].join("dmm_try_names");
    if steam.exists() || own_mod.exists() || results.exists() {
        return Err(format!(
            "Remove {}, {} and {} first",
            steam.display(),
            own_mod.display(),
            results.display()
        )
        .into());
    }
    let store = results.join("names");
    fs::create_dir_all(&results)?;
    fs::create_dir(&own_mod)?;
    fs::write(
        own_mod.join("mod.json"),
        json!({ "id": "dmm_try_names", "name": "Try names" }).to_string(),
    )?;
    let script = format!("extends Node\nfunc _mod_init(_api):\n\tpass\nfunc never_called(api):\n\tapi.get_game().{MADE_UP} = 1\n");
    fs::write(own_mod.join("main.gd"), script)?;
    fs::write(
        results.join("settings.json"),
        json!({ "game_dir": game.dir, "check_updates": false }).to_string(),
    )?;
    fs::write(
        results.join("developer.json"),
        json!({ "on": true }).to_string(),
    )?;

    let mut report = Report {
        file: results.join("report.txt"),
        text: String::new(),
        failed: false,
    };
    let done = rounds(&game, &store, &steam, &extra, &mut report);
    if let Err(e) = &done {
        report.check(&format!("finished ({e})"), false);
    }
    println!(
        "When you have looked at it in the window, remove:\n  {}\n  {}",
        steam.display(),
        own_mod.display()
    );
    match report.failed {
        true => Err("Something failed, see report.txt".into()),
        false => Ok(()),
    }
}

struct Report {
    file: PathBuf,
    text: String,
    failed: bool,
}

impl Report {
    /// Saved after each line, in case the run is cut short.
    fn say(&mut self, line: &str) {
        println!("{line}");
        self.text += &format!("{line}\n");
        let _ = fs::write(&self.file, &self.text);
    }

    fn check(&mut self, what: &str, ok: bool) {
        self.failed |= !ok;
        self.say(&format!("{} {what}", if ok { "ok  " } else { "FAIL" }));
    }
}

fn rounds(
    game: &Game,
    store: &Path,
    steam: &Path,
    extra: &[std::ffi::OsString],
    report: &mut Report,
) -> Result<()> {
    let build = |n: u32| {
        fs::write(
            steam,
            format!("\"AppState\"\n{{\n\t\"StateFlags\"\t\t\"4\"\n\t\"buildid\"\t\t\"{n}\"\n}}\n"),
        )
    };
    let latest = store.join("latest.json");

    build(1)?;
    play(game, store, extra, report)?;
    let mut list = read(&latest)?;
    let scripts = list["scripts"].as_object().map_or(0, |s| s.len());
    let names: usize = list["scripts"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, s)| s["names"].as_object().map_or(0, |n| n.len()))
        .sum();
    let asleep = list["not_loaded"].as_array().map_or(0, Vec::len);
    report.say(&format!(
        "     {scripts} scripts, {names} names, {asleep} scripts not loaded"
    ));
    report.check(
        "nothing to report after the first list",
        names::affected(game, store).mods.is_empty(),
    );

    names::prepare(game, store)?;
    report.check(
        "no helper for a version that is written down",
        !helper(game).exists(),
    );

    let made_up =
        json!({ "kind": "variable", "text": format!("var {MADE_UP}: int"), "types": ["int"] });
    let main = list["scripts"][MAIN]["names"]
        .as_object_mut()
        .ok_or("game.gd isn't in the list")?;
    main.insert(MADE_UP.into(), made_up);
    fs::write(&latest, list.to_string())?;
    build(2)?;
    play(game, store, extra, report)?;
    let changes = read(&store.join("changes.json"))?;
    let changes = changes["updates"][0]["changes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    // The names themselves come from the game, so only the first few, for finding out why.
    let others: Vec<_> = changes.iter().filter(|c| c["name"] != MADE_UP).collect();
    report.check("the made-up name is gone", others.len() < changes.len());
    report.check(
        &format!(
            "two runs of one version give the same list ({} differences)",
            others.len()
        ),
        others.is_empty(),
    );
    for c in others.iter().take(10) {
        report.say(&format!("     {} {} {}", c["what"], c["script"], c["name"]));
    }
    let found = names::affected(game, store).mods;
    let told: Vec<_> = found
        .iter()
        .map(|m| format!("{} ({})", m.name, m.uses.len()))
        .collect();
    report.check(
        &format!("only the mod that uses it is named: {}", told.join(", ")),
        told == ["Try names (1)"],
    );
    Ok(())
}

fn helper(game: &Game) -> PathBuf {
    game.mod_roots[0].join("dmm_names")
}

fn read(file: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}

/// What the app does from Play until the window is refreshed after the game.
fn play(
    game: &Game,
    store: &Path,
    extra: &[std::ffi::OsString],
    report: &mut Report,
) -> Result<()> {
    names::prepare(game, store)?;
    report.check(
        "the helper is in place",
        helper(game).join("mod.json").exists(),
    );
    let mut child = None;
    let mut guard = None;
    let started = session::play(
        game,
        true,
        || {
            let dir = game.dir.clone();
            guard = Some(std::thread::spawn(move || {
                session::guard(&dir, None, None, None)
            }));
            // It notes what the game's files look like, before the game starts.
            std::thread::sleep(Duration::from_secs(1));
            Ok(())
        },
        || {
            let run = Command::new(game.dir.join("Defilade.exe"))
                .args(extra)
                .current_dir(&game.dir)
                .spawn();
            child = Some(run.map_err(|e| e.to_string())?);
            Ok(())
        },
    );
    let begun = Instant::now();
    if let Some(child) = &mut child {
        let list = helper(game).join("names.json");
        while !list.exists() && begun.elapsed() < LONGEST && child.try_wait()?.is_none() {
            std::thread::sleep(Duration::from_secs(1));
        }
        report.check(
            &format!(
                "the list was written, {} s after the start",
                begun.elapsed().as_secs()
            ),
            list.exists(),
        );
        std::thread::sleep(Duration::from_secs(5));
        close(child)?;
    }
    started?;
    guard
        .ok_or("no guard")?
        .join()
        .map_err(|_| "the guard panicked")??;
    let at = Instant::now();
    names::collect(game, store)?;
    report.check(
        &format!("the list was kept, in {} ms", at.elapsed().as_millis()),
        store.join("latest.json").exists(),
    );
    report.check("the helper is gone", !helper(game).exists());
    let library = fs::read(game.dir.join("libsentry.windows.release.x86_64.dll"))?;
    let loader = library.windows(10).any(|w| w == b"DefiladeSE");
    report.check("the game's own library is back", !loader);
    Ok(())
}

/// Asks first, as a click on the window's close button would.
fn close(child: &mut Child) -> Result<()> {
    if cfg!(windows) {
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string()])
            .status();
        for _ in 0..20 {
            if child.try_wait()?.is_some() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    let _ = child.kill();
    child.wait()?;
    Ok(())
}
