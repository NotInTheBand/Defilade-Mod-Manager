//! Loads a mod that is turned off into the game that is running, without a restart.
//!
//! DefiladeSE looks for mods only when the game starts, and its own reload restarts all of
//! them. While a modded game runs, a small helper mod of ours waits for the manager to ask,
//! loads that one mod and answers. `play` puts it in place and the guard takes it out again.

use crate::{
    ctx,
    game::Game,
    mods::{self, read_json, Mod},
    order::Key,
    text::one_line,
    write_json, Result,
};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Also its id. `install` refuses a mod that calls itself this.
pub(crate) const FOLDER: &str = "dmm_live";
const SCRIPT: &str = include_str!("../live/main.gd");
const REQUEST: &str = "request.json";
const ANSWER: &str = "answer.json";
/// A large mod can hold the game up for a while.
const PATIENCE: Duration = Duration::from_secs(20);
/// Far more than anyone loads in one game.
const MAX_LOADED: usize = 200;

fn folder(game: &Game) -> Option<PathBuf> {
    Some(game.mod_roots.first()?.join(FOLDER))
}

fn manifest() -> Value {
    json!({
        "id": FOLDER,
        "name": "Load now",
        "version": "1",
        "author": "Defilade Mod Management",
        "description": "Lets Defilade Mod Management load a mod while Defilade runs. Only here while you play.",
        "priority": -1_500_000,
        "entry": "main.gd",
    })
}

/// True only for exactly what we wrote. Anything else with this name has to stay visible.
pub(crate) fn is_ours(dir: &Path) -> bool {
    let known = |e: fs::DirEntry| {
        ["mod.json", "main.gd", REQUEST, "request.json.tmp", ANSWER]
            .iter()
            .any(|n| e.file_name() == *n)
    };
    dir.file_name().is_some_and(|n| n == FOLDER)
        && fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(known)))
        && fs::read_to_string(dir.join("main.gd")).is_ok_and(|s| s == SCRIPT)
        && read_json(&dir.join("mod.json")).is_ok_and(|m| m == manifest())
}

pub(crate) fn prepare(game: &Game) -> Result<()> {
    let what = "Could not set up loading mods while Defilade runs";
    clean(game);
    let dir = folder(game).ok_or("No mod folder found")?;
    if dir.exists() {
        // From another version of the app, or not ours at all. Either way it is kept.
        mods::retire(&game.mod_roots[0], &dir)?;
    }
    ctx(fs::create_dir_all(&dir), what)?;
    // Without a mod.json the folder does nothing yet.
    ctx(fs::write(dir.join("main.gd"), SCRIPT), what)?;
    write_json(&dir.join("mod.json"), &manifest(), what)?;
    // It can be switched off in the F9 menu like any mod.
    mods::switch_on_in_game(game, FOLDER)
}

