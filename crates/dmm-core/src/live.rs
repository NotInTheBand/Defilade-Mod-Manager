//! Loads a mod that is turned off into the game that is running, without a restart.
//!
//! DefiladeSE looks for mods only when the game starts, and its own reload restarts all of
//! them. While a modded game runs, a small helper mod of ours waits for the manager to ask,
//! loads that one mod and answers. `play` puts it in place and the guard takes it out again.

use crate::{
    ctx,
    game::Game,
    leftovers::Helper,
    mods::{self, read_json, Mod},
    order::Key,
    settings::{self, Kind},
    text::{json_from_godot, one_line},
    write_json, Result,
};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Also its id. `install` refuses a mod that calls itself this.
pub(crate) const FOLDER: &str = "dmm_live";
const SCRIPT: &str = include_str!("../live/main.gd");
const TAKEN: &str = include_str!("../live/taken.gd");
const REQUEST: &str = "request.json";
const ANSWER: &str = "answer.json";
/// For pages: what the manager asks, the answer, and what mods want to show.
const PAGE_REQUEST: &str = "page.json";
const PAGE_ANSWER: &str = "page_answer.json";
const SHOWN: &str = "shown.json";
/// Whether the helper found everything in the game and in DefiladeSE that it relies on.
const STATE: &str = "state.json";
/// The order in which mods were loaded late, for a battle in a process of its own.
const LATE: &str = "late.json";
/// All of those.
const DATA: [&str; 7] = [
    REQUEST,
    ANSWER,
    PAGE_REQUEST,
    PAGE_ANSWER,
    SHOWN,
    STATE,
    LATE,
];
/// The helper looks every 0.4 seconds, but not while the game loads a battle.
const PAGE_PATIENCE: Duration = Duration::from_secs(6);
/// A large mod can hold the game up for a while.
const PATIENCE: Duration = Duration::from_secs(20);
/// Far more than anyone loads in one game.
const MAX_LOADED: usize = 200;
/// More than anyone reads.
const MAX_LEFT: usize = 12;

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

pub(crate) fn helper() -> Helper {
    Helper {
        folder: FOLDER,
        manifest: manifest(),
        scripts: vec![("main.gd", SCRIPT), ("taken.gd", TAKEN)],
        data: |name| DATA.contains(&name),
    }
}

/// True only for exactly what we wrote. Anything else with this name has to stay visible.
pub(crate) fn is_ours(dir: &Path) -> bool {
    let known = |e: fs::DirEntry| {
        let name = e.file_name().to_string_lossy().into_owned();
        let name = name.strip_suffix(".tmp").unwrap_or(&name);
        ["mod.json", "main.gd", "taken.gd"].contains(&name) || DATA.contains(&name)
    };
    dir.file_name().is_some_and(|n| n == FOLDER)
        && fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(known)))
        && fs::read_to_string(dir.join("main.gd")).is_ok_and(|s| s == SCRIPT)
        && fs::read_to_string(dir.join("taken.gd")).is_ok_and(|s| s == TAKEN)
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
    ctx(fs::write(dir.join("taken.gd"), TAKEN), what)?;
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

/// Why the game that is running can't load mods although the helper is there, such as after an
/// update. Only for showing: the helper itself refuses.
pub fn problem(game: &Game) -> Option<String> {
    let dir = folder(game).filter(|d| is_ours(d))?;
    let state = read_json(&dir.join(STATE)).ok()?;
    let problem = one_line(state["problem"].as_str()?, 300);
    (!problem.is_empty()).then_some(problem)
}

/// Whether a part of the mod only starts together with the game: DefiladeSE opens libraries in
/// this folder before anything else.
pub fn needs_restart(game: &Game, m: &Mod) -> bool {
    // The helper says so if the mod replaces something that the game can't load again.
    let answer = folder(game).and_then(|d| read_json(&d.join(ANSWER)).ok());
    let stale = answer.is_some_and(|a| a["later"] == true);
    stale || mods::path_of(game, m).join("native").is_dir()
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
    let m = load_within(game, key, PATIENCE)?;
    // So that everybody in the lobby is told and asked again. The mod runs either way.
    #[cfg(feature = "lobby-mods")]
    let _ = crate::lobby::add(game, &m);
    Ok(m)
}

