//! Lets mods that hold themselves back online run in a match where everybody agreed. Experimental, and
//! on unless the player turns it off.
//!
//! Play puts a small helper mod in place. It answers each mod's own question whether the match
//! is online (see `lobby/main.gd`). No file of a mod changes, and the guard takes the helper out
//! again. Players are asked in the game's lobby (see `docs/lobby-consent.md`).

use crate::{
    conflicts::{self, Clash, Report},
    ctx, extender,
    game::Game,
    leftovers::Helper,
    mods::{self, read_json, Mod},
    online::{self, Answer, Form, Record},
    order::Key,
    suggest, write_json, Result,
};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// Also its id. `install` refuses a mod that calls itself this.
pub(crate) const FOLDER: &str = "dmm_lobby";
macro_rules! modded {
    ($name:literal) => {
        (
            concat!("modded_", $name, ".gd"),
            include_str!(concat!("../lobby/modded/", $name, ".gd")),
        )
    };
}
/// Its scripts. `main.gd` loads the others.
const PARTS: [(&str, &str); 32] = [
    ("main.gd", include_str!("../lobby/main.gd")),
    ("asking.gd", include_str!("../lobby/asking.gd")),
    ("consent.gd", include_str!("../lobby/consent.gd")),
    ("consent_page.gd", include_str!("../lobby/consent_page.gd")),
    ("lobby_line.gd", include_str!("../lobby/lobby_line.gd")),
    ("parts.gd", include_str!("../lobby/parts.gd")),
    ("part_sign.gd", include_str!("../lobby/part_sign.gd")),
    ("chat_consent.gd", include_str!("../lobby/chat_consent.gd")),
    ("catchup.gd", include_str!("../lobby/catchup.gd")),
    ("fresh.gd", include_str!("../lobby/fresh.gd")),
    ("rest_page.gd", include_str!("../lobby/rest_page.gd")),
    // Modded Multiplayer. In the game's folder its files lie beside the others.
    modded!("hub"),
    modded!("browser"),
    modded!("browser_pick"),
    modded!("browser_rules"),
    modded!("browser_search"),
    modded!("compare"),
    modded!("create"),
    modded!("join_page"),
    modded!("line"),
    modded!("look"),
    modded!("maps"),
    modded!("maps_book"),
    modded!("match"),
    modded!("mods_view"),
    modded!("room"),
    modded!("rules"),
    modded!("seats"),
    modded!("settings"),
    modded!("setups"),
    modded!("told"),
    modded!("window"),
];
/// The mods it may answer, for this one game.
const LIST: &str = "lobby.json";
/// What was in such lists before, in the folder of DefiladeSE. Some mods write scripts of their own
/// while they run, and only somebody who saw them before that knows which ones they came with.
const EARLIER: &str = "dmm-lobby-earlier.json";
/// Other files that change during a game.
const DATA: [&str; 9] = [
    "here.json",
    "leave.json",
    "left.json",
    "back.json",
    "came.json",
    "wanted.json",
    "opened.json",
    crate::fresh::FILE,
    crate::fresh::AGAIN,
];
/// What it decided, one file for each copy of the game.
const STATE: &str = "state-";
const FORMAT: u32 = 1;
/// Of a fingerprint. A lobby has little room, and this only has to tell honest versions apart.
const PRINT: usize = 12;
/// As in the helper.
const MOST_SCRIPTS: usize = 2000;
/// In a mod's `mod.json`: `visual`, `host`, `everyone` or `never`.
const LABEL: &str = "lobby_mods";
/// Also in `mod.json`: the parts that hold themselves back online, `{"<part>": {"name", "kind"}}`.
/// The rest of such a mod runs online anyway, so only a part is asked about, and only while the
/// player who hosts wants it (see `lobby/parts.gd`).
const HAS_PARTS: &str = "lobby_parts";
const MOST_PARTS: usize = 4;
/// In our list, never in a mod's files. See `set_private`.
const PRIVATE: &str = "private";
/// In our list: the mods that are here but turned off in the manager. Before joining a lobby the
/// player reads that such a mod only has to be turned on. Nobody else hears of them.
const RESTING: &str = "resting";
const MOST_RESTING: usize = 500;
/// Mods we leave alone whatever they say. The Undead's licence doesn't allow changing it.
const NEVER: [&str; 1] = ["zombie_defilade"];

pub(crate) fn folder(game: &Game) -> Option<PathBuf> {
    Some(game.mod_roots.first()?.join(FOLDER))
}

fn manifest() -> Value {
    json!({
        "id": FOLDER,
        "name": "Mods in agreed lobbies",
        "version": "1",
        "author": "Defilade Mod Management",
        "description": "Lets mods run in a match where every player agreed. Only here while you play.",
        // Before every mod it answers. Only the helper that has to go last is earlier.
        "priority": -1_900_000,
        "entry": "main.gd",
    })
}