/// It does no harm if it stays, so a failure doesn't matter.
pub(crate) fn clean(game: &Game) {
    if let Some(dir) = folder(game).filter(|d| is_ours(d)) {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Whether the game that is running has the helper.
pub fn is_there(game: &Game) -> bool {
    folder(game).is_some_and(|d| is_ours(&d))
}

/// Whether a part of the mod only starts together with the game: DefiladeSE opens libraries in
/// this folder before anything else.
pub fn needs_restart(game: &Game, m: &Mod) -> bool {
    mods::path_of(game, m).join("native").is_dir()
}

/// What was loaded this way, by folder name. Mods can write to this, so it is only good for
/// what does no harm if it is wrong.
pub(crate) fn loaded(game: &Game) -> Vec<String> {
    let dir = folder(game).filter(|d| is_ours(d));
    let request = dir.and_then(|d| read_json(&d.join(REQUEST)).ok());
    names(&request.unwrap_or_default())
}

fn names(request: &Value) -> Vec<String> {
    let all = request["loaded"].as_array().into_iter().flatten();
    let all = all.filter_map(|v| v.as_str()).map(String::from);
    all.take(MAX_LOADED).collect()
}

/// Loads a mod that is off into the running game and leaves it on. If the game says no, or
/// doesn't answer, everything is as before. The caller has made sure that the person accepted
/// what the mod can do.
pub fn load(game: &Game, key: &Key) -> Result<Mod> {
    load_within(game, key, PATIENCE)
}

fn load_within(game: &Game, key: &Key, patience: Duration) -> Result<Mod> {
    let dir = folder(game).filter(|d| is_ours(d));
    let dir = dir.ok_or("The game that is running can't load mods. Start it with Play here.")?;
    let all = mods::list(game);
    let m = all.into_iter().find(|m| Key::of(m) == *key);
    let m = m.ok_or_else(|| format!("\"{}\" is no longer there", key.entry))?;
    if m.enabled {
        return Err(format!("{} is already on", m.name));
    }
    if let Some(problem) = &m.problem {
        return Err(format!("{}: {problem}", m.name));
    }
    if !m.missing.is_empty() {
        let needs = m.missing.join(", ");
        return Err(format!("{} needs {needs}. Load that first.", m.name));
    }
    // A battle in a process of its own reads the mods from `mods`, so it has to be there.
    let moved = !m.active_folder;
    if moved {
        mods::move_to(game, &m, true)?;
    }
    let now = Mod {
        active_folder: true,
        ..m.clone()
    };
    let asked = ask(&dir, &now, patience);
    if asked.is_err() && moved {
        // A file the game holds on to can keep it from moving. Then it is on from the next start.
        if let Err(e) = mods::move_to(game, &now, false) {
            return asked.map(|()| now).map_err(|why| format!("{why}\n{e}"));
        }
    }
    asked.map(|()| now)
}

fn ask(dir: &Path, m: &Mod, patience: Duration) -> Result<()> {
    let what = "Could not reach Defilade";
    let (request, answer) = (dir.join(REQUEST), dir.join(ANSWER));
    let last = read_json(&request).unwrap_or_default();
    let number = last["number"].as_u64().unwrap_or(0) + 1;
    let mut loaded = names(&last);
    let mut asked = json!({"number": number, "id": m.id, "folder": m.entry, "loaded": loaded});
    write_json(&request, &asked, what)?;
    let begun = Instant::now();
    let said = || {
        let said = read_json(&answer).ok()?;
        (said["number"].as_u64() == Some(number))
            .then(|| said["problem"].as_str().map(String::from))
    };
    let mut found = said();
    while found.is_none() && begun.elapsed() < patience {
        std::thread::sleep(Duration::from_millis(100));
        found = said();
    }
    match found.flatten().as_deref() {
        Some("") => {
            loaded.push(m.entry.clone());
            asked["loaded"] = json!(loaded);
            // Only for the report on this game.
            let _ = write_json(&request, &asked, what);
            Ok(())
        }
        Some(problem) => Err(format!(
            "{} wasn't loaded. {}",
            m.name,
            one_line(problem, 300)
        )),
        None => {
            // Nobody may load it later, when it is off again.
            asked["id"] = json!("");
            let _ = write_json(&request, &asked, what);
            Err(format!("Defilade didn't answer, so {} wasn't loaded. Wait until you see the main menu, and try again.", m.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};

    /// Answers like the helper in the game, once.
    fn answer(g: &Game, problem: &'static str) -> std::thread::JoinHandle<Value> {
        let dir = folder(g).unwrap();
        let last = read_json(&dir.join(REQUEST)).unwrap_or_default()["number"].clone();
        std::thread::spawn(move || loop {
            let asked = read_json(&dir.join(REQUEST)).unwrap_or_default();
            if !asked["number"].is_null() && asked["number"] != last {
                let said = json!({"number": asked["number"], "problem": problem});
                write_json(&dir.join(ANSWER), &said, "x").unwrap();
                return asked;
            }
            std::thread::sleep(Duration::from_millis(5));
        })
    }

    fn key(entry: &str) -> Key {
        Key {
            root: 0,
            entry: entry.into(),
            active_folder: false,
        }
    }

    #[test]
    fn loads_a_mod_or_leaves_everything_as_it_was() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let off = t.path().join("mods_disabled");
        add(&off, "maps", "");
        add(&off, "needy", "\"maps\"");
        assert!(load(&g, &key("maps")).unwrap_err().contains("Play"));
        prepare(&g).unwrap();
        assert!(is_there(&g));
        assert!(mods::list(&g).iter().all(|m| m.id != FOLDER));

        // What it needs comes first, and the game isn't asked.
        assert!(load(&g, &key("needy")).unwrap_err().contains("maps"));
        assert!(!folder(&g).unwrap().join(REQUEST).exists());

        let game_says = answer(&g, "Go to the main menu first.");
        let said = load(&g, &key("maps")).unwrap_err();
        assert!(said.contains("maps wasn't loaded. Go to the main menu"));
        game_says.join().unwrap();
        assert!(off.join("maps").is_dir() && !g.mod_roots[0].join("maps").exists());
        assert!(loaded(&g).is_empty());

        // Nobody answers, and nobody may load it later.
        let said = load_within(&g, &key("maps"), Duration::from_millis(50)).unwrap_err();
        assert!(said.contains("didn't answer") && off.join("maps").is_dir());
        let left = read_json(&folder(&g).unwrap().join(REQUEST)).unwrap();
        assert_eq!(left["id"], "");

        let game_says = answer(&g, "");
        load(&g, &key("maps")).unwrap();
        let asked = game_says.join().unwrap();
        assert_eq!(
            (&asked["id"], &asked["folder"]),
            (&json!("maps"), &json!("maps"))
        );
        assert!(g.mod_roots[0].join("maps").is_dir());
        let game_says = answer(&g, "");
        load(&g, &key("needy")).unwrap();
        game_says.join().unwrap();
        assert_eq!(loaded(&g), ["maps", "needy"]);
        assert!(is_there(&g));
        clean(&g);
        assert!(!folder(&g).unwrap().exists() && loaded(&g).is_empty());
    }

    #[test]
    fn only_our_own_helper_is_hidden_and_removed() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = g.mod_roots[0].join(FOLDER);
        prepare(&g).unwrap();
        fs::write(dir.join("more.gd"), "extends Node").unwrap();
        assert_eq!(mods::list(&g).len(), 1);
        clean(&g);
        assert!(dir.is_dir());
        prepare(&g).unwrap();
        assert!(mods::list(&g).is_empty() && t.path().join("mods_removed").is_dir());
    }
}