/// Takes a mod out of the running game and turns it off. Returns what it may have left behind,
/// which only the next start takes away.
pub fn unload(game: &Game, key: &Key) -> Result<Vec<String>> {
    let dir = folder(game).filter(|d| is_ours(d));
    let dir =
        dir.ok_or("The game that is running can't take mods out. Start it with Play here.")?;
    let all = mods::list(game);
    let m = all.into_iter().find(|m| Key::of(m) == *key);
    let m = m.ok_or_else(|| format!("\"{}\" is no longer there", key.entry))?;
    if !m.enabled {
        return Err(format!("{} is already off", m.name));
    }
    let left = ask(&dir, "unload", &m, PATIENCE)?;
    // If something stayed behind, whoever joins the lobby later still has to agree to the mod.
    #[cfg(feature = "lobby-mods")]
    if left.is_empty() {
        let _ = crate::lobby::remove(game, &m.id);
    }
    // If a file can't be moved, it stays switched off in the settings, so it is off either way.
    if mods::move_to(game, &m, false).is_ok() {
        release(&dir, &m);
    }
    Ok(left)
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
        // Until it runs, it is switched off there. A match that starts in between then
        // doesn't get a mod that the window lacks.
        ask(&dir, "hold", &m, patience)?;
        if let Err(e) = mods::move_to(game, &m, true) {
            release(&dir, &m);
            return Err(e);
        }
    }
    let now = Mod {
        active_folder: true,
        ..m.clone()
    };
    let asked = ask(&dir, "load", &now, patience);
    if asked.is_err() && moved {
        // A file the game holds on to can keep it from moving. Then it is on from the next start.
        if let Err(e) = mods::move_to(game, &now, false) {
            return asked.map(|_| now).map_err(|why| format!("{why}\n{e}"));
        }
        release(&dir, &m);
    }
    asked.map(|_| now)
}

/// Tells the game that a mod is where it was. Nobody waits for that.
fn release(dir: &Path, m: &Mod) {
    let request = dir.join(REQUEST);
    let mut asked = read_json(&request).unwrap_or_default();
    asked["number"] = json!(asked["number"].as_u64().unwrap_or(0) + 1);
    asked["do"] = json!("release");
    asked["id"] = json!(m.id);
    let _ = write_json(&request, &asked, "");
}

fn ask(dir: &Path, what_for: &str, m: &Mod, patience: Duration) -> Result<Vec<String>> {
    let done = match what_for {
        "unload" => "taken out",
        _ => "loaded",
    };
    let what = "Could not reach Defilade";
    let (request, answer) = (dir.join(REQUEST), dir.join(ANSWER));
    let last = read_json(&request).unwrap_or_default();
    let number = last["number"].as_u64().unwrap_or(0) + 1;
    let mut loaded = names(&last);
    let mut asked =
        json!({"number": number, "do": what_for, "id": m.id, "folder": m.entry, "loaded": loaded});
    write_json(&request, &asked, what)?;
    let said = wait(&answer, number, patience);
    let left = said.as_ref().map(|s| &s["left"]);
    let left = left.and_then(|l| l.as_array()).into_iter().flatten();
    let left = left.filter_map(|l| l.as_str()).map(|l| one_line(l, 100));
    let left = left.take(MAX_LEFT).collect();
    match said.as_ref().and_then(|s| s["problem"].as_str()) {
        Some("") if what_for == "hold" => Ok(left),
        Some("") => {
            loaded.push(m.entry.clone());
            asked["loaded"] = json!(loaded);
            // Only for the report on this game.
            let _ = write_json(&request, &asked, what);
            Ok(left)
        }
        Some(problem) => Err(format!(
            "{} wasn't {done}. {}",
            m.name,
            one_line(problem, 300)
        )),
        None => {
            // Nobody may load it later, when it is off again.
            asked["id"] = json!("");
            let _ = write_json(&request, &asked, what);
            Err(format!("Defilade didn't answer, so {} wasn't {done}. Wait until you see the main menu or the lobby, and try again.", m.name))
        }
    }
}

/// What a mod in the running game wants to show on its page. Mods can write to this, so it is
/// only good for showing.
pub(crate) fn shown(game: &Game, id: &str) -> serde_json::Map<String, Value> {
    let read = || {
        let file = folder(game).filter(|d| is_ours(d))?.join(SHOWN);
        if fs::metadata(&file).ok()?.len() > 4 * 1024 * 1024 {
            return None;
        }
        let text = json_from_godot(&fs::read(file).ok()?);
        let mut all: Value = serde_json::from_str(&text).ok()?;
        match all.get_mut(id)?.take() {
            Value::Object(of_mod) => Some(of_mod),
            _ => None,
        }
    };
    read().unwrap_or_default()
}

