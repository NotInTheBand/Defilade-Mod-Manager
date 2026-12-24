//! Developer mode: tools for people who make mods.
//!
//! The released game says little about what goes wrong in a script. A small helper mod of
//! ours writes down everything mods log while the game runs, with the script and line it
//! came from, and reloads mods when asked. It is only in the mods folder while developer
//! mode is on, and `mods::list` leaves it out.

use crate::{
    check::{self, Finding, Trusted},
    ctx,
    game::Game,
    install,
    leftovers::Helper,
    mods::{self, is_plain_name, read_json, Manifest, Mod},
    text::{json_from_godot, without_user_name},
    unpack::{holds, is_safe_name},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Also its id. `install` refuses a mod that calls itself this.
pub(crate) const FOLDER: &str = "dmm_developer";
const HELPER: &str = include_str!("../developer/helper.gd");
/// What finds hidden mistakes, in the helper's folder too.
const PARTS: [(&str, &str); 2] = [
    ("watch.gd", include_str!("../developer/watch.gd")),
    ("builtins.json", include_str!("../developer/builtins.json")),
];
const TEMPLATE: &str = include_str!("../developer/template.gd");
const REQUEST: &str = "request.json";
/// How much of a log is handed over at a time.
const MAX_READ: u64 = 512 * 1024;
/// What the helper keeps to as well.
const MAX_TEXT: usize = 4000;
const MAX_NAME: usize = 500;
const MAX_TRACE: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub on: bool,
    /// Reload mods in the running game when one of `mods` changes.
    pub reload: bool,
    /// Load `mods` with checks for what the released game passes over without a word.
    pub find_mistakes: bool,
    /// Ids of the mods the person is working on.
    pub mods: Vec<String>,
    /// The person's own Godot, for checking scripts.
    pub godot: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            on: false,
            reload: true,
            find_mistakes: false,
            mods: vec![],
            godot: None,
        }
    }
}

impl Config {
    /// These are only preferences, so a damaged file counts as none.
    pub fn read(file: &Path) -> Config {
        let bytes = fs::read(file).unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        let what = "Could not save the developer settings";
        if let Some(dir) = file.parent() {
            ctx(fs::create_dir_all(dir), what)?;
        }
        write_json(file, &json!(self), what)
    }

    pub fn work_on(&mut self, id: &str, on: bool) {
        self.mods.retain(|m| m != id);
        if on {
            self.mods.push(id.into());
        }
    }
}

// ---- The helper ----

fn folder(game: &Game) -> Option<PathBuf> {
    Some(game.mod_roots.first()?.join(FOLDER))
}

fn manifest() -> serde_json::Value {
    json!({
        "id": FOLDER,
        "name": "Developer mode",
        "version": "1",
        "author": "Defilade Mod Management",
        "description": "Writes a log for Defilade Mod Management. Turn off developer mode there to remove it.",
        // First, so it also hears about mods that fail to load.
        "priority": -1_000_000,
        "entry": "main.gd",
        (mods::BATTLE_PROCESS): "works",
    })
}

pub(crate) fn helper() -> Helper {
    Helper {
        folder: FOLDER,
        manifest: manifest(),
        scripts: PARTS.into_iter().chain([("main.gd", HELPER)]).collect(),
        data: |name| name == REQUEST || is_log(name),
    }
}