fn is_data(name: &str) -> bool {
    name == LIST || DATA.contains(&name) || (name.starts_with(STATE) && name.ends_with(".json"))
}

pub(crate) fn helper() -> Helper {
    Helper {
        folder: FOLDER,
        manifest: manifest(),
        scripts: PARTS.to_vec(),
        data: is_data,
    }
}

/// Whether all of our scripts are there as we wrote them. Other files don't matter: nothing loads them.
pub(crate) fn has_our_scripts(dir: &Path) -> bool {
    PARTS
        .iter()
        .all(|(name, text)| fs::read_to_string(dir.join(name)).is_ok_and(|s| s == *text))
}

/// True only for exactly what we wrote. Anything else with this name has to stay visible.
pub(crate) fn is_ours(dir: &Path) -> bool {
    let known = |e: fs::DirEntry| {
        let name = e.file_name().to_string_lossy().into_owned();
        let name = name.strip_suffix(".tmp").unwrap_or(&name);
        name == "mod.json" || is_data(name) || PARTS.iter().any(|(part, _)| *part == name)
    };
    dir.file_name().is_some_and(|n| n == FOLDER)
        && fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(known)))
        && has_our_scripts(dir)
        && read_json(&dir.join("mod.json"))
            .is_ok_and(|m| crate::leftovers::same_manifest(&m, &manifest()))
}

/// The window asks for many things at a time, and none may write over what another one just wrote.
pub(crate) fn alone() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn earlier(game: &Game) -> Map<String, Value> {
    let read = |dir: PathBuf| read_json(&dir.join(EARLIER)).ok();
    let known = extender::folder(game).and_then(read).unwrap_or_default();
    known["mods"].as_object().cloned().unwrap_or_default()
}

/// Only for the game that starts right after this. The guard, or a failed start, takes it out.
pub fn prepare(game: &Game) -> Result<()> {
    let _alone = alone();
    let what = "Could not set up mods in agreed lobbies";
    clean(game);
    let dir = folder(game).ok_or("No mod folder found")?;
    if dir.exists() {
        // From another version of the app, or not ours at all. Either way it is kept.
        mods::retire(&game.mod_roots[0], &dir)?;
    }
    ctx(fs::create_dir_all(&dir), what)?;
    let mods = list(game, None);
    remember(game, &mods);
    write_list(&dir, mods, Some(resting(game)))?;
    // Without a mod.json the folder does nothing yet.
    for (name, text) in PARTS {
        ctx(fs::write(dir.join(name), text), what)?;
    }
    write_json(&dir.join("mod.json"), &manifest(), what)?;
    // It can be switched off in the F9 menu like any mod.
    mods::switch_on_in_game(game, FOLDER)
}

/// Everything in `mods`, also what is switched off under F9, because it can be switched on there
/// during the game. The helper only counts what really runs. `before` is the list of this game, if
/// there is one, so that nothing is looked at twice.
fn list(game: &Game, before: Option<&Map<String, Value>>) -> Map<String, Value> {
    let first = before.is_none();
    let earlier = earlier(game);
    let nothing = Map::new();
    let before = before.unwrap_or(&nothing);
    // Both read every mod, so at Play they do it at the same time. The player is waiting for the game.
    let (all, clashes) = std::thread::scope(|s| {
        let clashes = first.then(|| s.spawn(|| find_clashes(game)));
        let all = online::all(game);
        (all, clashes.and_then(|c| c.join().ok()))
    });
    let counts = |m: &Mod| m.active_folder && m.problem.is_none();
    // Of two copies of a mod, the one in the first folder runs. The list stays in load order.
    let runs = |m: &Mod| {
        !all.iter()
            .any(|(other, _)| counts(other) && other.id == m.id && other.root < m.root)
    };
    let mut known = Map::new();
    for (m, record) in all.iter().filter(|(m, _)| counts(m) && runs(m)) {
        let (now, then) = (before.get(&m.id), earlier.get(&m.id));
        known.extend(entry(game, m, record, now, then));
    }
    let same = known
        .iter()
        .all(|(id, about)| before.get(id) == Some(about))
        && before
            .iter()
            .all(|(id, about)| known.contains_key(id) || about["left"] == true);
    if first || !same {
        let clashes = clashes.unwrap_or_else(|| find_clashes(game));
        name_clashes(game, &mut known, &clashes);
    }
    known
}

fn resting(game: &Game) -> Map<String, Value> {
    let earlier = earlier(game);
    let all = online::all(game);
    let off = all
        .iter()
        .filter(|(m, _)| !m.active_folder && m.problem.is_none())
        .take(MOST_RESTING);
    let about = |(m, record): &(Mod, Arc<Record>)| {
        // As in `entry`: with a script that it wrote itself it is still the same mod.
        let same = |e: &&Value| {
            let dir = mods::path_of(game, m);
            e["was"] == was(&dir) && is_still(&dir, e)
        };
        let print = earlier.get(&m.id).filter(same);
        let print = print.and_then(|e| e["print"].as_str());
        let print = print.or(record.print.get(..PRINT))?;
        let short = json!({"name": m.name, "version": m.version, "print": print});
        Some((m.id.clone(), short))
    };
    off.filter_map(about).collect()
}