/// Changes a setting in the running game, the way its F9 menu does. The game saves it.
pub fn set(game: &Game, key: &Key, setting: &str, value: Value) -> Result<()> {
    let (id, known) = settings::one(game, key, setting)?;
    let value = known.accept(value)?;
    let kind = known.kind;
    tell(
        game,
        json!({"do": "set", "mod": id, "key": setting, "value": value, "kind": kind}),
    )
}

/// Back to the defaults that are known. The game keeps a value for every setting, so one with
/// another default can only be reset while it is closed.
pub fn reset(game: &Game, key: &Key, setting: Option<&str>) -> Result<()> {
    let known = settings::list(game, key)?.into_iter();
    let known = known.filter(|s| s.changed && setting.is_none_or(|k| k == s.key));
    for s in known {
        set(game, key, &s.key, s.default.unwrap_or_default())?;
    }
    Ok(())
}

/// Presses a button that the mod has in the F9 menu.
pub fn action(game: &Game, key: &Key, setting: &str) -> Result<()> {
    let (id, known) = settings::one(game, key, setting)?;
    if known.kind != Kind::Action {
        return Err("That isn't a button".into());
    }
    tell(game, json!({"do": "action", "mod": id, "key": setting}))
}

pub(crate) fn press(game: &Game, id: &str, button: &str, row: Option<&str>) -> Result<()> {
    let row = row.unwrap_or_default();
    tell(
        game,
        json!({"do": "press", "mod": id, "key": button, "row": row}),
    )
}

fn tell(game: &Game, mut asked: Value) -> Result<()> {
    let dir = folder(game).filter(|d| is_ours(d));
    let dir =
        dir.ok_or("The game that is running can't hear the manager. Start it with Play here.")?;
    let request = dir.join(PAGE_REQUEST);
    let last = read_json(&request).unwrap_or_default();
    let number = last["number"].as_u64().unwrap_or(0) + 1;
    asked["number"] = json!(number);
    write_json(&request, &asked, "Could not reach Defilade")?;
    let said = wait(&dir.join(PAGE_ANSWER), number, PAGE_PATIENCE);
    match said.as_ref().and_then(|s| s["problem"].as_str()) {
        Some("") => Ok(()),
        Some(problem) => Err(one_line(problem, 300)),
        None => {
            // Nothing may happen later, when nobody expects it any more.
            let _ = write_json(&request, &json!({"number": number, "do": ""}), "");
            Err("Defilade didn't answer. It may be loading, so try again in a moment.".into())
        }
    }
}