fn is_log(name: &str) -> bool {
    name.strip_prefix("log-")
        .and_then(|n| n.strip_suffix(".jsonl"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// True only for a folder with nothing in it but exactly our files. Anything else stays
/// visible.
pub(crate) fn is_ours(dir: &Path) -> bool {
    looks_like_ours(dir) && fs::read_to_string(dir.join("main.gd")).is_ok_and(|s| s == HELPER)
}

/// Also true for the helper of another version of the app, or a mod that poses as it.
fn looks_like_ours(dir: &Path) -> bool {
    let known = |e: fs::DirEntry| {
        let name = e.file_name().to_string_lossy().into_owned();
        ["mod.json", "main.gd", REQUEST, "request.json.tmp"].contains(&name.as_str())
            || PARTS.iter().any(|(part, _)| *part == name)
            || is_log(&name)
    };
    dir.file_name().is_some_and(|n| n == FOLDER)
        && fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(known)))
        && read_json(&dir.join("mod.json"))
            .is_ok_and(|m| crate::leftovers::same_manifest(&m, &manifest()))
}

/// Takes the helper out of the mods folder.
pub fn clean(game: &Game) -> Result<()> {
    match folder(game) {
        Some(dir) if is_ours(&dir) => ctx(
            fs::remove_dir_all(dir),
            "Could not remove the developer helper",
        ),
        Some(dir) if looks_like_ours(&dir) => mods::retire(&game.mod_roots[0], &dir).map(|_| ()),
        _ => Ok(()),
    }
}

/// Puts the helper in place for the next game, with an empty log.
pub fn prepare(game: &Game, config: &Config) -> Result<()> {
    if !config.on {
        return clean(game);
    }
    let what = "Could not set up the developer log";
    let dir = folder(game).ok_or("No mod folder found")?;
    if dir.exists() {
        match is_ours(&dir) {
            true => ctx(fs::remove_dir_all(&dir), what)?,
            // From another version of the app, or not ours at all. Either way it is kept.
            false => mods::retire(&game.mod_roots[0], &dir).map(|_| ())?,
        }
    }
    ctx(fs::create_dir_all(&dir), what)?;
    // Without a mod.json the folder does nothing yet.
    for (name, text) in PARTS.into_iter().chain([("main.gd", HELPER)]) {
        ctx(fs::write(dir.join(name), text), what)?;
    }
    write_json(&dir.join("mod.json"), &manifest(), what)?;
    // It can be switched off in the F9 menu like any mod, but here it was just asked for.
    mods::switch_on_in_game(game, FOLDER)?;
    request(game, config, false)
}

/// Tells the helper in the running game what to do. `now` asks for a reload.
pub fn request(game: &Game, config: &Config, now: bool) -> Result<()> {
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        return match now {
            true => Err("The game that is running was started without developer mode".into()),
            false => Ok(()),
        };
    };
    let file = dir.join(REQUEST);
    let last = read_json(&file).ok().and_then(|r| r["reload"].as_u64());
    let request = json!({
        "reload": last.unwrap_or(0) + u64::from(now),
        "auto": config.reload,
        "watch": config.mods,
        "find_mistakes": config.find_mistakes,
    });
    write_json(&file, &request, "Could not reach the developer helper")
}

/// The folder names of the mods being worked on, as the helper in the game was told. Their
/// files change while the game runs.
pub(crate) fn working_on(game: &Game) -> Vec<String> {
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        return vec![];
    };
    let request = read_json(&dir.join(REQUEST)).unwrap_or_default();
    let ids = request["watch"].as_array();
    let ids: Vec<_> = ids.into_iter().flatten().flat_map(|v| v.as_str()).collect();
    let mods = mods::list(game).into_iter();
    mods.filter(|m| ids.contains(&m.id.as_str()))
        .map(|m| m.entry)
        .collect()
}

// ---- The log ----

/// A script and line. `file` is within the mod, or starts with `res://` for the game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Frame {
    #[serde(rename = "mod")]
    pub id: String,
    pub file: String,
    pub line: i64,
    pub function: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub time: String,
    /// `info`, `warn` or `error`.
    pub level: String,
    /// Id of the mod it came from. Empty for the game itself.
    #[serde(rename = "mod")]
    pub id: String,
    pub text: String,
    pub file: String,
    pub line: i64,
    pub trace: Vec<Frame>,
    /// How often the same thing was left out just before.
    pub skipped: u64,
    /// From a battle that runs in a process of its own.
    pub battle: bool,
}

/// How far each file has been read.
pub type Position = BTreeMap<String, u64>;

#[derive(Debug, Default, Serialize)]
pub struct Log {
    pub entries: Vec<Entry>,
    pub position: Position,
    /// What was read before belongs to an earlier game.
    pub fresh: bool,
    /// There is more to read right away.
    pub more: bool,
}