/// Mods that the player is building and that run only on this PC. They aren't in what the others get, and nobody
/// is asked about them. Only the player can say so, here: a mod's own files have no word for it, or any mod could
/// keep quiet about itself. Such a mod goes on hearing that the match is online. Does nothing without the helper.
pub fn set_private(game: &Game, ids: &[String]) -> Result<()> {
    let _alone = alone();
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        return Ok(());
    };
    let mut list = read_json(&dir.join(LIST))?;
    if list[PRIVATE] == json!(ids) {
        return Ok(());
    }
    list[PRIVATE] = json!(ids);
    let what = "Could not write the list of mods for agreed lobbies";
    write_json(&dir.join(LIST), &list, what)
}

/// Mods can hold any text, and a slip in reading one must not keep the game from starting.
fn find_clashes(game: &Game) -> Report {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| conflicts::find(game)))
        .unwrap_or_default()
}

/// Brings the list up to date with what is on the disk. Mods can get there without us, and their
/// files can change while the game runs. Does nothing without a game that has the helper.
pub fn refresh(game: &Game) -> Result<()> {
    let _alone = alone();
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        return Ok(());
    };
    let list_was = read_json(&dir.join(LIST))?;
    let was = list_was["mods"].as_object().cloned().unwrap_or_default();
    let resting = resting(game);
    let mut now = list(game, Some(&was));
    // What left something behind counts until the next start.
    for (id, about) in was.iter().filter(|(_, about)| about["left"] == true) {
        now.entry(id.clone()).or_insert_with(|| about.clone());
    }
    if now == was && list_was[RESTING].as_object() == Some(&resting) {
        return Ok(());
    }
    // What was loaded during the game stays last.
    let mut known: Map<_, _> = was
        .keys()
        .filter_map(|id| Some((id.clone(), now.shift_remove(id)?)))
        .collect();
    known.append(&mut now);
    remember(game, &known);
    write_list(&dir, known, Some(resting))
}

/// What `add` needs to know about a mod, from before the game loads it: some write scripts of their
/// own as they start, and with those it would count as another version than at the other players.
pub fn look(game: &Game, key: &Key) -> Option<(String, Value)> {
    folder(game).filter(|d| is_ours(d))?;
    let m = mods::list(game).into_iter().find(|m| Key::of(m) == *key)?;
    let record = online::look(&mods::path_of(game, &m));
    entry(game, &m, &record, None, earlier(game).get(&m.id))
}

/// Adds a mod that was loaded into the running game. Everybody has to agree again then. Does
/// nothing if the game was started without the helper.
pub fn add(game: &Game, seen: Option<(String, Value)>) -> Result<()> {
    let _alone = alone();
    let (Some(dir), Some((id, about))) = (folder(game).filter(|d| is_ours(d)), seen) else {
        return Ok(());
    };
    let list = read_json(&dir.join(LIST))?;
    let mut known = list["mods"].as_object().cloned().unwrap_or_default();
    known.shift_remove(&id);
    known.insert(id, about);
    remember(game, &known);
    name_clashes(game, &mut known, &find_clashes(game));
    write_list(&dir, known, None)
}

/// The same for a mod that was taken out of the running game. If it `left` something behind,
/// whoever joins the lobby later still has to agree to it.
pub fn remove(game: &Game, id: &str, left: bool) -> Result<()> {
    let _alone = alone();
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        return Ok(());
    };
    let list = read_json(&dir.join(LIST))?;
    let mut known = list["mods"].as_object().cloned().unwrap_or_default();
    match known.get_mut(id) {
        Some(about) if left => about["left"] = json!(true),
        _ => drop(known.shift_remove(id)),
    }
    write_list(&dir, known, None)
}

/// Writes to each mod with which others it changes the same thing, where the load order decides who
/// wins. If two players load those in another order, their games differ.
fn name_clashes(game: &Game, known: &mut Map<String, Value>, report: &Report) {
    let all = mods::list(game);
    let id = |key: &Key| all.iter().find(|m| Key::of(m) == *key).map(|m| &m.id);
    let mut with: BTreeMap<&String, BTreeSet<&String>> = BTreeMap::new();
    // Who gets a key is up to each player's own PC.
    let matters = |c: &&Clash| c.order_decides && c.parts.iter().all(|p| p.hotkey.is_none());
    for c in report.clashes.iter().filter(matters) {
        if let (Some(a), Some(b)) = (id(&c.parts[0].key), id(&c.parts[1].key)) {
            with.entry(a).or_default().insert(b);
            with.entry(b).or_default().insert(a);
        }
    }
    for (id, about) in known {
        about["clashes"] = json!(with.get(id).into_iter().flatten().collect::<Vec<_>>());
    }
}

