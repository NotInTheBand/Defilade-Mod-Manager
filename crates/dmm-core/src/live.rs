//! Loads a mod that is turned off into the game that is running, without a restart.
//!
//! DefiladeSE looks for mods only when the game starts, and its own reload restarts all of
//! them. While a modded game runs, a small helper mod of ours waits for the manager to ask,
//! loads that one mod and answers. `play` puts it in place and the guard takes it out again.

use crate::{
    conflicts, ctx,
    game::Game,
    leftovers::Helper,
    mods::{self, read_json, Mod},
    order::Key,
    session,
    settings::{self, Kind},
    text::{json_from_godot, one_line},
    write_json, Result,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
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
/// For a sign that the game has begun with it.
const PATIENCE: Duration = Duration::from_secs(20);
/// After that sign. A large mod can hold the game up for a while.
const BEGUN_PATIENCE: Duration = Duration::from_secs(180);
/// How often to look whether the game is still there.
const LOOK: Duration = Duration::from_secs(2);
/// Far more than anyone loads in one game.
const MAX_LOADED: usize = 200;
const NEW_FOLDER: &str = "Its files came there after Defilade started.";
const STARTING: &str = "Defilade is still starting. Wait until you see its main menu.";
const SWITCHED_OFF: &str = "The mod \"Load now\" is switched off in Defilade's F9 menu. The manager needs it to reach the game, so switch it on there.";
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
        (mods::BATTLE_PROCESS): "works",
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
        && read_json(&dir.join("mod.json"))
            .is_ok_and(|m| crate::leftovers::same_manifest(&m, &manifest()))
}

pub fn prepare(game: &Game) -> Result<()> {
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

/// What the helper in the running game says about itself. Mods can write to this, so it is only
/// for showing: the helper itself refuses.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct State {
    /// Why it can't load mods at all, such as after an update of the game.
    pub problem: Option<String>,
    /// Why that has to wait right now.
    pub busy: Option<String>,
    /// The game has a lobby open, or a match from one.
    pub lobby: bool,
    /// Ids of the mods that came in late. They come last until the next start.
    pub late: Vec<String>,
    /// Ids of the mods of which a part waits for the next start.
    pub partly: Vec<String>,
    /// Names of the mods that were taken out and left something behind.
    pub remains: Vec<String>,
    /// Ids of the mods that are on and couldn't start, with the reason.
    pub failed: BTreeMap<String, String>,
    /// Names of the mods that run although their files were moved or deleted by hand.
    pub strays: Vec<String>,
    /// Ids of the mods that run, in the order in which they were started.
    pub order: Vec<String>,
}

pub fn state(game: &Game) -> State {
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        return State::default();
    };
    // It writes this file first of all. A look can fall in the moment in which it writes it anew.
    let look = |wait| {
        std::thread::sleep(Duration::from_millis(wait));
        read_json(&dir.join(STATE)).ok()
    };
    let Some(said) = [0, 30, 60].into_iter().find_map(look) else {
        return State {
            busy: Some(STARTING.into()),
            ..State::default()
        };
    };
    let text = |v: &Value| Some(one_line(v.as_str()?, 300)).filter(|t| !t.is_empty());
    let noted = read_json(&dir.join(LATE)).unwrap_or_default();
    let list = |v: &Value| {
        let all = v.as_array().into_iter().flatten();
        let all = all.filter_map(|v| v.as_str()).map(|t| one_line(t, 100));
        all.take(MAX_LOADED).collect::<Vec<_>>()
    };
    let mut busy = text(&said["busy"]);
    if mods::switched_off_in_game(game)
        .iter()
        .any(|id| id == FOLDER)
    {
        busy = Some(SWITCHED_OFF.into());
    }
    let late = list(&noted["late"]);
    let mut partly = list(&noted["partly"]);
    let on = mods::list(game).into_iter().filter(|m| m.enabled);
    let on: Vec<_> = on.collect();
    let own = on
        .iter()
        .filter(|m| late.contains(&m.id) && !partly.contains(&m.id));
    let own: Vec<_> = own.filter(|m| has_library(game, m)).collect();
    partly.extend(own.into_iter().map(|m| m.id.clone()));
    let failed = noted["failed"].as_object().into_iter().flatten();
    let failed = failed.filter_map(|(id, why)| Some((id.clone(), text(why)?)));
    let mut failed: BTreeMap<_, _> = failed.take(MAX_LOADED).collect();
    // What the player did to the folders by hand while the game runs.
    let mut strays = vec![];
    if let Some(known) = noted["known"].as_object().filter(|k| !k.is_empty()) {
        let new = on
            .iter()
            .filter(|m| m.problem.is_none() && !known.contains_key(&m.id));
        failed.extend(new.map(|m| (m.id.clone(), NEW_FOLDER.into())));
        let runs = known.iter().filter(|(id, _)| !id.starts_with("dmm_"));
        let runs = runs.filter(|(id, _)| on.iter().all(|m| m.id != **id));
        strays.extend(runs.filter_map(|(_, name)| text(name)).take(MAX_LOADED));
    }
    State {
        problem: text(&said["problem"]),
        busy,
        lobby: said["lobby"] == true,
        late,
        partly,
        remains: list(&noted["remains"]),
        failed,
        strays,
        order: list(&noted["order"]),
    }
}