/// What was written since `position`.
pub fn log(game: &Game, position: &Position) -> Log {
    let mut log = Log::default();
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        // Developer mode was turned off, so there is nothing to compare with.
        log.position = position.clone();
        return log;
    };
    let mut files: Vec<(String, u64)> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.metadata().ok().filter(|m| m.is_file())?;
            Some((e.file_name().into_string().ok()?, file.len()))
        })
        .filter(|(name, _)| is_log(name))
        .collect();
    files.sort();
    let still_there =
        |(name, at): (&String, &u64)| files.iter().any(|(n, len)| n == name && len >= at);
    log.fresh = !position.iter().all(still_there);
    for (name, _) in files {
        let from = match log.fresh {
            true => 0,
            false => position.get(&name).copied().unwrap_or(0),
        };
        let mut bytes = Vec::new();
        let read = fs::File::open(dir.join(&name)).and_then(|mut f| {
            f.seek(SeekFrom::Start(from))?;
            f.take(MAX_READ).read_to_end(&mut bytes)
        });
        // The last line may still be being written.
        let full = bytes.len() as u64 == MAX_READ;
        let whole = match bytes.iter().rposition(|b| *b == b'\n') {
            Some(i) => i + 1,
            // The helper writes no line this long. Waiting for its end would hold up the rest.
            None if full => bytes.len(),
            None => 0,
        };
        if read.is_ok() {
            log.more |= full;
            let text = json_from_godot(&bytes[..whole]);
            let entries = text.lines().filter_map(|l| serde_json::from_str(l).ok());
            log.entries.extend(entries.map(tidy));
        }
        log.position.insert(name, from + whole as u64);
    }
    log
}

/// Any mod can write to the log, so nothing in it is taken as it is. It is also for passing
/// on, and the name of the home folder is often the person's own.
fn tidy(mut entry: Entry) -> Entry {
    let short = |text: &str, longest: usize| -> String {
        let text: String = text.chars().take(longest).collect();
        without_user_name(&text)
    };
    if !["info", "warn", "error"].contains(&entry.level.as_str()) {
        entry.level = "info".into();
    }
    entry.time = short(&entry.time, 20);
    entry.id = entry.id.chars().take(MAX_NAME).collect();
    entry.text = short(&entry.text, MAX_TEXT);
    entry.file = short(&entry.file, MAX_NAME);
    entry.trace.truncate(MAX_TRACE);
    for f in &mut entry.trace {
        f.id = f.id.chars().take(MAX_NAME).collect();
        f.file = short(&f.file, MAX_NAME);
        f.function = short(&f.function, MAX_NAME);
    }
    entry
}

// ---- Mods being worked on ----

/// Lowercase letters, digits and `_`, as DefiladeSE's guide asks.
fn id_from(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars() {
        match c.to_ascii_lowercase() {
            c @ ('a'..='z' | '0'..='9') => id.push(c),
            '\'' | '’' => {}
            _ if !id.ends_with('_') => id.push('_'),
            _ => {}
        }
    }
    let id = id.trim_matches('_');
    // Also keeps clear of names Windows has other uses for, such as "con".
    let taken = ["con", "nul", "aux", "prn"].contains(&id)
        || id.len() == 4 && (id.starts_with("com") || id.starts_with("lpt"));
    match taken || id.starts_with(|c: char| c.is_ascii_digit()) {
        true => format!("mod_{id}"),
        false => id.into(),
    }
}

/// Where a new mod can go, if nothing has that id yet.
fn free_place(game: &Game, id: &str) -> Result<PathBuf> {
    let root = game.mod_roots.first().ok_or("No mod folder found")?;
    if !install::is_usable(id) {
        return Err(format!("A mod can't use the id \"{id}\""));
    }
    let place = root.join(id);
    let taken = |m: &Mod| m.id.eq_ignore_ascii_case(id) || m.entry.eq_ignore_ascii_case(id);
    if let Some(m) = mods::list(game).iter().find(|m| taken(m)) {
        return Err(format!(
            "You already have a mod with the id \"{id}\": {}",
            m.name
        ));
    }
    if fs::symlink_metadata(&place).is_ok() {
        return Err(format!("{} already exists", place.display()));
    }
    ctx(fs::create_dir_all(root), "Could not create the mods folder")?;
    Ok(place)
}