/// Without it, a mod's own scripts count as other files at the next start. That is worth a try, and
/// no reason to stop.
fn remember(game: &Game, mods: &Map<String, Value>) {
    let Some(dir) = extender::folder(game) else {
        return;
    };
    let before = earlier(game);
    let mut known = before.clone();
    let there: BTreeSet<_> = mods::list(game).into_iter().map(|m| m.id).collect();
    known.retain(|id, _| there.contains(id));
    for (id, about) in mods {
        let mut about = about.clone();
        // These are only about one game.
        for what in ["left", "clashes"] {
            about.as_object_mut().map(|a| a.shift_remove(what));
        }
        // An update can be undone, and then the version from before counts again.
        if let Some(e) = before.get(id).filter(|e| e.is_object()) {
            let mut e = e.clone();
            let older = e.as_object_mut().and_then(|e| e.shift_remove("replaced"));
            let is_new = e["print"] != about["print"];
            if let Some(replaced) = if is_new { Some(e) } else { older } {
                about["replaced"] = replaced;
            }
        }
        known.insert(id.clone(), about);
    }
    if known != before {
        let _ = write_json(&dir.join(EARLIER), &json!({"mods": known}), "");
    }
}

/// Without `resting`, what was known about those stays until the next `refresh`.
fn write_list(
    dir: &Path,
    mods: Map<String, Value>,
    resting: Option<Map<String, Value>>,
) -> Result<()> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let made = now.map_or(0, |t| t.as_secs());
    // Whoever turned the switch on agreed for a match between copies on this PC, where nobody is asked.
    let mut list = json!({"format": FORMAT, "made": made, "agree": true, "mods": mods});
    if let Ok(before) = read_json(&dir.join(LIST)) {
        list[PRIVATE] = before[PRIVATE].clone();
        list[RESTING] = before[RESTING].clone();
    }
    if let Some(resting) = resting {
        list[RESTING] = Value::Object(resting);
    }
    let what = "Could not write the list of mods for agreed lobbies";
    write_json(&dir.join(LIST), &list, what)
}

/// What the helper needs to know about a mod. Those that never ask are in the list too, because
/// players should see everything that runs in a match, and not only what waits for their answer.
/// `before` is what this game's list says, `earlier` what one before it said.
fn entry(
    game: &Game,
    m: &Mod,
    record: &Record,
    before: Option<&Value>,
    earlier: Option<&Value>,
) -> Option<(String, Value)> {
    let dir = mods::path_of(game, m);
    let manifest = read_json(&dir.join("mod.json")).ok()?;
    // A mod that writes scripts of its own while it runs is still the same mod.
    let same = |b: &&Value| b["was"] == was(&dir) && is_still(&dir, b);
    if let Some(b) = before.filter(same) {
        let mut about = b.clone();
        about["page"] = json!(m.source.as_ref().map_or(0, |s| s.mod_id));
        return Some((m.id.clone(), about));
    }
    let kind = kind_of(&m.id, &manifest);
    let print = record.print.get(..PRINT)?;
    let mut files = Vec::new();
    find_scripts(&dir, "", &mut files);
    files.sort();
    // Only shown to players, as a guess. It never counts as what the author said.
    let hint = match kind {
        // Looking takes a while, and the same files give the same guess.
        "" if before.is_some_and(|b| b["print"] == print && b["kind"] == "") => {
            before.and_then(|b| b["hint"].as_str()).unwrap_or_default()
        }
        "" => match suggest::suggest(&dir, record).kind {
            suggest::Kind::Host => "host",
            suggest::Kind::Everyone => "everyone",
            suggest::Kind::Unknown => "",
        },
        _ => "",
    };
    let parts = parts_of(kind, &manifest);
    let mut about = json!({
        "name": m.name,
        "version": m.version,
        "print": print,
        "files": files,
        "scripts": print_of(&dir, &files),
        "was": was(&dir),
        "kind": kind,
        "hint": hint,
        "asks": asks(record),
        "reached": reached(record),
        "page": m.source.as_ref().map_or(0, |s| s.mod_id),
    });
    if !parts.is_empty() {
        about["asks"] = json!(0);
        about["parts"] = Value::Object(parts);
    }
    // Only which files it came with. A newer version of the app may know the rest better.
    let mut versions = earlier.into_iter().flat_map(|e| [e, &e["replaced"]]);
    let known = |e: &&Value| e["print"].is_string() && same(e);
    if let Some(e) = versions.find(known) {
        for what in ["print", "files", "scripts"] {
            about[what] = e[what].clone();
        }
    }
    Some((m.id.clone(), about))
}

/// Tells the helper which files this is about, because only the game knows which ones it loaded. The
/// helper works it out the same way (`print_of` in `main.gd`). It has no part in what players compare.
fn print_of(dir: &Path, files: &[String]) -> String {
    let one = |name: &String| match fs::read(dir.join(name)) {
        Ok(bytes) => format!("{} {name}", hex(&Sha256::digest(bytes))),
        Err(_) => format!(" {name}"),
    };
    let all: Vec<_> = files.iter().map(one).collect();
    hex(&Sha256::digest(all.join("\n")))
}