/// Why the game that is running can't load mods although the helper is there.
pub fn problem(game: &Game) -> Option<String> {
    state(game).problem
}

/// Why no mod at all can be loaded or taken out at the moment, or nothing. For stopping after
/// the first of several, because the others would fail the same way.
pub fn stuck(game: &Game) -> Option<String> {
    let now = state(game);
    if let Some(why) = now.problem.or(now.busy) {
        return Some(why);
    }
    let dir = folder(game).filter(|d| is_ours(d))?;
    let number = |file| read_json(&dir.join(file)).unwrap_or_default()["number"].as_f64();
    let asked = number(REQUEST);
    let begun = Instant::now();
    // What was asked last can be a moment old.
    while asked != number(ANSWER) {
        if begun.elapsed() > LOOK {
            return Some("Defilade isn't answering.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// DefiladeSE opens libraries in this folder before anything else.
fn has_library(game: &Game, m: &Mod) -> bool {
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
///
/// Returns the errors that were logged meanwhile: a mod can run without one of its parts.
pub fn load(game: &Game, key: &Key) -> Result<Vec<String>> {
    load_within(game, key, PATIENCE, &closed(game))?;
    let answer = folder(game).and_then(|d| read_json(&d.join(ANSWER)).ok());
    let errors = answer.unwrap_or_default()["errors"].take();
    let errors = errors.as_array().into_iter().flatten();
    let errors = errors.filter_map(|e| e.as_str()).map(|e| one_line(e, 200));
    Ok(errors.take(3).collect())
}

fn closed(game: &Game) -> impl Fn() -> bool + '_ {
    || !session::game_running(game.build)
}

/// Takes a mod out of the running game and turns it off. Returns what it may have left behind,
/// which only the next start takes away.
///
/// Mods that came later and change the same thing go and come back with it, if `may` says that the
/// person has accepted what they can do. Otherwise it would put back what it once found there, over
/// what they have set. `places` names those for which that isn't possible.
pub fn unload(game: &Game, key: &Key, may: &dyn Fn(&Mod) -> bool) -> Result<Vec<String>> {
    let dir = folder(game).filter(|d| is_ours(d));
    let dir =
        dir.ok_or("The game that is running can't take mods out. Start it with Play here.")?;
    let all = mods::list(game);
    let m = all.iter().find(|m| Key::of(m) == *key).cloned();
    let m = m.ok_or_else(|| format!("\"{}\" is no longer there", key.entry))?;
    if !m.enabled {
        return Err(format!("{} is already off", m.name));
    }
    if let Some(why) = state(game).busy {
        return Err(format!("{} wasn't taken out. {why}", m.name));
    }
    let order = Order::now(game, &all);
    let with = order.around(&[&m.id], false).unwrap_or_default();
    let can = |id: &String| {
        let other = all.iter().find(|m| m.enabled && m.id == *id);
        *id == m.id || other.is_some_and(|o| !o.after.contains(&m.id) && may(o))
    };
    let with = match with.iter().all(can) && order.why_not(game, &with, &m.id).is_none() {
        true => with,
        false => vec![m.id.clone()],
    };
    let back: Vec<_> = with.iter().filter(|id| **id != m.id).cloned().collect();
    let more = json!({"out": order.last_first(&with), "back": order.as_wanted(&back)});
    let left = ask(&dir, "unload", &m, &more, PATIENCE, &closed(game))?;
    // If something stayed behind, whoever joins the lobby later still has to agree to the mod.
    #[cfg(feature = "lobby-mods")]
    let _ = crate::lobby::remove(game, &m.id, !left.is_empty());
    // If a file can't be moved, it stays switched off in the settings, so it is off either way.
    if !stays(game, &m) && mods::move_to(game, &m, false).is_ok() {
        release(&dir, &m);
    }
    Ok(left)
}

fn load_within(
    game: &Game,
    key: &Key,
    patience: Duration,
    closed: &dyn Fn() -> bool,
) -> Result<Mod> {
    let dir = folder(game).filter(|d| is_ours(d));
    let dir = dir.ok_or("The game that is running can't load mods. Start it with Play here.")?;
    let all = mods::list(game);
    let m = all.iter().find(|m| Key::of(m) == *key).cloned();
    let m = m.ok_or_else(|| format!("\"{}\" is no longer there", key.entry))?;
    if m.enabled {
        return Err(format!("{} is already on", m.name));
    }
    if let Some(problem) = &m.problem {
        return Err(format!("{}: {problem}", m.name));
    }
    // Before the game switches that one off to make room.
    if let Some(other) = mods::copy_of(&all, &m.id).filter(|o| o.enabled) {
        return Err(format!(
            "Another copy of {} is on, in the folder {}. Take that out first.",
            m.name, other.entry
        ));
    }
    if !m.missing.is_empty() {
        let needs = needed(&m, &all).join(", ");
        let there = m.missing.iter().all(|id| mods::copy_of(&all, id).is_some());
        return Err(match there {
            true => format!("{} needs {needs}. Load that first.", m.name),
            false => format!(
                "{} needs {needs}, and that isn't installed. Add it first.",
                m.name
            ),
        });
    }
    // Before any file moves, and without waiting for a game that can't answer yet.
    if let Some(why) = state(game).busy {
        return Err(format!("{} wasn't loaded. {why}", m.name));
    }
    #[cfg(feature = "lobby-mods")]
    let seen = crate::lobby::look(game, key);
    // A battle in a process of its own reads the mods from `mods`, so it has to be there.
    let moved = !m.active_folder;
    if moved {
        // Until it runs, it is switched off there. A match that starts in between then
        // doesn't get a mod that the window lacks.
        if let Err(e) = ask(&dir, "hold", &m, &json!({}), patience, closed) {
            // The game can have done it a moment too late.
            release(&dir, &m);
            return Err(e);
        }
        if let Err(e) = mods::move_to(game, &m, true) {
            release(&dir, &m);
            return Err(format!("{} wasn't loaded, because its folder can't be moved. Another program may be using it, such as a virus scanner or an open folder. Try again in a moment.\n{}", m.name, e.replace(" (is the game running?)", "")));
        }
    }
    let now = Mod {
        active_folder: true,
        ..m.clone()
    };
    // So that everybody in the lobby is told and asked again. Before the mod runs, because some write
    // scripts of their own then. It runs either way.
    #[cfg(feature = "lobby-mods")]
    let _ = crate::lobby::add(game, seen.clone());
    let asked = ask(&dir, "load", &now, &json!({}), patience, closed);
    // Again, because only now it counts in clashes.
    #[cfg(feature = "lobby-mods")]
    let _ = match asked {
        Ok(_) => crate::lobby::add(game, seen),
        Err(_) => crate::lobby::remove(game, &now.id, false),
    };
    if asked.is_err() && moved && (closed() || !stays(game, &now)) {
        // A file the game holds on to can keep it from moving. Then it is on from the next start.
        if let Err(e) = mods::move_to(game, &now, false) {
            return asked.map(|_| now).map_err(|why| format!("{why}\n{e}"));
        }
        release(&dir, &m);
    }
    asked.map(|_| now)
}

/// The game goes on reading a pack where it was, also for files of its own that the pack replaces.
/// Without it they would be missing until the next start. A library stays open until then, too, and
/// Windows doesn't let anybody move or replace an open one. So such a mod stays in its place, switched
/// off as in the F9 menu.
pub fn stays(game: &Game, m: &Mod) -> bool {
    has_library(game, m) || conflicts::has_packs(&mods::path_of(game, m))
}

/// What a mod needs that isn't on, by name where it is installed.
fn needed<'a>(m: &'a Mod, all: &'a [Mod]) -> Vec<&'a str> {
    let name = |id: &'a String| mods::copy_of(all, id).map_or(id.as_str(), |m| &m.name);
    m.missing.iter().map(name).collect()
}

/// Mods can write to the file, so it can hold anything.
fn asked_last(request: &Path) -> Value {
    let last = read_json(request).ok().filter(Value::is_object);
    last.unwrap_or_else(|| json!({}))
}

fn number_after(last: &Value) -> u64 {
    let number = last["number"].as_u64();
    // JSON has no larger whole numbers in Godot.
    number.filter(|n| *n < 1 << 53).unwrap_or(0) + 1
}

/// Mods to give back that the game hasn't heard of yet, because it looks only now and then.
fn unheard(dir: &Path, last: &Value) -> Vec<String> {
    let heard = read_json(&dir.join(ANSWER)).unwrap_or_default();
    if heard["number"].as_f64() >= last["number"].as_f64() {
        return vec![];
    }
    let all = last["release"].as_array().into_iter().flatten();
    all.filter_map(|v| v.as_str()).map(String::from).collect()
}

/// Tells the game that a mod is where it was. Nobody waits for that.
fn release(dir: &Path, m: &Mod) {
    let request = dir.join(REQUEST);
    let mut asked = asked_last(&request);
    let mut ids = unheard(dir, &asked);
    ids.push(m.id.clone());
    asked["number"] = json!(number_after(&asked));
    asked["do"] = json!("");
    asked["release"] = json!(ids);
    let _ = send(&request, &asked);
}

fn ask(
    dir: &Path,
    what_for: &str,
    m: &Mod,
    more: &Value,
    patience: Duration,
    closed: &dyn Fn() -> bool,
) -> Result<Vec<String>> {
    let done = match what_for {
        "unload" => "taken out",
        _ => "loaded",
    };
    let (request, answer) = (dir.join(REQUEST), dir.join(ANSWER));
    let last = asked_last(&request);
    let number = number_after(&last);
    let mut loaded = names(&last);
    let mut asked = json!({"number": number, "do": what_for, "id": m.id, "folder": m.entry,
        "loaded": loaded, "release": unheard(dir, &last)});
    for (key, value) in more.as_object().into_iter().flatten() {
        asked[key] = value.clone();
    }
    send(&request, &asked)?;
    let said = match wait(&answer, number, patience, closed) {
        Ok(said) => said,
        Err(silence) => {
            // Nobody may do it later, when the player has heard that it wasn't done.
            asked["do"] = json!("");
            asked["id"] = json!("");
            for list in ["out", "back"] {
                asked.as_object_mut().map(|a| a.remove(list));
            }
            let _ = send(&request, &asked);
            let name = &m.name;
            let doing = if done == "loaded" { "load" } else { "take out" };
            if what_for == "arrange" {
                return Err(match silence {
                    Silence::Slow(false) => "Defilade didn't answer, so the order of your mods wasn't changed. Wait until you see the main menu or the lobby, and try again.",
                    Silence::Slow(true) => "Defilade began to put your mods in order and hasn't finished. If it doesn't react any more, close it and start it again.",
                    Silence::Closed(_) => "Defilade closed before your mods were in order. They are after the next start.",
                }.into());
            }
            return Err(match silence {
                Silence::Slow(false) => format!("Defilade didn't answer, so {name} wasn't {done}. Wait until you see the main menu or the lobby, and try again."),
                Silence::Slow(true) => format!("Defilade began to {doing} {name} and hasn't finished. If it doesn't react any more, close it and start it again."),
                Silence::Closed(false) => format!("Defilade closed before {name} was {done}."),
                Silence::Closed(true) if done == "loaded" => format!("Defilade closed while it was loading {name}, so that mod may have crashed it. It is off again, so Play starts without it."),
                Silence::Closed(true) => format!("Defilade closed while it was taking out {name}."),
            });
        }
    };
    let left = said["left"].as_array().into_iter().flatten();
    let left = left.filter_map(|l| l.as_str()).map(|l| one_line(l, 100));
    let left = left.take(MAX_LEFT).collect();
    match said["problem"].as_str().unwrap_or_default() {
        "" if what_for != "load" && what_for != "unload" => Ok(left),
        "" => {
            loaded.push(m.entry.clone());
            asked["loaded"] = json!(loaded);
            // Only for the report on this game.
            let _ = send(&request, &asked);
            Ok(left)
        }
        problem if what_for == "arrange" => Err(format!(
            "The order of your mods wasn't changed. {}",
            one_line(problem, 300)
        )),
        problem => Err(format!(
            "{} wasn't {done}. {}",
            m.name,
            one_line(problem, 300)
        )),
    }
}

/// The mods that run, in the order in which they were started, beside the order they would have after
/// a restart, which is the same for every player with the same mods.
///
/// DefiladeSE can only add a mod behind the others. So mods that belong after it are taken out, the
/// last one first, and started again.
struct Order {
    /// Ids, as they were started.
    started: Vec<String>,
    /// The same ids, as they belong.
    wanted: Vec<String>,
    /// Which change the same thing. `true` if it matters which one is started first.
    shared: Vec<conflicts::Shared>,
    /// What each mod needs.
    needs: BTreeMap<String, Vec<String>>,
    names: BTreeMap<String, String>,
    /// These left something behind when they went, so another time would only make it worse.
    messy: Vec<String>,
    /// Pairs in which the first left or was started anew while the second went on.
    past: Vec<[String; 2]>,
}

/// What the window shows about the order in the running game.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Places {
    /// Names of the mods that `arrange` would start again, or nothing if the order is right.
    pub to_start: Vec<String>,
    /// Names of the mods that only a restart puts in their place, with the reason.
    pub fixed: Vec<(String, String)>,
}

impl Order {
    fn now(game: &Game, all: &[Mod]) -> Order {
        let started = state(game).order;
        let on = all.iter().filter(|m| m.enabled && started.contains(&m.id));
        let on: Vec<_> = on.collect();
        let dir = folder(game).filter(|d| is_ours(d));
        let noted = dir.and_then(|d| read_json(&d.join(LATE)).ok());
        let noted = noted.unwrap_or_default();
        let ids = |v: &Value| {
            let all = v.as_array().into_iter().flatten();
            let all = all.filter_map(|v| v.as_str()).map(String::from);
            all.take(MAX_LOADED).collect::<Vec<_>>()
        };
        let mut past = vec![];
        for (id, later) in noted["past"].as_object().into_iter().flatten() {
            let later = ids(later).into_iter();
            past.extend(later.map(|l| [id.clone(), l]).take(MAX_LOADED));
        }
        past.truncate(MAX_LOADED * 10);
        let gone: Vec<_> = past.iter().flatten().cloned().collect();
        Order {
            wanted: on.iter().map(|m| m.id.clone()).collect(),
            shared: conflicts::shared(game, &gone),
            needs: on.iter().map(|m| (m.id.clone(), m.after.clone())).collect(),
            names: all.iter().map(|m| (m.id.clone(), m.name.clone())).collect(),
            messy: ids(&noted["messy"]),
            started: started
                .into_iter()
                .filter(|id| on.iter().any(|m| m.id == *id))
                .collect(),
            past,
        }
    }

    fn name(&self, id: &str) -> String {
        self.names.get(id).map_or(id, |n| n).to_string()
    }

    fn share(&self, a: &str, b: &str) -> Option<bool> {
        let same = |s: &&conflicts::Shared| s.ids == [a, b] || s.ids == [b, a];
        self.shared.iter().find(same).map(|s| s.by_order)
    }

    /// Pairs that were started the wrong way round, where that matters.
    fn wrong(&self) -> Vec<[&String; 2]> {
        let mut out = vec![];
        for (i, a) in self.started.iter().enumerate() {
            for b in &self.started[i + 1..] {
                let belongs_first = place(&self.wanted, b) < place(&self.wanted, a);
                if belongs_first && self.share(a, b) == Some(true) {
                    out.push([a, b]);
                }
            }
        }
        out
    }

    /// Everything that has to be taken out together with these, so that each puts back what it found.
    /// With `and_sort`, also what then has to start again to come after them. `None` if one of them
    /// doesn't run.
    fn around(&self, ids: &[&String], and_sort: bool) -> Option<Vec<String>> {
        if !ids.iter().all(|id| self.started.contains(id)) {
            return None;
        }
        let mut with: Vec<String> = ids.iter().map(|id| (*id).clone()).collect();
        let mut next = 0;
        while let Some(x) = with.get(next).cloned() {
            next += 1;
            for y in &self.started {
                let later = place(&self.started, y) > place(&self.started, &x);
                let after = place(&self.wanted, y) > place(&self.wanted, &x);
                let needs = self.needs.get(y).is_some_and(|n| n.contains(&x));
                let has_to = match self.share(&x, y) {
                    _ if needs => and_sort || x != *ids[0],
                    // Whatever comes back is started in the wanted order.
                    Some(by_order) => later || (after && by_order && (and_sort || x != *ids[0])),
                    None => false,
                };
                if has_to && !with.contains(y) {
                    with.push(y.clone());
                }
            }
        }
        Some(with)
    }

    /// Why one of these can't be taken out and started again. `leaving` doesn't come back.
    fn why_not(&self, game: &Game, ids: &[String], leaving: &str) -> Option<String> {
        let all = mods::list(game);
        let back = ids.iter().filter(|id| *id != leaving);
        back.into_iter().find_map(|id| {
            let m = all.iter().find(|m| m.enabled && m.id == *id);
            let name = self.name(id);
            match m {
                None => Some(format!("The files of {name} are gone.")),
                Some(m) if stays(game, m) => Some(format!(
                    "{name} brings files that the game holds on to until it closes."
                )),
                _ if self.messy.contains(id) => Some(format!(
                    "{name} left something behind when it was taken out."
                )),
                _ => None,
            }
        })
    }

    fn last_first(&self, ids: &[String]) -> Vec<String> {
        let all = self.started.iter().rev();
        let mut out: Vec<_> = all.filter(|id| ids.contains(id)).cloned().collect();
        // One that is on but couldn't start.
        out.extend(ids.iter().filter(|id| !self.started.contains(id)).cloned());
        out
    }

    fn as_wanted(&self, ids: &[String]) -> Vec<String> {
        let all = self.wanted.iter();
        all.filter(|id| ids.contains(id)).cloned().collect()
    }

    /// What to start again, and what can't be.
    fn plan(&self, game: &Game) -> (Vec<String>, BTreeMap<String, String>) {
        let (mut again, mut fixed) = (vec![], BTreeMap::new());
        for pair in self.wrong() {
            let Some(with) = self.around(&pair, true) else {
                continue;
            };
            match self.why_not(game, &with, "") {
                None => again.extend(with),
                Some(why) => drop(fixed.insert(pair[1].clone(), why)),
            }
        }
        // Whatever clashes with one that can't move is as fixed as that one.
        for [gone, stayed] in self.past.iter() {
            if self.share(gone, stayed).is_some() {
                let why = format!(
                    "{} changes the same things and was taken out or started again meanwhile.",
                    self.name(gone)
                );
                fixed.entry(stayed.clone()).or_insert(why);
            }
        }
        (self.as_wanted(&again), fixed)
    }
}

fn place(ids: &[String], id: &str) -> usize {
    ids.iter().position(|i| i == id).unwrap_or(ids.len())
}

/// Whether mods that change the same thing run in the order that a restart would give them.
pub fn places(game: &Game) -> Places {
    let order = Order::now(game, &mods::list(game));
    let (again, fixed) = order.plan(game);
    let fixed = fixed.iter().map(|(id, why)| (order.name(id), why.clone()));
    Places {
        to_start: again.iter().map(|id| order.name(id)).collect(),
        fixed: fixed.collect(),
    }
}

/// Starts mods of the running game again, so that those that change the same thing come in the order
/// of a normal start. `may` says whether the person has accepted what a mod can do, because it starts
/// with the files that are there now. Returns the names of those that were started again.
pub fn arrange(game: &Game, may: &dyn Fn(&Mod) -> bool) -> Result<Vec<String>> {
    let dir = folder(game).filter(|d| is_ours(d));
    let dir = dir.ok_or("The game that is running can't start mods again.")?;
    let all = mods::list(game);
    let order = Order::now(game, &all);
    let (again, _) = order.plan(game);
    let Some(first) = again.first() else {
        return Ok(vec![]);
    };
    if let Some(why) = state(game).busy {
        return Err(format!("The order of your mods wasn't changed. {why}"));
    }
    let on = |id: &String| all.iter().find(|m| m.enabled && m.id == *id);
    if let Some(m) = again.iter().filter_map(on).find(|m| !may(m)) {
        return Err(format!("The order of your mods wasn't changed, because the files of {} can do more by now than you accepted. Look at \"What it can do\" in its details.", m.name));
    }
    let m = on(first).ok_or("Other mods run by now. Try again.")?;
    let more = json!({"out": order.last_first(&again), "back": again});
    ask(&dir, "arrange", m, &more, PATIENCE, &closed(game))?;
    Ok(again.iter().map(|id| order.name(id)).collect())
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
    let last = asked_last(&request);
    let number = number_after(&last);
    asked["number"] = json!(number);
    send(&request, &asked)?;
    let said = wait(&dir.join(PAGE_ANSWER), number, PAGE_PATIENCE, &closed(game)).ok();
    match said.as_ref().and_then(|s| s["problem"].as_str()) {
        Some("") => Ok(()),
        Some(problem) => Err(one_line(problem, 300)),
        None => {
            // Nothing may happen later, when nobody expects it any more.
            let _ = send(&request, &json!({"number": number, "do": ""}));
            Err("Defilade didn't answer. It may be loading, so try again in a moment.".into())
        }
    }
}

/// On Windows, a file can't be replaced in the moment in which the game or a virus scanner reads it.
fn send(request: &Path, asked: &Value) -> Result<()> {
    let mut tries = 0;
    loop {
        match write_json(request, asked, "Could not reach Defilade") {
            Err(_) if tries < 10 => tries += 1,
            done => return done,
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Why there was no answer, and whether the game had begun with what was asked.
#[derive(Debug, PartialEq)]
enum Silence {
    Slow(bool),
    Closed(bool),
}

/// What the helper says about a request.
fn wait(
    answer: &Path,
    number: u64,
    patience: Duration,
    closed: &dyn Fn() -> bool,
) -> std::result::Result<Value, Silence> {
    let (mut since, mut looked) = (Instant::now(), Instant::now());
    let mut begun = false;
    loop {
        let said = read_json(answer).unwrap_or_default();
        let ours = said["number"].as_f64() == Some(number as f64);
        if ours && said["problem"].is_string() {
            return Ok(said);
        }
        if ours && !begun && said["begun"] == true {
            (begun, since) = (true, Instant::now());
        }
        if since.elapsed() >= if begun { BEGUN_PATIENCE } else { patience } {
            return Err(Silence::Slow(begun));
        }
        if looked.elapsed() >= LOOK {
            if closed() {
                return Err(Silence::Closed(begun));
            }
            looked = Instant::now();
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

    /// Ends a made-up game that waits for a request which never comes. A mod is loaded with two
    /// requests, and each may take as long as `PATIENCE`.
    fn still_waiting(begun: Instant) {
        assert!(begun.elapsed() < PATIENCE * 3, "the game was asked nothing");
    }

    /// As if the helper had started in the game.
    fn starts(g: &Game) {
        let state = json!({"problem": "", "busy": "", "lobby": false});
        write_json(&folder(g).unwrap().join(STATE), &state, "x").unwrap();
    }

    #[test]
    fn says_why_it_has_to_wait() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&t.path().join("mods_disabled"), "maps", "");
        assert_eq!(state(&g), State::default());
        prepare(&g).unwrap();
        // Refused at once, not after the time an answer may take.
        let said = load(&g, &key("maps")).unwrap_err();
        assert!(said.contains("still starting"), "{said}");
        let dir = folder(&g).unwrap();
        assert!(!dir.join(REQUEST).exists());
        starts(&g);
        assert_eq!((state(&g), stuck(&g)), (State::default(), None));
        let busy = json!({"problem": "", "busy": "In a battle.\u{202e}", "lobby": true});
        write_json(&dir.join(STATE), &busy, "x").unwrap();
        let noted = json!({"late": ["maps", 4], "partly": ["maps"], "remains": ["Snow"]});
        write_json(&dir.join(LATE), &noted, "x").unwrap();
        let now = state(&g);
        assert_eq!(now.busy.as_deref(), Some("In a battle."));
        assert!(now.lobby && now.late == ["maps"] && now.partly == ["maps"]);
        assert_eq!(now.remains, ["Snow"]);
        let said = load(&g, &key("maps")).unwrap_err();
        assert_eq!(said, "maps wasn't loaded. In a battle.");
        assert!(t.path().join("mods_disabled/maps").is_dir());
        starts(&g);
        write_json(&dir.join(REQUEST), &json!({"number": 3}), "x").unwrap();
        assert!(stuck(&g).unwrap().contains("isn't answering"));
        let off = json!({"disabled_mods": [FOLDER]});
        fs::create_dir_all(g.loader_config.as_ref().unwrap().parent().unwrap()).unwrap();
        write_json(g.loader_config.as_ref().unwrap(), &off, "x").unwrap();
        assert!(stuck(&g).unwrap().contains("F9"));
    }

    #[test]
    fn notices_folders_that_were_moved_by_hand() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["there", "new"] {
            add(&g.mod_roots[0], id, "");
        }
        prepare(&g).unwrap();
        starts(&g);
        let late = folder(&g).unwrap().join(LATE);
        // Nothing is known yet.
        write_json(&late, &json!({"known": {}}), "x").unwrap();
        assert_eq!(state(&g), State::default());
        let known = json!({"dmm_live": "Load now", "there": "There", "gone": "Gone", "off": ""});
        write_json(&late, &json!({"known": known}), "x").unwrap();
        let now = state(&g);
        assert_eq!(now.failed.keys().collect::<Vec<_>>(), ["new"]);
        assert_eq!(now.strays, ["Gone"]);
    }

    #[test]
    fn gives_every_mod_back_also_when_the_game_is_slow_to_look() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b", "c"] {
            add(&g.mod_roots[0], id, "");
        }
        prepare(&g).unwrap();
        starts(&g);
        let dir = folder(&g).unwrap();
        let all = mods::list(&g);
        release(&dir, &all[0]);
        release(&dir, &all[1]);
        let asked = || read_json(&dir.join(REQUEST)).unwrap();
        assert_eq!(asked()["release"], json!(["a", "b"]));
        // The next one is asked for before the game has looked.
        let short = Duration::from_millis(10);
        let more = json!({"out": ["c"], "back": ["a"]});
        ask(&dir, "unload", &all[2], &more, short, &|| false).unwrap_err();
        assert_eq!(asked()["release"], json!(["a", "b"]));
        // A game that stood still and looks now doesn't take it out after all.
        assert_eq!(asked()["do"], "");
        assert!(asked()["out"].is_null() && asked()["back"].is_null());
        let heard = json!({"number": asked()["number"], "problem": ""});
        write_json(&dir.join(ANSWER), &heard, "x").unwrap();
        release(&dir, &all[2]);
        assert_eq!(asked()["release"], json!(["c"]));
    }

    #[test]
    fn waits_for_a_large_mod_and_notices_that_the_game_closed() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join(ANSWER);
        let short = Duration::from_millis(100);
        let say = |said: Value| write_json(&file, &said, "x").unwrap();
        assert_eq!(wait(&file, 1, short, &|| false), Err(Silence::Slow(false)));
        say(json!({"number": 1, "begun": true}));
        std::thread::scope(|s| {
            let waiting = s.spawn(|| wait(&file, 1, short, &|| false));
            std::thread::sleep(short * 4);
            say(json!({"number": 1, "problem": ""}));
            assert_eq!(waiting.join().unwrap().unwrap()["problem"], "");
        });
        say(json!({"number": 2, "begun": true}));
        assert_eq!(wait(&file, 2, short, &|| true), Err(Silence::Closed(true)));
    }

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
        starts(&g);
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
        unload(&g, &now().0, &|_| true).unwrap();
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
        starts(&g);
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
        let mut loads = 0;
        for _ in 0..150 {
            let id = ids[pick(3) as usize];
            let key = mods::list(&g).iter().find(|m| m.id == id).map(Key::of);
            match (pick(3), key) {
                (0, Some(key)) => {
                    if load(&g, &key).is_ok() {
                        loads += 1;
                        there.get_mut(id).unwrap().1 = true;
                    }
                }
                (1, Some(key)) => {
                    if unload(&g, &key, &|_| true).is_ok() {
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
        assert!(there.len() == 3 && loads > 10, "{loads}");
        stop.send(()).unwrap();
        helper.join().unwrap();
    }

    /// `late.json` as the helper leaves it.
    fn runs(g: &Game, order: &[&str], more: Value) {
        let mut noted = json!({"order": order});
        for (key, value) in more.as_object().unwrap() {
            noted[key] = value.clone();
        }
        write_json(&folder(g).unwrap().join(LATE), &noted, "x").unwrap();
    }

    #[test]
    fn puts_only_what_clashes_in_order() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        // By name, as nobody gives a priority.
        for (id, needs, code) in [
            ("a", "", "_x.speed = 5"),
            ("b", "", "_x.speed = 6"),
            ("c", "\"b\"", "pass"),
            ("d", "", "_x.other = 1"),
            ("e", "", "_x.speed = 7"),
        ] {
            add(root, id, needs);
            let code = format!(
                "extends Node\nvar _x = load(\"res://x.gd\")\nfunc _mod_init(api):\n\t{code}\n"
            );
            fs::write(root.join(id).join("main.gd"), code).unwrap();
        }
        prepare(&g).unwrap();
        starts(&g);
        let plan = || Order::now(&g, &mods::list(&g)).plan(&g);
        runs(&g, &["a", "b", "c", "d", "e"], json!({}));
        assert_eq!(places(&g), Places::default());
        assert!(
            arrange(&g, &|_| true).unwrap().is_empty(),
            "nobody asks the game"
        );
        // Late, but where it belongs, or nothing to do with the others.
        runs(&g, &["a", "b", "c", "e", "d"], json!({}));
        assert_eq!(places(&g), Places::default());

        // With the one that needs it. `d` goes on running.
        runs(&g, &["b", "c", "d", "e", "a"], json!({}));
        assert_eq!(
            plan(),
            (
                ["a", "b", "c", "e"].map(String::from).into(),
                BTreeMap::new()
            )
        );
        let order = Order::now(&g, &mods::list(&g));
        assert_eq!(order.last_first(&plan().0), ["a", "e", "c", "b"]);
        let e = arrange(&g, &|m| m.id != "e").unwrap_err();
        assert!(e.contains("files of e can do more"), "{e}");

        // What leaves takes along what came after it, but not what needs it: that goes first.
        assert_eq!(
            order.around(&[&"b".into()], false).unwrap(),
            ["b", "e", "a"]
        );
        assert_eq!(order.around(&[&"d".into()], false).unwrap(), ["d"]);
        assert!(order.around(&[&"gone".into()], false).is_none());

        // One that can't be taken out. Only those that depend on it need a restart.
        runs(&g, &["b", "c", "d", "e", "a"], json!({"messy": ["b"]}));
        let (again, fixed) = plan();
        assert!(again.is_empty() && fixed["a"].starts_with("b left something"));
        assert_eq!(places(&g).fixed.len(), 1);
        fs::write(root.join("e/mod.json"), r#"{"id":"e","packs":["x.pck"]}"#).unwrap();
        runs(&g, &["a", "e", "b", "c", "d"], json!({}));
        assert!(plan().1["b"].contains("until it closes"));

        // Something else went from under it, such as in the F9 menu.
        runs(
            &g,
            &["a", "b", "c", "d", "e"],
            json!({"past": {"a": ["d", "e"], "gone": ["e"]}}),
        );
        let (again, fixed) = plan();
        assert!(again.is_empty() && fixed.len() == 1 && fixed["e"].contains("a changes the same"));
        // Mods can write to that file.
        for bad in [
            json!({"past": [3]}),
            json!({"past": {"a": 7, "b": [[], null]}, "messy": 1}),
        ] {
            runs(&g, &["a", "a", "nobody", "b"], bad);
            assert_eq!(places(&g), Places::default());
        }
    }

    #[test]
    fn takes_a_mod_out_and_tells_what_is_left() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "maps", "");
        prepare(&g).unwrap();
        starts(&g);
        let dir = folder(&g).unwrap();
        let key = Key::of(mods::list(&g).iter().find(|m| m.id == "maps").unwrap());
        let game_side = |problem: &'static str| {
            let dir = dir.clone();
            let last = read_json(&dir.join(REQUEST)).unwrap_or_default()["number"].clone();
            let begun = Instant::now();
            std::thread::spawn(move || loop {
                still_waiting(begun);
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
        assert!(unload(&g, &key, &|_| true)
            .unwrap_err()
            .contains("wasn't taken out"));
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
        assert_eq!(unload(&g, &key, &|_| true).unwrap(), ["a", "b"]);
        helper.join().unwrap();
        // The report on the game doesn't take the move for something a mod did.
        assert!(!on(&g) && loaded(&g) == ["maps"]);
        let last = read_json(&dir.join(REQUEST)).unwrap();
        assert_eq!(last["release"], json!(["maps"]));
        assert!(unload(&g, &key, &|_| true)
            .unwrap_err()
            .contains("no longer there"));
    }

    /// Answers like the helper in the game: yes to a hold, and `problem` to loading.
    fn answer(g: &Game, problem: &'static str) -> std::thread::JoinHandle<Value> {
        let dir = folder(g).unwrap();
        let mut last = read_json(&dir.join(REQUEST)).unwrap_or_default()["number"].clone();
        let there = g.mod_roots[0].clone();
        let begun = Instant::now();
        std::thread::spawn(move || loop {
            still_waiting(begun);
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
        starts(&g);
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
        assert_eq!(last["release"], json!(["maps"]));

        // Nobody answers, and nobody may load it later.
        let said = load_within(&g, &key("maps"), Duration::from_millis(50), &|| false);
        let said = said.unwrap_err();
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
    fn a_pack_stays_where_the_game_reads_it() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        prepare(&g).unwrap();
        starts(&g);
        let off = t.path().join("mods_disabled");
        add(&off, "maps", "");
        let packs = r#"{"id": "maps", "packs": ["maps.zip"]}"#;
        fs::write(off.join("maps/mod.json"), packs).unwrap();
        let there = g.mod_roots[0].join("maps");
        let helper = answer(&g, "It can't start.");
        assert!(load_within(&g, &key("maps"), PATIENCE, &|| false).is_err());
        helper.join().unwrap();
        assert!(
            there.exists(),
            "the pack may have been put in before it failed"
        );
        // Off, because nothing tells the game to give it back.
        let asked = read_json(&folder(&g).unwrap().join(REQUEST)).unwrap();
        assert!(!asked["release"]
            .as_array()
            .is_some_and(|r| r.contains(&json!("maps"))));
    }

    #[test]
    fn a_mod_with_an_open_library_stays_too() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "fast", "");
        let is = |g: &Game| stays(g, &mods::list(g)[0]);
        assert!(!is(&g));
        fs::create_dir(g.mod_roots[0].join("fast/native")).unwrap();
        assert!(is(&g));
    }

    #[test]
    fn copes_with_whatever_a_mod_wrote_there() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        prepare(&g).unwrap();
        let dir = folder(&g).unwrap();
        add(&g.mod_roots[0], "maps", "");
        let maps = mods::list(&g).into_iter().find(|m| m.id == "maps").unwrap();
        for odd in [
            "[1]",
            "3",
            "null",
            "{\"number\": 18446744073709551615}",
            "{\"number\": [], \"release\": 5}",
        ] {
            for file in [REQUEST, ANSWER, STATE, LATE] {
                fs::write(dir.join(file), odd).unwrap();
            }
            state(&g);
            release(&dir, &maps);
            let asked = read_json(&dir.join(REQUEST)).unwrap();
            assert_eq!(asked["release"], json!(["maps"]), "{odd}");
            assert_eq!(asked["number"], 1, "{odd}");
        }
    }

    #[test]
    fn asks_the_game_nothing_about_a_second_copy() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "maps", "");
        let off = t.path().join("mods_disabled");
        add(&off, "maps", "");
        fs::rename(off.join("maps"), off.join("maps-old")).unwrap();
        prepare(&g).unwrap();
        starts(&g);
        let why = load(&g, &key("maps-old")).unwrap_err();
        assert!(why.contains("in the folder maps."), "{why}");
        assert!(!folder(&g).unwrap().join(REQUEST).exists());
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
            let begun = Instant::now();
            std::thread::spawn(move || loop {
                still_waiting(begun);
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