/// What the helper says about a request, or nothing if it stays silent.
fn wait(answer: &Path, number: u64, patience: Duration) -> Option<Value> {
    let begun = Instant::now();
    loop {
        let said = read_json(answer).unwrap_or_default();
        if said["number"].as_f64() == Some(number as f64) && said["problem"].is_string() {
            return Some(said);
        }
        if begun.elapsed() >= patience {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_every_file_that_the_helper_writes() {
        let named = SCRIPT.lines().filter_map(|l| l.strip_prefix("const "));
        let named = named.filter_map(|l| l.split('"').nth(1));
        let files: Vec<_> = named.filter(|n| n.ends_with(".json")).collect();
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        prepare(&g).unwrap();
        let dir = folder(&g).unwrap();
        for file in &files {
            fs::write(dir.join(file), "{}").unwrap();
        }
        assert!(files.len() > 6 && is_ours(&dir));
    }

    use crate::mods::tests::{add, game};

    #[test]
    fn another_version_takes_the_place_of_one_that_runs() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let zip = t.path().join("rain.zip");
        let one = r#"{"id":"rain","version":"1.0"}"#;
        let two = r#"{"id":"rain","version":"2.0"}"#;
        fs::create_dir_all(g.mod_roots[0].join("rain")).unwrap();
        fs::write(g.mod_roots[0].join("rain/mod.json"), one).unwrap();
        crate::install::tests::make_zip(&zip, &[("rain/mod.json", two)]);
        prepare(&g).unwrap();
        let dir = folder(&g).unwrap();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let helper = std::thread::spawn(move || {
            let mut heard = vec![];
            while stopped.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                let asked = read_json(&dir.join(REQUEST)).unwrap_or_default();
                let next = (asked["number"].clone(), asked["do"].clone());
                if !next.0.is_null() && heard.last() != Some(&next) {
                    let said = json!({"number": next.0, "problem": "", "left": []});
                    write_json(&dir.join(ANSWER), &said, "x").unwrap();
                    heard.push(next);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let now = || {
            let m = mods::list(&g).into_iter().find(|m| m.id == "rain");
            m.map(|m| (Key::of(&m), m.version, m.enabled)).unwrap()
        };
        let add = || crate::install::add_beside_game(&g, &zip, None, &Default::default());
        assert!(add().is_err(), "the game still uses it");
        unload(&g, &now().0).unwrap();
        add().unwrap();
        load(&g, &now().0).unwrap();
        assert_eq!((now().1.as_str(), now().2), ("2.0", true));
        stop.send(()).unwrap();
        helper.join().unwrap();
    }

    /// Adds, loads and takes out in any order, with a game that sometimes says no.
    #[test]
    fn no_order_of_getting_mods_loses_one() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let ids = ["rain", "fog", "roads"];
        let zip = |id: &str, version: usize| t.path().join(format!("{id}{version}.zip"));
        for id in ids {
            for version in 1..4 {
                let json = format!(r#"{{"id":"{id}","version":"{version}"}}"#);
                let files = [
                    (format!("{id}/mod.json"), json),
                    (format!("{id}/main.gd"), format!("# {id} {version}")),
                ];
                let files = files.each_ref().map(|(n, b)| (n.as_str(), b.as_str()));
                crate::install::tests::make_zip(&zip(id, version), &files);
            }
        }
        prepare(&g).unwrap();
        let dir = folder(&g).unwrap();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let helper = std::thread::spawn(move || {
            let mut last = Value::Null;
            while stopped.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                let asked = read_json(&dir.join(REQUEST)).unwrap_or_default();
                let number = asked["number"].as_u64().unwrap_or(0);
                if asked["number"] != last && number > 0 {
                    let no = number.is_multiple_of(5) && asked["do"] != "release";
                    let problem = if no { "Not now." } else { "" };
                    let said = json!({"number": number, "problem": problem, "left": []});
                    write_json(&dir.join(ANSWER), &said, "x").unwrap();
                    last = asked["number"].clone();
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let mut seed = 7_u32;
        let mut pick = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % n
        };
        // Version and whether it is on, as it should be.
        let mut there: std::collections::BTreeMap<&str, (usize, bool)> = Default::default();
        for _ in 0..150 {
            let id = ids[pick(3) as usize];
            let key = mods::list(&g).iter().find(|m| m.id == id).map(Key::of);
            match (pick(3), key) {
                (0, Some(key)) => {
                    if load(&g, &key).is_ok() {
                        there.get_mut(id).unwrap().1 = true;
                    }
                }
                (1, Some(key)) => {
                    if unload(&g, &key).is_ok() {
                        there.get_mut(id).unwrap().1 = false;
                    }
                }
                _ => {
                    let version = pick(3) as usize + 1;
                    let file = zip(id, version);
                    let trusted = Default::default();
                    let added = crate::install::add_beside_game(&g, &file, None, &trusted);
                    let runs = there.get(id).is_some_and(|m| m.1);
                    assert_eq!(added.is_err(), runs, "{id}: {added:?}");
                    if !runs {
                        there.insert(id, (version, false));
                    }
                }
            }
            let mut now = mods::list(&g);
            now.retain(|m| ids.contains(&m.id.as_str()));
            assert_eq!(now.len(), there.len());
            for m in &now {
                let (version, on) = there[m.id.as_str()];
                assert_eq!((m.version.clone(), m.enabled), (version.to_string(), on));
                let code = fs::read_to_string(mods::path_of(&g, m).join("main.gd")).unwrap();
                assert_eq!(code, format!("# {} {version}", m.id));
            }
        }
        assert_eq!(there.len(), 3);
        stop.send(()).unwrap();
        helper.join().unwrap();
    }

    #[test]
    fn takes_a_mod_out_and_tells_what_is_left() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "maps", "");
        prepare(&g).unwrap();
        let dir = folder(&g).unwrap();
        let key = Key::of(mods::list(&g).iter().find(|m| m.id == "maps").unwrap());
        let game_side = |problem: &'static str| {
            let dir = dir.clone();
            let last = read_json(&dir.join(REQUEST)).unwrap_or_default()["number"].clone();
            std::thread::spawn(move || loop {
                let asked = read_json(&dir.join(REQUEST)).unwrap_or_default();
                if !asked["number"].is_null() && asked["number"] != last {
                    assert_eq!(asked["do"], "unload");
                    let said = json!({"number": asked["number"], "problem": problem, "left": ["a", 3, "b"]});
                    return write_json(&dir.join(ANSWER), &said, "x").unwrap();
                }
                std::thread::sleep(Duration::from_millis(10));
            })
        };
        let helper = game_side("Another needs it.");
        assert!(unload(&g, &key).unwrap_err().contains("wasn't taken out"));
        helper.join().unwrap();
        let on = |g: &Game| {
            mods::list(g)
                .iter()
                .find(|m| m.id == "maps")
                .unwrap()
                .enabled
        };
        assert!(on(&g) && loaded(&g).is_empty());
        let helper = game_side("");
        assert_eq!(unload(&g, &key).unwrap(), ["a", "b"]);
        helper.join().unwrap();
        // The report on the game doesn't take the move for something a mod did.
        assert!(!on(&g) && loaded(&g) == ["maps"]);
        assert_eq!(read_json(&dir.join(REQUEST)).unwrap()["do"], "release");
        assert!(unload(&g, &key).unwrap_err().contains("no longer there"));
    }

    /// Answers like the helper in the game: yes to a hold, and `problem` to loading.
    fn answer(g: &Game, problem: &'static str) -> std::thread::JoinHandle<Value> {
        let dir = folder(g).unwrap();
        let mut last = read_json(&dir.join(REQUEST)).unwrap_or_default()["number"].clone();
        let there = g.mod_roots[0].clone();
        std::thread::spawn(move || loop {
            let asked = read_json(&dir.join(REQUEST)).unwrap_or_default();
            if !asked["number"].is_null() && asked["number"] != last {
                let hold = asked["do"] == "hold";
                let folder = there.join(asked["folder"].as_str().unwrap());
                assert_eq!(folder.exists(), !hold, "it is told before anything moves");
                let problem = if hold { "" } else { problem };
                let said = json!({"number": asked["number"], "problem": problem});
                write_json(&dir.join(ANSWER), &said, "x").unwrap();
                if !hold {
                    return asked;
                }
                last = asked["number"].clone();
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
        let last = read_json(&folder(&g).unwrap().join(REQUEST)).unwrap();
        assert_eq!(
            (&last["do"], &last["id"]),
            (&json!("release"), &json!("maps"))
        );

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

    #[test]
    fn settings_and_buttons_reach_the_running_game() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "cam", "");
        let script = "a.register_setting(\"n\", {\"type\": \"int\", \"default\": 3, \"max\": 9})\na.register_setting(\"go\", {\"type\": \"action\"})";
        fs::write(g.mod_roots[0].join("cam/main.gd"), script).unwrap();
        let cam = Key::of(&mods::list(&g)[0]);
        assert!(set(&g, &cam, "n", json!(4)).unwrap_err().contains("Play"));
        prepare(&g).unwrap();
        assert!(shown(&g, "cam").is_empty());

        let dir = folder(&g).unwrap();
        let next = |problem: &'static str| {
            let dir = dir.clone();
            let last = read_json(&dir.join(PAGE_REQUEST)).unwrap_or_default()["number"].clone();
            std::thread::spawn(move || loop {
                let asked = read_json(&dir.join(PAGE_REQUEST)).unwrap_or_default();
                if !asked["number"].is_null() && asked["number"] != last {
                    // Godot writes some numbers with a decimal point.
                    let number = asked["number"].as_f64();
                    let said = json!({"number": number, "problem": problem});
                    write_json(&dir.join(PAGE_ANSWER), &said, "x").unwrap();
                    return asked;
                }
                std::thread::sleep(Duration::from_millis(5));
            })
        };
        let game_said = next("");
        set(&g, &cam, "n", json!(4.0)).unwrap();
        let asked = game_said.join().unwrap();
        assert_eq!(
            asked,
            json!({"do": "set", "mod": "cam", "key": "n", "value": 4, "kind": "int", "number": 1})
        );
        // Refused before the game hears of it.
        assert!(set(&g, &cam, "n", json!(10)).is_err() && action(&g, &cam, "n").is_err());
        let game_said = next("Not now.\u{202e}");
        assert_eq!(action(&g, &cam, "go").unwrap_err(), "Not now.");
        assert_eq!(game_said.join().unwrap()["do"], "action");

        fs::write(dir.join(SHOWN), "{\"cam\": {\"men\": 3}, \"x\": 5}").unwrap();
        assert_eq!(shown(&g, "cam")["men"], 3);
        assert!(shown(&g, "x").is_empty() && shown(&g, "y").is_empty());
        clean(&g);
        assert!(!dir.exists(), "it takes all of its files with it");
    }
}