fn is_still(dir: &Path, about: &Value) -> bool {
    let names = about["files"].as_array().into_iter().flatten();
    let files: Vec<_> = names.filter_map(|f| f.as_str().map(String::from)).collect();
    about["scripts"] == print_of(dir, &files)
}

/// The names of all scripts.
fn find_scripts(dir: &Path, inside: &str, found: &mut Vec<String>) {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        // Such as what a Mac leaves in a zip. The helper leaves them out as well.
        if name.starts_with('.') || found.len() >= MOST_SCRIPTS {
            continue;
        }
        if e.path().is_dir() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                find_scripts(&e.path(), &format!("{inside}{name}/"), found);
            }
        } else if name.to_lowercase().ends_with(".gd") {
            found.push(format!("{inside}{name}"));
        }
    }
}

/// What else an update brings: `mod.json` and everything Godot loads as a whole, by size and date.
fn was(dir: &Path) -> String {
    const WHOLE: &[&str] = &[
        "pck", "zip", "tscn", "scn", "tres", "res", "gdc", "dll", "so",
    ];
    let mut found = vec![hex(&fs::read(dir.join("mod.json")).unwrap_or_default())];
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(at) = dirs.pop() {
        for e in fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = e.path();
            let kind = path.extension().map(|x| x.to_string_lossy().to_lowercase());
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(path);
            } else if kind.is_some_and(|k| WHOLE.contains(&k.as_str()))
                && found.len() < MOST_SCRIPTS
            {
                let about = e.metadata().map(|m| (m.len(), m.modified().ok()));
                // Not the whole path, because loading a mod moves its folder.
                let inside = path.strip_prefix(dir).unwrap_or(&path);
                found.push(format!("{inside:?} {about:?}"));
            }
        }
    }
    found.sort();
    hex(&Sha256::digest(found.join("\n")))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What a mod says about its parts, as far as it makes sense. A mod that must stay off has none.
fn parts_of(kind: &str, manifest: &Value) -> Map<String, Value> {
    let parts = manifest[HAS_PARTS].as_object().into_iter().flatten();
    let good = parts.filter(|(id, about)| {
        let known = matches!(about["kind"].as_str(), Some("visual" | "host" | "everyone"));
        kind != "never" && known && crate::unpack::is_safe_name(id) && about["name"].is_string()
    });
    let entry = |(id, about): (&String, &Value)| {
        let short = json!({"name": about["name"], "kind": about["kind"]});
        (id.clone(), short)
    };
    good.take(MOST_PARTS).map(entry).collect()
}

fn kind_of<'a>(id: &str, manifest: &'a Value) -> &'a str {
    match manifest[LABEL].as_str() {
        _ if NEVER.iter().any(|n| id.eq_ignore_ascii_case(n)) => "never",
        Some(kind @ ("visual" | "host" | "everyone")) => kind,
        // Nobody said, so it counts as needed on every PC.
        None if manifest[LABEL].is_null() => "",
        // Also for a word we don't know: it may mean no.
        _ => "never",
    }
}

/// What an agreed lobby can do for a mod that asks whether it is online.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outlook {
    Runs,
    /// Some of it looks at the network state itself, which our answer doesn't reach.
    Partly,
    /// All of it does.
    OutOfReach,
    /// Its author or its licence says no.
    LeftAlone,
}

pub fn outlook(game: &Game, m: &Mod, record: &Record) -> Outlook {
    let itself = |u: &online::Use| u.form == Form::Network && !u.covered;
    match read_json(&mods::path_of(game, m).join("mod.json")) {
        Ok(manifest) if kind_of(&m.id, &manifest) != "never" => match reached(record) {
            false => Outlook::OutOfReach,
            true if record.uses.iter().any(itself) => Outlook::Partly,
            true => Outlook::Runs,
        },
        _ => Outlook::LeftAlone,
    }
}

/// 1 if the mod asks whether it is online, 0 if not, 2 if that can't be told.
fn asks(record: &Record) -> u8 {
    match record.answer {
        Answer::Asks => 1,
        Answer::NotFound => 0,
        Answer::CantTell => 2,
    }
}

/// Whether our answer gets to the mod. One that only looks at the network state itself doesn't
/// hear it, so nobody should be told that it runs.
fn reached(record: &Record) -> bool {
    let asks_us = |form| matches!(form, Form::Call | Form::ByName | Form::Unclear);
    record.answer != Answer::Asks || record.uses.iter().any(|u| asks_us(u.form))
}