/// Makes a small working mod to start from. Returns its id.
pub fn new_mod(game: &Game, name: &str, author: &str) -> Result<String> {
    let name = name.trim();
    let id = id_from(name);
    if id.is_empty() {
        return Err("Give the mod a name with some letters from A to Z in it".into());
    }
    let dir = free_place(game, &id)?;
    let manifest = json!({
        "id": id,
        "name": name,
        "version": "0.1.0",
        "author": author.trim(),
        "description": "",
        "priority": 100,
        "depends": [],
        "entry": "main.gd",
    });
    let what = "Could not create the mod";
    ctx(fs::create_dir(&dir), what)?;
    let made = write_json(&dir.join("mod.json"), &manifest, what)
        .and_then(|()| ctx(fs::write(dir.join("main.gd"), TEMPLATE), what));
    made.map(|()| id)
}

/// A mod's own folder that could be linked.
#[derive(Debug, Serialize)]
pub struct Linkable {
    pub path: PathBuf,
    pub id: String,
    pub name: String,
    /// What it can do beyond the game.
    pub findings: Vec<Finding>,
}

/// Looks at a folder before it is linked. Changes nothing.
pub fn look(game: &Game, dir: &Path) -> Result<Linkable> {
    let path = plain(&ctx(dir.canonicalize(), "Could not open that folder")?);
    if !path.join("mod.json").is_file() {
        return Err(
            "There is no mod.json in that folder. Choose the folder of the mod itself.".into(),
        );
    }
    let Manifest { mut id, name, .. } = Manifest::read(&path)?;
    if id.is_empty() {
        id = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into();
    }
    if !is_plain_name(&id) || !is_safe_name(&id) {
        return Err(format!("mod.json has an unusable id: \"{id}\""));
    }
    let places = game.mod_roots.iter().filter_map(|r| r.canonicalize().ok());
    for root in places.map(|r| plain(&r)) {
        if path.starts_with(&root) || root.starts_with(&path) {
            return Err("That folder is already part of the game's mods folder".into());
        }
    }
    free_place(game, &id)?;
    Ok(Linkable {
        findings: check::folder(&path),
        name: if name.is_empty() { id.clone() } else { name },
        path,
        id,
    })
}

/// Lets the game load a mod from the folder it is made in, through a link in the mods
/// folder. `trusted` is what the person has approved, because the folder may well hold
/// someone else's mod. Returns its id.
pub fn link(game: &Game, dir: &Path, trusted: &Trusted) -> Result<String> {
    let found = look(game, dir)?;
    install::refuse_unless(trusted, &found.id, &found.name, &found.findings)?;
    let place = free_place(game, &found.id)?;
    ctx(make_link(&found.path, &place), "Could not link that folder")?;
    Ok(found.id)
}

/// Windows writes a full path in a form (`\\?\C:\…`) that other programs don't expect.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.into(),
        _ => path.into(),
    }
}