/// It does nothing without a game started just before, so a failure doesn't matter.
pub fn clean(game: &Game) {
    if let Some(dir) = folder(game).filter(|d| is_ours(d)) {
        let _ = fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add as put, game};

    const ASKS: &str = "extends Node\nvar _api\nfunc _mod_init(api):\n\t_api = api\nfunc _process(_d):\n\tif _api.is_online_mp():\n\t\treturn\n";

    fn asking(root: &Path, id: &str, label: &str) {
        put(root, id, "");
        fs::write(root.join(id).join("main.gd"), ASKS).unwrap();
        let mut manifest = read_json(&root.join(id).join("mod.json")).unwrap();
        if !label.is_empty() {
            manifest[LABEL] = json!(label);
        }
        write_json(&root.join(id).join("mod.json"), &manifest, "x").unwrap();
    }

    fn listed(g: &Game) -> Value {
        read_json(&folder(g).unwrap().join(LIST)).unwrap()["mods"].clone()
    }

    #[test]
    fn only_the_player_keeps_a_mod_to_themselves() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        asking(root, "mine", "private");
        asking(root, "other", "own");
        let file = root.join(FOLDER).join(LIST);
        set_private(&g, &["mine".into()]).unwrap();
        assert!(!file.exists(), "nothing without the helper");
        prepare(&g).unwrap();
        let list = read_json(&file).unwrap();
        assert!(list[PRIVATE].is_null(), "a mod can't say it");
        assert_eq!(list["mods"]["mine"]["kind"], "never");
        assert_eq!(list["mods"]["other"]["kind"], "never");
        set_private(&g, &["mine".into()]).unwrap();
        put(root, "later", "");
        refresh(&g).unwrap();
        let list = read_json(&file).unwrap();
        assert!(!list["mods"]["later"].is_null());
        assert_eq!(list[PRIVATE], json!(["mine"]), "kept with a new list");
        set_private(&g, &[]).unwrap();
        assert_eq!(read_json(&file).unwrap()[PRIVATE], json!([]));
    }

    #[test]
    fn what_is_turned_off_is_listed_apart() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let (root, off) = (&g.mod_roots[0], t.path().join("mods_disabled"));
        asking(root, "on", "");
        asking(&off, "tanks", "");
        let resting = || {
            read_json(&root.join(FOLDER).join(LIST)).unwrap()[RESTING]
                .as_object()
                .cloned()
        };
        prepare(&g).unwrap();
        let first = resting().unwrap();
        assert_eq!(first.keys().collect::<Vec<_>>(), ["tanks"]);
        assert!(listed(&g).get("tanks").is_none());
        // A new download lands there, and the mods that are on stay as they were.
        asking(&off, "rain", "");
        refresh(&g).unwrap();
        assert_eq!(resting().unwrap().len(), 2);
        // Loaded into the running game: the same files have the same print in both lists.
        let print = resting().unwrap()["rain"]["print"].clone();
        fs::rename(off.join("rain"), root.join("rain")).unwrap();
        refresh(&g).unwrap();
        assert_eq!(resting().unwrap().len(), 1);
        assert_eq!(listed(&g)["rain"]["print"], print);
        set_private(&g, &["on".into()]).unwrap();
        remove(&g, "rain", false).unwrap();
        assert_eq!(resting().unwrap().len(), 1, "kept with a new list");
    }

    #[test]
    fn lists_the_mods_that_ask_and_respects_a_no() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        let before = |id: &str| fs::read(root.join(id).join("main.gd")).unwrap();
        for (id, label) in [
            ("older", ""),
            ("looks", "visual"),
            ("hosted", "host"),
            ("refuses", "never"),
            ("odd", "sometimes"),
            ("zombie_defilade", ""),
        ] {
            asking(root, id, label);
        }
        put(root, "silent", "");
        put(root, "direct", "");
        let direct = "extends Node\nfunc _process(_d):\n\tif Net.is_client():\n\t\treturn\n";
        fs::write(root.join("direct/main.gd"), direct).unwrap();
        put(root, "both", "");
        let both = format!("{ASKS}\nfunc other():\n\tif Net.is_client():\n\t\treturn\n");
        fs::write(root.join("both/main.gd"), both).unwrap();
        fs::write(root.join("silent/main.gd"), "extends Node\n").unwrap();
        asking(&t.path().join("mods_disabled"), "off", "");
        prepare(&g).unwrap();
        let all = listed(&g);
        assert_eq!(all.as_object().unwrap().len(), 9);
        let is = |id: &str| (all[id]["kind"].as_str().unwrap(), all[id]["asks"] != 0);
        assert_eq!([is("older"), is("looks")], [("", true), ("visual", true)]);
        assert_eq!([is("hosted"), is("silent")], [("host", true), ("", false)]);
        for id in ["refuses", "odd", "zombie_defilade"] {
            assert_eq!(is(id).0, "never");
        }
        assert_eq!(all["hosted"]["print"].as_str().unwrap().len(), PRINT);
        // A guess is only made where the author said nothing.
        assert!(["host", "everyone", ""].contains(&all["older"]["hint"].as_str().unwrap()));
        assert_eq!([&all["hosted"]["hint"], &all["refuses"]["hint"]], ["", ""]);
        assert_eq!(all["direct"]["reached"], false);
        assert_eq!(all["older"]["reached"], true);
        assert_eq!(before("older"), ASKS.as_bytes(), "no mod's file changes");

        let found = online::all(&g);
        let outlook_of = |id: &str| {
            let (m, record) = found.iter().find(|(m, _)| m.id == id).unwrap();
            outlook(&g, m, record)
        };
        assert_eq!(outlook_of("older"), Outlook::Runs);
        assert_eq!(outlook_of("direct"), Outlook::OutOfReach);
        assert_eq!(outlook_of("both"), Outlook::Partly);
        for id in ["refuses", "odd", "zombie_defilade"] {
            assert_eq!(outlook_of(id), Outlook::LeftAlone);
        }

        // The helper itself never shows, and goes again without a trace.
        assert!(mods::list(&g).iter().all(|m| m.id != FOLDER));
        fs::write(folder(&g).unwrap().join("state-12.json"), "{}").unwrap();
        clean(&g);
        assert!(!folder(&g).unwrap().exists());
    }

    #[test]
    fn only_the_part_that_holds_back_is_asked_about() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        for (id, label) in [("box", "visual"), ("closed", "never")] {
            asking(root, id, label);
            let file = root.join(id).join("mod.json");
            let mut manifest = read_json(&file).unwrap();
            manifest[HAS_PARTS] = json!({
                "eye": {"name": "The eye", "kind": "host", "more": "x"},
                "odd": {"name": "Odd", "kind": "sometimes"},
                "../up": {"name": "Up", "kind": "host"},
                "nameless": {"kind": "host"},
            });
            write_json(&file, &manifest, "x").unwrap();
        }
        prepare(&g).unwrap();
        let all = listed(&g);
        assert_eq!(
            all["box"]["parts"],
            json!({"eye": {"name": "The eye", "kind": "host"}})
        );
        assert_eq!(
            all["box"]["asks"], 0,
            "the rest of the mod runs online anyway"
        );
        assert!(all["closed"]["parts"].is_null());
        assert_eq!(all["closed"]["asks"], 1);
    }

    #[test]
    fn a_mod_loaded_later_is_added() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        asking(&g.mod_roots[0], "late", "");
        let key = || Key::of(&mods::list(&g)[0]);
        fs::create_dir_all(g.mod_roots[0].join("DefiladeSE")).unwrap();
        // A game without the helper.
        assert!(look(&g, &key()).is_none());
        add(&g, None).unwrap();
        assert!(!folder(&g).unwrap().exists());
        mods::set_enabled(&g, 0, "late", true, false).unwrap();
        prepare(&g).unwrap();
        assert_eq!(listed(&g), json!({}));
        let seen = look(&g, &key());
        mods::set_enabled(&g, 0, "late", false, true).unwrap();
        // As it starts it writes a script of its own, which is no other version.
        let made = g.mod_roots[0].join("late/made.gd");
        fs::write(made, "extends Node\n# 4711\n").unwrap();
        add(&g, seen.clone()).unwrap();
        assert_eq!(listed(&g)["late"]["name"], "late");
        refresh(&g).unwrap();
        let print = |v: &Value| v["late"]["print"].clone();
        assert_eq!(print(&listed(&g)), seen.unwrap().1["print"]);

        // Nor is it one at the next start, or when it is loaded again.
        let first = print(&listed(&g));
        clean(&g);
        prepare(&g).unwrap();
        assert_eq!(print(&listed(&g)), first);
        assert!(listed(&g)["late"]["clashes"].is_array());
        mods::set_enabled(&g, 0, "late", true, false).unwrap();
        assert_eq!(look(&g, &key()).unwrap().1["print"], first);
        // An update is.
        let script = g.mod_roots[0].with_file_name("mods_disabled/late/main.gd");
        fs::write(script, format!("{ASKS}# newer\n")).unwrap();
        assert_ne!(look(&g, &key()).unwrap().1["print"], first);

        // After an update that is undone, the old one is still the same.
        let script = g.mod_roots[0].join("late/main.gd");
        mods::set_enabled(&g, 0, "late", false, true).unwrap();
        clean(&g);
        prepare(&g).unwrap();
        assert_ne!(print(&listed(&g)), first);
        fs::write(script, ASKS).unwrap();
        for _ in 0..2 {
            clean(&g);
            prepare(&g).unwrap();
            assert_eq!(print(&listed(&g)), first);
        }
        mods::set_enabled(&g, 0, "late", true, false).unwrap();

        // Mods can write to that file.
        let file = extender::folder(&g).unwrap().join(EARLIER);
        for bad in [
            "{",
            "[]",
            r#"{"mods": {"late": 5}}"#,
            r#"{"mods": {"late": {"replaced": 5}}}"#,
        ] {
            fs::write(&file, bad).unwrap();
            prepare(&g).unwrap();
            assert!(look(&g, &key()).unwrap().1["print"].is_string());
        }
    }

    /// Such as one from the manager in the game's folder and an older one by hand in the user's.
    #[test]
    fn of_two_copies_the_one_that_runs_counts() {
        let t = tempfile::tempdir().unwrap();
        let mut g = game(t.path());
        let other = t.path().join("user/mods");
        fs::create_dir_all(&other).unwrap();
        g.mod_roots.push(other);
        for root in &g.mod_roots {
            asking(root, "twice", "");
        }
        asking(&g.mod_roots[1], "early", "");
        fs::write(
            g.mod_roots[1].join("twice/main.gd"),
            format!("{ASKS}# old\n"),
        )
        .unwrap();
        prepare(&g).unwrap();
        let runs = online::look(&g.mod_roots[0].join("twice")).print;
        assert_eq!(listed(&g)["twice"]["print"], runs[..PRINT]);
        let order: Vec<_> = listed(&g).as_object().unwrap().keys().cloned().collect();
        assert_eq!(order, ["early", "twice"]);
    }

    #[test]
    fn names_the_mods_whose_order_matters() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let sets = |id: &str, what: &str, value: u8| {
            put(&g.mod_roots[0], id, "");
            let text = format!(
                "extends Node\nfunc _process(_d):\n\tfor v in _api.get_vehicles():\n\t\tv.set(\"{what}\", {value})\n"
            );
            fs::write(g.mod_roots[0].join(id).join("main.gd"), text).unwrap();
        };
        sets("a", "burn", 1);
        sets("b", "burn", 2);
        sets("c", "hp", 3);
        prepare(&g).unwrap();
        let clashes = |id: &str| listed(&g)[id]["clashes"].clone();
        assert_eq!(clashes("a"), json!(["b"]));
        assert_eq!(clashes("b"), json!(["a"]));
        assert_eq!(clashes("c"), json!([]));
        // Taking one out leaves the others in their order.
        remove(&g, "a", false).unwrap();
        let order: Vec<_> = listed(&g).as_object().unwrap().keys().cloned().collect();
        assert!(order.ends_with(&["b".into(), "c".into()]), "{order:?}");
    }

    #[test]
    fn the_list_follows_the_folder_during_a_game() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        refresh(&g).unwrap();
        assert!(!folder(&g).unwrap().exists());
        let root = &g.mod_roots[0];
        for id in ["tanks", "rain"] {
            asking(root, id, "");
        }
        // It can be switched on under F9 at any time, so it is known from the start.
        let config = g.loader_config.clone().unwrap();
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(&config, "{\"disabled_mods\": [\"rain\"]}").unwrap();
        prepare(&g).unwrap();
        let first = listed(&g);
        assert!(first["tanks"].is_object() && first["rain"].is_object());

        let made = || {
            fs::metadata(folder(&g).unwrap().join(LIST))
                .unwrap()
                .modified()
        };
        let before = made().unwrap();
        refresh(&g).unwrap();
        assert_eq!(
            made().unwrap(),
            before,
            "nothing is written without a reason"
        );

        // By hand, without the manager.
        asking(root, "byhand", "visual");
        let script = root.join("tanks/main.gd");
        fs::write(&script, format!("{ASKS}# newer\n")).unwrap();
        refresh(&g).unwrap();
        let now = listed(&g);
        assert_eq!(now["byhand"]["kind"], "visual");
        for what in ["print", "scripts"] {
            assert_ne!(now["tanks"][what], first["tanks"][what]);
        }
        assert_eq!(now["rain"], first["rain"]);

        // What it writes itself while it runs is different on every PC.
        fs::write(root.join("rain/made.gd"), "extends Node\n# 4711\n").unwrap();
        refresh(&g).unwrap();
        assert_eq!(listed(&g)["rain"], first["rain"]);
        // But an update can also be only a new pack.
        fs::write(root.join("rain/rain.pck"), "GDPC").unwrap();
        refresh(&g).unwrap();
        assert_ne!(listed(&g)["rain"]["print"], first["rain"]["print"]);

        // Taken out, but something of it is still in the game.
        fs::remove_dir_all(root.join("byhand")).unwrap();
        remove(&g, "byhand", true).unwrap();
        refresh(&g).unwrap();
        assert_eq!(listed(&g)["byhand"]["left"], true);
        remove(&g, "byhand", false).unwrap();
        assert!(listed(&g)["byhand"].is_null());
    }

    #[test]
    fn someone_elses_folder_with_this_name_is_kept() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        prepare(&g).unwrap();
        fs::write(folder(&g).unwrap().join("more.gd"), "extends Node").unwrap();
        clean(&g);
        assert!(folder(&g).unwrap().is_dir());
        assert_eq!(mods::list(&g).len(), 1);
        prepare(&g).unwrap();
        assert!(t.path().join("mods_removed").is_dir() && mods::list(&g).is_empty());
    }
}