#[cfg(unix)]
fn make_link(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

/// A junction, because Windows only lets administrators make symbolic links.
#[cfg(windows)]
fn make_link(to: &Path, at: &Path) -> std::io::Result<()> {
    junction::create(to, at)
}

/// The folder a linked mod is really in.
pub fn linked_to(dir: &Path) -> Option<PathBuf> {
    fs::read_link(dir).ok().map(|p| plain(&p))
}

/// A file of a mod named in the log or a check, to open it. The log can hold anything, so
/// this only finds scripts and data that are really inside the mod.
pub fn file_of(game: &Game, id: &str, file: &str) -> Result<PathBuf> {
    let missing = || format!("Can't find {file}");
    let all = mods::list(game);
    let of_mod = |m: &&Mod| m.id == id && m.active_folder;
    let m = all.iter().find(of_mod).or(all.iter().find(|m| m.id == id));
    let dir = mods::path_of(game, m.ok_or_else(missing)?);
    let dir = dir.canonicalize().map_err(|_| missing())?;
    if !holds(&dir, file) {
        return Err(missing());
    }
    let path = dir.join(file).canonicalize().map_err(|_| missing())?;
    let kind = path.extension().unwrap_or_default().to_ascii_lowercase();
    if !path.starts_with(&dir) || !path.is_file() || (kind != "gd" && kind != "json") {
        return Err(missing());
    }
    Ok(plain(&path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};

    fn on() -> Config {
        Config {
            on: true,
            mods: vec!["mine".into()],
            ..Config::default()
        }
    }

    #[test]
    fn the_helper_is_hidden_and_comes_and_goes() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = folder(&g).unwrap();
        prepare(&g, &on()).unwrap();
        assert!(dir.join("main.gd").is_file() && mods::list(&g).is_empty());
        let asked = || read_json(&dir.join(REQUEST)).unwrap();
        assert_eq!(asked()["reload"], 0);
        request(&g, &on(), true).unwrap();
        request(&g, &on(), false).unwrap();
        assert_eq!(
            asked(),
            json!({"reload": 1, "auto": true, "watch": ["mine"], "find_mistakes": false})
        );

        prepare(&g, &Config::default()).unwrap();
        assert!(!dir.exists());
        assert!(request(&g, &on(), true).is_err());
        request(&g, &on(), false).unwrap();

        // Another script in the same clothes isn't hidden, and Play takes it out.
        prepare(&g, &on()).unwrap();
        fs::write(dir.join("main.gd"), "extends Node").unwrap();
        assert_eq!(mods::list(&g).len(), 1);
        prepare(&g, &Config::default()).unwrap();
        assert!(!dir.exists());
        fs::remove_dir_all(t.path().join("mods_removed")).unwrap();

        // Someone else's mod with this name is never hidden or deleted.
        add(&g.mod_roots[0], FOLDER, "");
        assert_eq!(mods::list(&g).len(), 1);
        clean(&g).unwrap();
        assert!(dir.exists());
        prepare(&g, &on()).unwrap();
        assert!(mods::list(&g).is_empty());
        let kept = fs::read_dir(t.path().join("mods_removed")).unwrap();
        assert_eq!(kept.count(), 1);
    }

    #[test]
    fn reads_the_log_bit_by_bit() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        prepare(&g, &on()).unwrap();
        let file = folder(&g).unwrap().join("log-12.jsonl");
        let home = std::env::home_dir().unwrap();
        let one = json!({"level": "error", "mod": "mine", "file": "main.gd", "line": 3,
            "text": format!("in {}/x", home.display()), "trace": [{"mod": "mine"}]});
        fs::write(&file, format!("{one}\nnot json\n{{\"te")).unwrap();
        let first = log(&g, &Position::new());
        assert_eq!(first.entries.len(), 1);
        let e = &first.entries[0];
        assert_eq!((e.text.as_str(), e.line, e.trace.len()), ("in ~/x", 3, 1));
        assert!(!first.fresh && !first.more);

        fs::write(&file, format!("{one}\nnot json\n{{\"text\":\"b\"}}\n")).unwrap();
        let second = log(&g, &first.position);
        assert_eq!(second.entries.len(), 1);
        assert_eq!(second.entries[0].text, "b");

        // The next game starts a new log.
        prepare(&g, &on()).unwrap();
        // Godot leaves control characters as they are, such as those for coloured text.
        let coloured = "{\"text\":\"c\u{1b}[0m\"}\n";
        fs::write(file.with_file_name("log-13.jsonl"), coloured).unwrap();
        let third = log(&g, &second.position);
        assert!(third.fresh && third.entries[0].text == "c\u{1b}[0m");
    }

    #[test]
    fn a_hostile_log_neither_blocks_nor_gives_away_the_user_name() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        prepare(&g, &on()).unwrap();
        let file = folder(&g).unwrap().join("log-1.jsonl");
        let frame = json!({"mod": "x", "file": "C:/Users/Ann/x.gd", "function": "/home/Ann/f"});
        let entry = json!({"level": "menu", "text": r#"{"dir":"C:\\Users\\Ann\\x"}"#,
            "file": "Z:\\home\\Ann\\x.gd", "trace": vec![frame; 900]});
        let long = "x".repeat(MAX_READ as usize + 10);
        fs::write(&file, format!("{long}\n{entry}\n{{\"text\":\"last\"}}\n")).unwrap();
        let (mut entries, mut position) = (vec![], Position::new());
        for _ in 0..9 {
            let next = log(&g, &position);
            entries.extend(next.entries);
            position = next.position;
        }
        assert_eq!(entries.last().unwrap().text, "last");
        assert_eq!(
            (entries[0].level.as_str(), entries[0].trace.len()),
            ("info", MAX_TRACE)
        );
        assert!(!format!("{entries:?}").contains("Ann"));
    }

    #[test]
    fn makes_a_mod_to_start_from() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        assert_eq!(
            new_mod(&g, " Tobin's Night-Fight! ", "Me").unwrap(),
            "tobins_night_fight"
        );
        let m = &mods::list(&g)[0];
        assert!(m.enabled && m.problem.is_none());
        assert_eq!(
            (m.name.as_str(), m.author.as_str()),
            ("Tobin's Night-Fight!", "Me")
        );
        assert!(new_mod(&g, "tobins night fight", "")
            .unwrap_err()
            .contains("already"));
        assert!(new_mod(&g, "…", "").is_err());
        assert_eq!(
            (id_from("con"), id_from("40k")),
            ("mod_con".into(), "mod_40k".into())
        );
    }

    #[test]
    fn links_a_folder_and_leaves_it_alone() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let none = Trusted::default();
        let own = t.path().join("work");
        add(&own, "mine", "");
        fs::write(own.join("mine/main.gd"), "extends Node").unwrap();
        assert!(link(&g, &own, &none).unwrap_err().contains("mod.json"));
        assert_eq!(link(&g, &own.join("mine"), &none).unwrap(), "mine");
        let m = mods::list(&g).remove(0);
        assert!(m.enabled);
        let to = linked_to(&mods::path_of(&g, &m)).unwrap();
        assert_eq!(to, plain(&own.join("mine").canonicalize().unwrap()));
        assert!(link(&g, &own.join("mine"), &none)
            .unwrap_err()
            .contains("already"));
        assert!(link(&g, &g.mod_roots[0].join("mine"), &none).is_err());

        // Changes show through, and turning it off and removing it only move the link.
        fs::write(own.join("mine/other.gd"), "").unwrap();
        assert!(file_of(&g, "mine", "other.gd").is_ok());
        mods::set_enabled(&g, 0, "mine", true, false).unwrap();
        mods::set_enabled(&g, 0, "mine", false, true).unwrap();
        mods::remove(&g, 0, "mine", true).unwrap();
        assert!(mods::list(&g).is_empty());
        assert!(own.join("mine/main.gd").is_file());
    }

    #[test]
    fn new_mods_stay_clear_of_our_own_folders() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for name in [
            "DefiladeSE",
            "DMM keys",
            "dmm developer",
            "DMM live",
            "dmm closing",
        ] {
            assert!(new_mod(&g, name, "").is_err(), "{name}");
        }
    }

    #[test]
    fn links_nothing_the_person_was_not_told_about() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        add(t.path(), "net", "");
        let own = t.path().join("net");
        fs::write(own.join("main.gd"), "var h = HTTPRequest.new()").unwrap();
        let mut trusted = Trusted::default();
        assert!(link(&g, &own, &trusted).unwrap_err().contains("main.gd"));
        assert!(mods::list(&g).is_empty());
        trusted.trust("net", &look(&g, &own).unwrap().findings);
        assert_eq!(link(&g, &own, &trusted).unwrap(), "net");
        // The check of installed mods sees through the link.
        assert_eq!(check::folder(&g.mod_roots[0].join("net")).len(), 1);
    }

    #[test]
    fn opens_only_files_of_the_mod() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "mine", "");
        add(&g.mod_roots[0], "other", "");
        fs::write(g.mod_roots[0].join("mine/run.exe"), "").unwrap();
        assert!(file_of(&g, "mine", "mod.json").is_ok());
        for bad in [
            "../other/mod.json",
            "run.exe",
            "",
            "nope.gd",
            "//server/x.gd",
            r"\\server\x.gd",
        ] {
            assert!(file_of(&g, "mine", bad).is_err(), "{bad}");
        }
        assert!(file_of(&g, "none", "mod.json").is_err());
    }
}
