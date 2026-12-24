//! The names mods can use in the game, and what an update of Defilade did to them.
//!
//! After each update, `prepare` puts a small helper mod of ours in the mods folder for one
//! game. It writes down the functions, variables, signals and constants of the game's
//! scripts, as Godot tells any mod about them. `collect` moves that list out of the mods
//! folder, compares it with the one from before the update and takes the helper away.
//! The lists stay on this computer: they come from the person's own game.
//!
//! What a mod uses is guessed from the words in its scripts. A mod can mention a name for
//! another reason or build names while it runs, so this is a hint either way. Never tell
//! people that a mod still works because nothing was found.

use crate::{
    ctx, extender,
    game::Game,
    leftovers::Helper,
    mods::{self, read_json},
    order::Key,
    report, settings,
    text::json_from_godot,
    write_json, Result,
};
use regex::Regex;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Also its id. `install` refuses a mod that calls itself this.
pub(crate) const FOLDER: &str = "dmm_names";
const SCRIPT: &str = include_str!("../names/main.gd");
/// What the helper writes, and what the guard adds once the game has closed.
const LIST: &str = "names.json";
const DONE: &str = "done.json";
/// In the app's own folder.
const LATEST: &str = "latest.json";
const CHANGES: &str = "changes.json";
/// The list was about 7 MB in v0.1.261.
const MAX_LIST: u64 = 64 << 20;
/// How many updates are remembered. A mod can stay broken through a small one that follows.
const MAX_UPDATES: usize = 3;
/// A name in more scripts than this says little about which one a mod means.
const RARE: usize = 2;
const MAX_FOUND: usize = 300;
/// DefiladeSE hands this one to mods, so they use it without naming it.
const MAIN: &str = "res://scripts/core/game.gd";

// ---- What the helper writes ----

#[derive(Deserialize)]
struct Raw {
    format: u32,
    scripts: BTreeMap<String, RawScript>,
    not_loaded: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawScript {
    class: String,
    extends: String,
    methods: Vec<RawCall>,
    vars: Vec<RawVar>,
    statics: Vec<RawVar>,
    signals: Vec<RawCall>,
    constants: serde_json::Map<String, Value>,
    classes: BTreeMap<String, RawScript>,
}

#[derive(Deserialize)]
struct RawCall {
    name: String,
    args: Vec<RawVar>,
    #[serde(default)]
    returns: String,
    #[serde(default, rename = "static")]
    is_static: bool,
}

#[derive(Deserialize)]
struct RawVar {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    /// `Some(Null)` is a default of null.
    #[serde(default, deserialize_with = "present")]
    default: Option<Value>,
}

fn present<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

// ---- What is kept ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Function,
    Variable,
    Signal,
    Constant,
    Class,
    Script,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Name {
    kind: Kind,
    /// As it would look in a script.
    text: String,
    /// What a caller depends on: the types of the arguments and of the answer, or of the
    /// value. Empty where the script doesn't say.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    types: Vec<String>,
    /// How many arguments can't be left out.
    #[serde(default, skip_serializing_if = "is_zero")]
    needed: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    returns: String,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Script {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    class: String,
    extends: String,
    /// Those of an inner class are called `Class.name`.
    names: BTreeMap<String, Name>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct List {
    /// Steam's number for this version of the game.
    build: String,
    made: u64,
    scripts: BTreeMap<String, Script>,
    not_loaded: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Gone,
    Changed,
    New,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub what: What,
    pub script: String,
    /// Empty for the script itself.
    pub name: String,
    pub kind: Kind,
    pub before: String,
    pub after: String,
    /// Something that used the old one may stop working.
    pub breaks: bool,
    /// So unusual that a mod with this word most likely means this one.
    rare: bool,
    /// The script's class name, another way to refer to it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    class: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Update {
    build: String,
    /// When Steam installed it, in seconds since 1970.
    at: u64,
    changes: Vec<Change>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Updates {
    /// Newest first.
    updates: Vec<Update>,
    #[serde(default)]
    hidden: bool,
}

// ---- The helper ----

fn folder(game: &Game) -> Option<PathBuf> {
    Some(game.mod_roots.first()?.join(FOLDER))
}

fn manifest() -> Value {
    json!({
        "id": FOLDER,
        "name": "Update check",
        "version": "1",
        "author": "Defilade Mod Management",
        "description": "Writes down which names mods can use in this version of Defilade. Removed after one game.",
        // Before mods that put their own scripts in the place of the game's.
        "priority": -999_999,
        "entry": "main.gd",
        (mods::BATTLE_PROCESS): "works",
    })
}

pub(crate) fn helper() -> Helper {
    Helper {
        folder: FOLDER,
        manifest: manifest(),
        scripts: vec![("main.gd", SCRIPT)],
        data: |name| [LIST, "names.json.new", DONE].contains(&name),
    }
}

/// True only for exactly what we wrote. Anything else with this name has to stay visible.
pub(crate) fn is_ours(dir: &Path) -> bool {
    let known = |e: fs::DirEntry| {
        let name = e.file_name();
        let ours = ["mod.json", "main.gd", LIST, "names.json.new", DONE];
        ours.iter().any(|n| name == *n) || name == "done.json.tmp"
    };
    dir.file_name().is_some_and(|n| n == FOLDER)
        && fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(known)))
        && fs::read_to_string(dir.join("main.gd")).is_ok_and(|s| s == SCRIPT)
        && read_json(&dir.join("mod.json"))
            .is_ok_and(|m| crate::leftovers::same_manifest(&m, &manifest()))
}

fn clean(game: &Game) -> Result<()> {
    match folder(game) {
        Some(dir) if is_ours(&dir) => ctx(
            fs::remove_dir_all(dir),
            "Could not remove the helper that lists the game's names",
        ),
        _ => Ok(()),
    }
}

/// Puts the helper in place if this version of the game hasn't been written down yet.
/// `store` is the folder of the app where the lists are kept.
pub fn prepare(game: &Game, store: &Path) -> Result<()> {
    clean(game)?;
    let Some(build) = game.steam_build() else {
        return Ok(());
    };
    if extender::status(game) != extender::Status::Installed || latest_build(store) == Some(build) {
        return Ok(());
    }
    let what = "Could not prepare the list of the game's names";
    let dir = folder(game).ok_or("No mod folder found")?;
    if dir.exists() {
        // From another version of the app, or not ours at all. Either way it is kept.
        mods::retire(&game.mod_roots[0], &dir)?;
    }
    ctx(fs::create_dir_all(&dir), what)?;
    // Without a mod.json the folder does nothing yet.
    ctx(fs::write(dir.join("main.gd"), SCRIPT), what)?;
    write_json(&dir.join("mod.json"), &manifest(), what)?;
    mods::switch_on_in_game(game, FOLDER)
}

/// Notes which version of the game wrote the list. Steam can update the game before or after
/// it ran, so only the guard, which saw it start, knows.
pub(crate) fn played(game: &Game, build: Option<&str>) -> Result<()> {
    let Some(dir) = folder(game).filter(|d| is_ours(d) && d.join(LIST).is_file()) else {
        return Ok(());
    };
    match build {
        Some(build) => write_json(
            &dir.join(DONE),
            &json!({ "build": build }),
            "Could not save the list of the game's names",
        ),
        None => Ok(()),
    }
}

/// Takes the helper out again, after keeping what it wrote. Only while no game is running.
pub fn collect(game: &Game, store: &Path) -> Result<()> {
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        return Ok(());
    };
    let build = read_json(&dir.join(DONE)).ok();
    let build = build.and_then(|d| d["build"].as_str().map(String::from));
    let kept = match build {
        Some(build) => keep(game, store, &dir.join(LIST), build),
        // The game closed too early, or the guard was cut short. The next game tries again.
        None => Ok(()),
    };
    clean(game)?;
    kept
}

fn keep(game: &Game, store: &Path, list: &Path, build: String) -> Result<()> {
    let what = "Could not keep the list of the game's names";
    let raw: Raw = read(list)?;
    if raw.format != 1 || raw.scripts.is_empty() {
        return Err(format!("{what}: it is empty"));
    }
    let now = report::now();
    let new = List::from(raw, build, now);
    ctx(fs::create_dir_all(store), what)?;
    let old: Option<List> = read(&store.join(LATEST)).ok();
    if let Some(old) = old.filter(|o| o.build != new.build) {
        let mut updates = Updates::read(store);
        let at = game.steam_updated().map_or(now, |at| at.min(now));
        updates.add(&new, at, compare(&old, &new));
        write(&store.join(CHANGES), &updates, what)?;
    }
    // Last: if this fails, the same comparison is made after the next game.
    write(&store.join(LATEST), &new, what)
}

impl List {
    fn from(raw: Raw, build: String, made: u64) -> List {
        let scripts = raw.scripts.into_iter();
        List {
            build,
            made,
            scripts: scripts.map(|(path, s)| (path, tidy(s))).collect(),
            not_loaded: raw.not_loaded,
        }
    }
}

/// These files are larger than `mods::read_json` allows, and a mod could have changed them.
fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let mut bytes = Vec::new();
    let what = "Could not read the list of the game's names";
    let read = fs::File::open(path).and_then(|f| f.take(MAX_LIST + 1).read_to_end(&mut bytes));
    ctx(read, what)?;
    if bytes.len() as u64 > MAX_LIST {
        return Err(format!("{what}: it is too large"));
    }
    serde_json::from_str(&json_from_godot(&bytes)).map_err(|e| format!("{what}: {e}"))
}

/// Without spaces and line ends, unlike `write_json`: these are megabytes.
fn write(path: &Path, data: &impl Serialize, what: &str) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec(data).map_err(|e| e.to_string())?;
    ctx(
        fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, path)),
        what,
    )
}

fn latest_build(store: &Path) -> Option<String> {
    #[derive(Deserialize)]
    struct Head {
        build: String,
    }
    read::<Head>(&store.join(LATEST)).ok().map(|h| h.build)
}

fn tidy(raw: RawScript) -> Script {
    let mut names = BTreeMap::new();
    let (class, extends) = (raw.class.clone(), raw.extends.clone());
    add_names(raw, "", &mut names);
    Script {
        class,
        extends,
        names,
    }
}

fn add_names(raw: RawScript, at: &str, out: &mut BTreeMap<String, Name>) {
    let plain = |kind, text| Name {
        kind,
        text,
        types: vec![],
        needed: 0,
        returns: String::new(),
    };
    for (list, kind) in [(raw.methods, Kind::Function), (raw.signals, Kind::Signal)] {
        for call in list {
            out.insert(format!("{at}{}", call.name), call_of(call, kind));
        }
    }
    for (list, word) in [(raw.vars, "var"), (raw.statics, "static var")] {
        for var in list {
            let name = Name {
                types: vec![var.kind.clone()],
                ..plain(Kind::Variable, format!("{word} {}", typed(&var)))
            };
            out.insert(format!("{at}{}", var.name), name);
        }
    }
    for (name, value) in raw.constants {
        let kind = match &value {
            Value::Null => "",
            Value::Bool(_) => "bool",
            Value::Number(_) => "number",
            Value::String(_) => "text",
            Value::Array(_) => "list",
            Value::Object(_) => "dictionary",
        };
        let constant = Name {
            types: vec![kind.into()],
            ..plain(Kind::Constant, format!("const {name} = {value}"))
        };
        out.insert(format!("{at}{name}"), constant);
    }
    for (name, inner) in raw.classes {
        let class = plain(
            Kind::Class,
            format!("class {name} extends {}", inner.extends),
        );
        out.insert(format!("{at}{name}"), class);
        add_names(inner, &format!("{at}{name}."), out);
    }
}

fn typed(var: &RawVar) -> String {
    let mut text = var.name.clone();
    if !var.kind.is_empty() {
        text += &format!(": {}", var.kind);
    }
    if let Some(default) = &var.default {
        text += &format!(" = {default}");
    }
    text
}

fn call_of(call: RawCall, kind: Kind) -> Name {
    let args: Vec<String> = call.args.iter().map(typed).collect();
    let word = match (kind, call.is_static) {
        (Kind::Signal, _) => "signal",
        (_, true) => "static func",
        _ => "func",
    };
    let mut text = format!("{word} {}({})", call.name, args.join(", "));
    if kind == Kind::Function && !call.returns.is_empty() {
        text += &format!(" -> {}", call.returns);
    }
    Name {
        kind,
        text,
        needed: call.args.iter().filter(|a| a.default.is_none()).count(),
        types: call.args.into_iter().map(|a| a.kind).collect(),
        returns: call.returns,
    }
}

// ---- Comparing ----

/// The part that a mod would write.
fn word(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// How many scripts have each word as a name.
fn spread(list: &List) -> HashMap<&str, usize> {
    let mut found = HashMap::new();
    for script in list.scripts.values() {
        let words: HashSet<&str> = script.names.keys().map(|n| word(n)).collect();
        for w in words {
            *found.entry(w).or_default() += 1;
        }
    }
    found
}

/// What a script has under this name, itself or from a script it builds on. `None` also
/// when that can't be told, because a script on the way wasn't loaded.
fn look_up<'a>(list: &'a List, script: &str, name: &str) -> Option<&'a Name> {
    let mut at = script;
    // No chain is this long, but a damaged list could go round in a circle.
    for _ in 0..20 {
        let script = list.scripts.get(at)?;
        if let Some(found) = script.names.get(name) {
            return Some(found);
        }
        at = &script.extends;
    }
    None
}

fn breaks(old: &Name, new: &Name) -> bool {
    let differ = |a: &str, b: &str| !a.is_empty() && !b.is_empty() && a != b;
    let types = old.types.iter().zip(&new.types);
    old.kind != new.kind
        || new.types.len() < old.types.len()
        // A signal hands everything over, so one more argument is already too much. A
        // function only has to work with as many as before.
        || old.kind == Kind::Signal && new.types.len() != old.types.len()
        || old.kind == Kind::Function && new.needed > old.needed
        || types.into_iter().any(|(a, b)| differ(a, b))
        || differ(&old.returns, &new.returns)
        || old.text.starts_with("static ") != new.text.starts_with("static ")
}

fn compare(old: &List, new: &List) -> Vec<Change> {
    let (before, after) = (spread(old), spread(new));
    let count = |of: &HashMap<&str, usize>, name: &str| of.get(word(name)).copied().unwrap_or(0);
    let unknown = |list: &List| list.not_loaded.iter().cloned().collect::<HashSet<String>>();
    let (not_old, not_new) = (unknown(old), unknown(new));
    let mut out = Vec::new();
    let whole = |what, script: &str, class: &str, breaks| Change {
        what,
        script: script.into(),
        name: String::new(),
        kind: Kind::Script,
        before: String::new(),
        after: String::new(),
        breaks,
        rare: false,
        class: class.into(),
    };
    for (path, was) in &old.scripts {
        if not_new.contains(path) {
            continue;
        }
        let now = new.scripts.get(path);
        if now.is_none() {
            out.push(whole(What::Gone, path, &was.class, true));
        }
        for (name, a) in &was.names {
            let change = |what, b: Option<&Name>, breaks, rare| Change {
                what,
                script: path.clone(),
                name: name.clone(),
                kind: a.kind,
                before: a.text.clone(),
                after: b.map_or(String::new(), |b| b.text.clone()),
                breaks,
                rare,
                class: was.class.clone(),
            };
            let rare = count(&before, name) <= RARE;
            match look_up(new, path, name) {
                Some(b) if a.text == b.text => {}
                Some(b) => out.push(change(What::Changed, Some(b), breaks(a, b), rare)),
                // In a script that went away, only what isn't anywhere else now.
                None if now.is_none() && count(&after, name) > 0 => {}
                None => {
                    let rare = rare && count(&after, name) == 0;
                    out.push(change(What::Gone, None, true, rare));
                }
            }
        }
    }
    for (path, now) in &new.scripts {
        if not_old.contains(path) {
            continue;
        }
        if !old.scripts.contains_key(path) {
            out.push(whole(What::New, path, &now.class, false));
            continue;
        }
        for (name, b) in &now.names {
            if look_up(old, path, name).is_none() {
                out.push(Change {
                    kind: b.kind,
                    name: name.clone(),
                    after: b.text.clone(),
                    ..whole(What::New, path, &now.class, false)
                });
            }
        }
    }
    out
}

impl Updates {
    fn read(store: &Path) -> Updates {
        read(&store.join(CHANGES)).unwrap_or_default()
    }

    fn add(&mut self, new: &List, at: u64, changes: Vec<Change>) {
        // What an earlier update did counts only as far as this one left it that way.
        let again: HashSet<(&str, &str)> = changes
            .iter()
            .map(|c| (c.script.as_str(), c.name.as_str()))
            .collect();
        for update in &mut self.updates {
            update.changes.retain(|c| {
                let there = match c.kind {
                    Kind::Script => new.scripts.contains_key(&c.script),
                    _ => look_up(new, &c.script, &c.name).is_some(),
                };
                !again.contains(&(&c.script, &c.name)) && !(c.what == What::Gone && there)
            });
        }
        let update = Update {
            build: new.build.clone(),
            at,
            changes,
        };
        self.updates.insert(0, update);
        self.updates.truncate(MAX_UPDATES);
        self.hidden = false;
    }
}

// ---- What mods use ----

/// Something a mod uses that an update removed or changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Use {
    pub what: What,
    pub script: String,
    pub name: String,
    pub before: String,
    pub after: String,
    /// Where the mod mentions it first.
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Serialize)]
pub struct Affected {
    #[serde(flatten)]
    pub key: Key,
    pub name: String,
    pub uses: Vec<Use>,
}

#[derive(Debug, Default, Serialize)]
pub struct Found {
    pub mods: Vec<Affected>,
    /// The person has hidden this.
    pub hidden: bool,
}

/// What a mod's scripts mention, and where first.
#[derive(Default)]
struct Mentions {
    words: HashMap<String, (String, usize)>,
    /// Scripts, as far as the mod writes their path.
    paths: Vec<(String, (String, usize))>,
    /// Names the mod gives to things of its own.
    own: HashSet<String>,
    /// Scripts of the game it builds on.
    bases: Vec<String>,
}

impl Mentions {
    fn read(files: &[(String, String)]) -> Mentions {
        static OWN: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?m)^\s*(?:@\w+(?:\([^)\n]*\))?\s+)*(?:static\s+)?(?:func|var|const|signal|class|class_name|enum)\s+([A-Za-z_]\w*)")
                .expect("a valid pattern")
        });
        static BASE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?m)^\s*extends\s+["'](res://[^"'\n]+)["']"#).expect("a valid pattern")
        });
        let mut found = Mentions::default();
        for (file, text) in files {
            let place = |line| (file.clone(), line);
            each_word(text, |word, line, quoted| {
                if quoted && word.ends_with(".gd") {
                    found.paths.push((word.into(), place(line)));
                } else {
                    let first = || place(line);
                    found.words.entry(word.into()).or_insert_with(first);
                }
            });
            found
                .own
                .extend(OWN.captures_iter(text).map(|c| c[1].into()));
            found
                .bases
                .extend(BASE.captures_iter(text).map(|c| c[1].into()));
        }
        // A script of the mod itself, such as its own "main.gd".
        let mine =
            |p: &str| !p.starts_with("res://") && files.iter().any(|(f, _)| ends_with_path(f, p));
        found.paths.retain(|(p, _)| !mine(p));
        found
    }

    /// Where the mod names this script of the game.
    fn script(&self, path: &str, class: &str) -> Option<&(String, usize)> {
        let named = self.paths.iter().find(|(p, _)| ends_with_path(path, p));
        named
            .map(|(_, at)| at)
            .or_else(|| {
                self.words
                    .get(class)
                    .filter(|_| !class.is_empty() && !self.own.contains(class))
            })
            .or_else(|| self.words.get("get_game").filter(|_| path == MAIN))
    }

    fn affected_by(&self, c: &Change) -> Option<(String, usize)> {
        let script = self.script(&c.script, &c.class);
        if c.name.is_empty() {
            return (c.what == What::Gone).then_some(script?).cloned();
        }
        let word = word(&c.name);
        let place = self.words.get(word)?;
        if self.own.contains(word) {
            // Its own version of a function has to fit the script it builds on.
            let on_top = self.bases.contains(&c.script) && c.kind == Kind::Function;
            return on_top.then(|| place.clone());
        }
        (c.breaks && (script.is_some() || c.rare)).then(|| place.clone())
    }
}

/// True if `path` is `end`, or ends with it at a folder.
fn ends_with_path(path: &str, end: &str) -> bool {
    let rest = path.strip_suffix(end.trim_start_matches('/'));
    rest.is_some_and(|r| end.len() > ".gd".len() && (r.is_empty() || r.ends_with('/')))
}

/// Calls `found` with each word of a script, its line and whether it is in quotes. Comments
/// are left out, and so is text that is meant for people.
fn each_word(text: &str, mut found: impl FnMut(&str, usize, bool)) {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut line = 1;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let mut end = c.len_utf8();
        if c == '#' {
            end = rest.find('\n').unwrap_or(rest.len());
        } else if c == '"' || c == '\'' {
            let long = [r#"""""#, "'''"].into_iter().find(|q| rest.starts_with(q));
            let quote = long.unwrap_or(&rest[..1]);
            let start = quote.len();
            let mut at = start;
            while at < rest.len() && !rest[at..].starts_with(quote) {
                let mut chars = rest[at..].chars();
                match chars.next() {
                    Some('\\') => at += 1 + chars.next().map_or(0, char::len_utf8),
                    // Not closed, so this isn't text after all.
                    Some('\n') if long.is_none() => break,
                    other => at += other.map_or(1, char::len_utf8),
                }
            }
            let inside = &rest[start..at.min(rest.len())];
            if inside.ends_with(".gd") && !inside.contains(char::is_whitespace) {
                found(inside, line, true);
            } else if !inside.contains(|c: char| !is_word(c) && !"/:.%$".contains(c)) {
                // Such as "health", "Body/Turret:rotation" or the name of a signal.
                for w in inside.split(|c| !is_word(c)).filter(|w| !w.is_empty()) {
                    found(w, line, true);
                }
            }
            end = (at + start).min(rest.len());
            // Stopped at the end of the line instead of a quote.
            if !rest[at.min(rest.len())..].starts_with(quote) {
                end = at.min(rest.len());
            }
        } else if is_word(c) {
            end = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
            if !c.is_numeric() {
                found(&rest[..end], line, false);
            }
        }
        line += rest[..end].matches('\n').count();
        rest = &rest[end..];
    }
}

/// When a script of this mod last changed or was put here.
fn newest(dir: &Path, files: &[(String, String)]) -> u64 {
    let times = files
        .iter()
        .filter_map(|(f, _)| fs::metadata(dir.join(f)).ok());
    // Copying on Windows keeps the old change time, but not the time of creation.
    let times = times.flat_map(|m| [m.modified().ok(), m.created().ok()]);
    times.flatten().map(report::seconds).max().unwrap_or(0)
}

/// The mods that are on and use something the last updates removed or changed.
pub fn affected(game: &Game, store: &Path) -> Found {
    let updates = Updates::read(store);
    let mut found = Found {
        hidden: updates.hidden,
        ..Found::default()
    };
    if updates.updates.iter().all(|u| u.changes.is_empty()) {
        return found;
    }
    for m in mods::list(game).into_iter().filter(|m| m.enabled) {
        let dir = mods::path_of(game, &m);
        let files = settings::scripts(&dir);
        let uses = uses(&updates, &files, newest(&dir, &files));
        if !uses.is_empty() {
            found.mods.push(Affected {
                key: Key::of(&m),
                name: m.name,
                uses,
            });
        }
    }
    found
}

fn uses(updates: &Updates, files: &[(String, String)], newest: u64) -> Vec<Use> {
    let mentions = Mentions::read(files);
    let mut out = Vec::new();
    for update in &updates.updates {
        for c in &update.changes {
            // A newer copy still mentions what changed, but may well use it the new way.
            if c.what == What::New || c.what == What::Changed && newest > update.at {
                continue;
            }
            if let Some((file, line)) = mentions.affected_by(c) {
                out.push(Use {
                    what: c.what,
                    script: c.script.clone(),
                    name: c.name.clone(),
                    before: c.before.clone(),
                    after: c.after.clone(),
                    file,
                    line,
                });
            }
        }
    }
    out
}

/// Stops telling about these mods, until the next update.
pub fn hide(store: &Path) -> Result<()> {
    let mut updates = Updates::read(store);
    updates.hidden = true;
    write(&store.join(CHANGES), &updates, "Could not hide this")
}

/// For the `update_names` example: compares two lists and says what each mod folder uses.
pub fn try_out(old: &Path, new: &Path, mods: &[PathBuf]) -> Result<String> {
    let list = |path: &Path| -> Result<List> { Ok(List::from(read(path)?, String::new(), 0)) };
    let changes = compare(&list(old)?, &list(new)?);
    let count = |what| changes.iter().filter(|c| c.what == what).count();
    let mut out = format!(
        "{} gone, {} changed, {} new\n",
        count(What::Gone),
        count(What::Changed),
        count(What::New)
    );
    let mut updates = Updates::default();
    updates.updates.push(Update {
        build: String::new(),
        at: u64::MAX,
        changes,
    });
    for dir in mods {
        let uses = uses(&updates, &settings::scripts(dir), 0);
        out += &format!("{}: {}\n", dir.display(), uses.len());
        for u in uses {
            out += &format!(
                "  {}:{} {:?} {} {}\n",
                u.file, u.line, u.what, u.script, u.name
            );
        }
    }
    Ok(out)
}

// ---- Looking names up ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    All,
    Functions,
    Variables,
    Signals,
    Constants,
    /// What the last update changed, removed or added.
    Update,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Hit {
    pub script: String,
    /// The inner class it is in, if any.
    pub class: String,
    pub text: String,
    /// Only for `Show::Update`. `before` is what it was.
    pub what: Option<What>,
    pub before: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Hits {
    /// When the list was made. Without one there is nothing to look in yet.
    pub made: Option<u64>,
    /// When Steam installed the last update that was compared.
    pub updated: Option<u64>,
    pub total: usize,
    /// At most the first few hundred.
    pub hits: Vec<Hit>,
}

/// The saved list, kept in memory between two searches.
#[derive(Default)]
pub struct Reference {
    list: Option<List>,
    update: Option<Update>,
    stamp: Option<std::time::SystemTime>,
}

impl Reference {
    fn refresh(&mut self, store: &Path) {
        let file = fs::metadata(store.join(LATEST));
        let stamp = file.and_then(|m| m.modified()).ok();
        if stamp.is_none() || stamp != self.stamp {
            self.list = read(&store.join(LATEST)).ok();
            self.update = Updates::read(store).updates.into_iter().next();
            self.stamp = stamp;
        }
    }

    /// Finds names, or everything in a script, that hold all words of `query`.
    pub fn search(&mut self, store: &Path, query: &str, show: Show) -> Hits {
        self.refresh(store);
        let query = query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let fits = |script: &str, name: &str| {
            let (script, name) = (script.to_lowercase(), name.to_lowercase());
            words.iter().all(|w| name.contains(w) || script.contains(w))
        };
        let inner = |name: &str| name.rsplit_once('.').map_or("", |(c, _)| c).to_string();
        let mut out = Hits {
            made: self.list.as_ref().map(|l| l.made),
            updated: self.update.as_ref().map(|u| u.at),
            ..Hits::default()
        };
        // Names that are what was asked for come before those that only hold it.
        let mut hits: Vec<(bool, Hit)> = Vec::new();
        let exact = |name: &str| words.contains(&word(name).to_lowercase().as_str());
        if show == Show::Update {
            for c in self.update.iter().flat_map(|u| &u.changes) {
                if fits(&c.script, &c.name) {
                    let text = if c.what == What::Gone {
                        &c.before
                    } else {
                        &c.after
                    };
                    let before = if c.what == What::Changed {
                        &c.before
                    } else {
                        ""
                    };
                    let hit = Hit {
                        script: c.script.clone(),
                        class: inner(&c.name),
                        text: text.clone(),
                        what: Some(c.what),
                        before: before.into(),
                    };
                    hits.push((exact(&c.name), hit));
                }
            }
        } else {
            let wanted = |kind| match show {
                Show::Functions => kind == Kind::Function,
                Show::Variables => kind == Kind::Variable,
                Show::Signals => kind == Kind::Signal,
                Show::Constants => kind == Kind::Constant,
                Show::All | Show::Update => true,
            };
            for (script, found) in self.list.iter().flat_map(|l| &l.scripts) {
                for (name, n) in &found.names {
                    if wanted(n.kind) && fits(script, name) {
                        let hit = Hit {
                            script: script.clone(),
                            class: inner(name),
                            text: n.text.clone(),
                            what: None,
                            before: String::new(),
                        };
                        hits.push((exact(name), hit));
                    }
                }
            }
        }
        out.total = hits.len();
        hits.sort_by_key(|(exact, _)| !exact);
        hits.truncate(MAX_FOUND);
        out.hits = hits.into_iter().map(|(_, h)| h).collect();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extender::{DLL, EXTENDER_FOLDER};
    use crate::mods::tests::add;

    // Everything here is made up. Nothing from the real game belongs in this repository.

    fn call(name: &str, args: Value, returns: &str) -> Value {
        json!({ "name": name, "args": args, "returns": returns })
    }

    fn script(extends: &str, methods: Value, vars: Value, constants: Value) -> Value {
        json!({
            "class": "", "extends": extends, "methods": methods, "vars": vars, "statics": [],
            "signals": [call("fell_over", json!([]), "")], "constants": constants, "classes": {},
        })
    }

    fn before() -> Value {
        let lift = call(
            "lift_bridge",
            json!([{ "name": "by", "type": "float" }]),
            "bool",
        );
        json!({ "format": 1, "not_loaded": ["res://scripts/asleep.gd"], "scripts": {
            "res://scripts/core/game.gd": script("Node", json!([lift]), json!([{ "name": "pace", "type": "float" }]), json!({ "MAX": 3 })),
            "res://scripts/base.gd": script("Node", json!([]), json!([]), json!({})),
            "res://scripts/boat.gd": script("res://scripts/base.gd", json!([call("row", json!([]), "")]), json!([{ "name": "oars", "type": "int" }]), json!({})),
        }})
    }

    fn list(raw: Value, build: &str) -> List {
        let raw: Raw = serde_json::from_value(raw).unwrap();
        List::from(raw, build.into(), 1)
    }

    fn changes(edit: impl FnOnce(&mut Value)) -> Vec<Change> {
        let mut after = before();
        edit(&mut after);
        compare(&list(before(), "1"), &list(after, "2"))
    }

    fn told(changes: &[Change]) -> Vec<(What, &str, bool)> {
        changes
            .iter()
            .map(|c| (c.what, c.name.as_str(), c.breaks))
            .collect()
    }

    const GAME: &str = "res://scripts/core/game.gd";
    const BOAT: &str = "res://scripts/boat.gd";
    const BASE: &str = "res://scripts/base.gd";

    #[test]
    fn tells_what_breaks_from_what_only_differs() {
        assert!(changes(|_| {}).is_empty());
        let args = |args: Value| changes(|a| a["scripts"][GAME]["methods"][0]["args"] = args);
        let lift = |breaks| vec![(What::Changed, "lift_bridge", breaks)];
        // Another name for an argument, or one more that can be left out.
        assert_eq!(
            told(&args(json!([{ "name": "how_far", "type": "float" }]))),
            lift(false)
        );
        let more = json!([{ "name": "by", "type": "float" }, { "name": "slow", "type": "bool", "default": null }]);
        assert_eq!(told(&args(more)), lift(false));
        let must = json!([{ "name": "by", "type": "float" }, { "name": "slow", "type": "bool" }]);
        assert_eq!(told(&args(must)), lift(true));
        assert_eq!(told(&args(json!([]))), lift(true));
        assert_eq!(
            told(&args(json!([{ "name": "by", "type": "String" }]))),
            lift(true)
        );

        let signal = changes(|a| {
            a["scripts"][BOAT]["signals"][0]["args"] = json!([{ "name": "who", "type": "" }])
        });
        assert_eq!(told(&signal), [(What::Changed, "fell_over", true)]);
        let value = changes(|a| a["scripts"][GAME]["constants"]["MAX"] = json!(4));
        assert_eq!(told(&value), [(What::Changed, "MAX", false)]);
        assert_eq!(value[0].after, "const MAX = 4");
    }

    #[test]
    fn a_name_that_moved_to_the_script_below_is_still_there() {
        let moved = changes(|a| {
            a["scripts"][BOAT]["vars"] = json!([]);
            a["scripts"][BASE]["vars"] = json!([{ "name": "oars", "type": "int" }]);
        });
        assert_eq!(told(&moved), [(What::New, "oars", false)]);
        // A script that isn't loaded this time says nothing.
        let asleep = changes(|a| {
            a["scripts"].as_object_mut().unwrap().remove(BOAT);
            a["not_loaded"] = json!([BOAT, "res://scripts/asleep.gd"]);
        });
        assert!(asleep.is_empty());
        let awake = changes(|a| {
            a["scripts"]["res://scripts/asleep.gd"] = a["scripts"][BASE].clone();
            a["not_loaded"] = json!([]);
        });
        assert!(awake.is_empty());
    }

    #[test]
    fn a_renamed_script_is_gone_but_its_names_are_not() {
        let renamed = changes(|a| {
            let scripts = a["scripts"].as_object_mut().unwrap();
            let boat = scripts.remove(BOAT).unwrap();
            scripts.insert("res://scripts/ship.gd".into(), boat);
        });
        assert_eq!(
            told(&renamed),
            [(What::Gone, "", true), (What::New, "", false)]
        );
    }

    fn used(edit: impl FnOnce(&mut Value), newest: u64, script: &str) -> Vec<String> {
        let updates = Updates {
            updates: vec![Update {
                build: "2".into(),
                at: 100,
                changes: changes(edit),
            }],
            hidden: false,
        };
        let found = uses(&updates, &[("main.gd".into(), script.into())], newest);
        found
            .iter()
            .map(|u| format!("{}:{}", u.name, u.line))
            .collect()
    }

    fn without_oars(a: &mut Value) {
        a["scripts"][BOAT]["vars"] = json!([]);
    }

    #[test]
    fn finds_what_a_mod_uses() {
        let gone = |script: &str| used(without_oars, 200, script);
        assert_eq!(
            gone("extends Node\nfunc a(boat):\n\tboat.oars = 2"),
            ["oars:3"]
        );
        assert_eq!(gone("func a(b):\n\tb.set(\"oars\", 2)"), ["oars:2"]);
        assert_eq!(gone("func a(b):\n\tb.get_node('Side/oars')"), ["oars:2"]);
        assert!(gone("# more oars\nvar a = \"Give boats more oars\"").is_empty());
        assert!(gone("var text = \"\"\"\noars\nand more\n\"\"\"").is_empty());
        // The mod's own, not the game's.
        assert!(gone("var oars := 3\nfunc a():\n\toars += 1").is_empty());
        // Line numbers go on after a long text and an open quote.
        assert_eq!(
            gone("var a = \"\"\"x\ny\"\"\"\nvar b = \"é\\\"\nb.oars"),
            ["oars:4"]
        );
    }

    #[test]
    fn a_common_name_counts_only_beside_its_script() {
        let common = |a: &mut Value| {
            for script in [BOAT, BASE] {
                a["scripts"][script]["signals"] = json!([]);
            }
        };
        assert!(used(common, 0, "x.fell_over.connect(f)").is_empty());
        for path in [
            "res://scripts/boat.gd",
            "boat.gd",
            "scripts/boat.gd",
            "/boat.gd",
        ] {
            let script = format!("find(\"{path}\")\nx.fell_over.connect(f)");
            assert_eq!(used(common, 0, &script), ["fell_over:2"], "{path}");
        }
        assert!(used(common, 0, "find(\"oat.gd\")\nx.fell_over.connect(f)").is_empty());
        // Its own file, not the game's.
        let files = [
            ("boat.gd".to_string(), String::new()),
            (
                "main.gd".into(),
                "find(\"boat.gd\")\nx.fell_over.connect(f)".into(),
            ),
        ];
        assert!(Mentions::read(&files).paths.is_empty());
    }

    #[test]
    fn a_newer_copy_is_trusted_with_what_changed_but_not_with_what_is_gone() {
        let changed = |a: &mut Value| a["scripts"][GAME]["methods"][0]["args"] = json!([]);
        let script = "api.get_game().lift_bridge(2.0)";
        assert_eq!(used(changed, 50, script), ["lift_bridge:1"]);
        assert!(used(changed, 150, script).is_empty());
        let gone = |a: &mut Value| a["scripts"][GAME]["methods"] = json!([]);
        assert_eq!(used(gone, 150, script), ["lift_bridge:1"]);
    }

    #[test]
    fn a_replaced_function_has_to_fit_the_script_below() {
        let more = |a: &mut Value| {
            a["scripts"][BOAT]["methods"][0]["args"] =
                json!([{ "name": "to", "type": "", "default": 1 }]);
        };
        let on_top = "extends \"res://scripts/boat.gd\"\nfunc row():\n\tpass";
        assert_eq!(used(more, 0, on_top), ["row:2"]);
        assert!(used(more, 0, "extends Node\nfunc row():\n\tpass").is_empty());
    }

    #[test]
    fn remembers_what_a_small_update_leaves_broken() {
        let mut second = before();
        without_oars(&mut second);
        second["scripts"][GAME]["methods"] = json!([]);
        let (first, second) = (list(before(), "1"), list(second, "2"));
        let mut updates = Updates::default();
        updates.add(&second, 10, compare(&first, &second));
        assert_eq!(told(&updates.updates[0].changes).len(), 2);
        updates.hidden = true;
        // The next one brings the bridge back, but not the oars.
        let mut third = before();
        without_oars(&mut third);
        let third = list(third, "3");
        updates.add(&third, 20, compare(&second, &third));
        assert_eq!(
            told(&updates.updates[0].changes),
            [(What::New, "lift_bridge", false)]
        );
        assert_eq!(
            told(&updates.updates[1].changes),
            [(What::Gone, "oars", true)]
        );
        assert!(!updates.hidden);
    }

    // ---- With a game folder ----

    fn install(dir: &Path) -> Game {
        let place = dir.join("steamapps/common/Defilade");
        let game = crate::mods::tests::game(&place);
        fs::create_dir_all(game.mod_roots[0].join(EXTENDER_FOLDER)).unwrap();
        fs::write(place.join(DLL), "DefiladeSE -> libsentry_orig").unwrap();
        fs::write(place.join("libsentry_orig.dll"), "game").unwrap();
        game
    }

    fn steam(dir: &Path, build: &str) {
        let acf = format!("\"AppState\"\n{{\n\t\"buildid\"\t\t\"{build}\"\n\t\"LastUpdated\"\t\t\"1700000000\"\n}}");
        fs::write(dir.join("steamapps/appmanifest_5246700.acf"), acf).unwrap();
    }

    /// One game with mods, in which the helper writes `names`.
    fn play(game: &Game, store: &Path, names: &str) -> bool {
        prepare(game, store).unwrap();
        let dir = folder(game).unwrap();
        let there = is_ours(&dir);
        if there {
            fs::write(dir.join(LIST), names).unwrap();
        }
        assert!(mods::list(game).iter().all(|m| m.id != FOLDER));
        played(game, game.steam_build().as_deref()).unwrap();
        let _ = collect(game, store);
        assert!(!dir.exists());
        there
    }

    #[test]
    fn writes_the_names_down_once_per_update() {
        let t = tempfile::tempdir().unwrap();
        let (g, store) = (install(t.path()), t.path().join("names"));
        // Without Steam's number nothing can be compared.
        assert!(!play(&g, &store, ""));
        steam(t.path(), "1");
        // Half a list, or a game that closed too early, means another try.
        assert!(play(&g, &store, "{\"format\":1"));
        assert!(play(&g, &store, &before().to_string()));
        assert!(!play(&g, &store, ""));
        assert!(affected(&g, &store).mods.is_empty());

        add(&g.mod_roots[0], "rower", "");
        add(&g.mod_roots[0], "other", "");
        fs::write(g.mod_roots[0].join("rower/main.gd"), "x.oars = 1").unwrap();
        steam(t.path(), "2");
        let mut after = before();
        without_oars(&mut after);
        assert!(play(&g, &store, &after.to_string()));
        let found = affected(&g, &store);
        assert_eq!(found.mods.len(), 1);
        assert_eq!(
            (found.mods[0].name.as_str(), found.hidden),
            ("rower", false)
        );
        assert_eq!(found.mods[0].uses[0].before, "var oars: int");
        assert_eq!(Updates::read(&store).updates[0].at, 1_700_000_000);
        hide(&store).unwrap();
        assert!(affected(&g, &store).hidden);
    }

    #[test]
    fn reads_the_control_characters_godot_leaves_in() {
        let t = tempfile::tempdir().unwrap();
        let (g, store) = (install(t.path()), t.path().join("names"));
        steam(t.path(), "1");
        let mut names = before();
        names["scripts"][GAME]["constants"] = json!({ "MARK": "<1>node<2>", "BY": { "<1>": 1 } });
        let names = names.to_string();
        let names = names.replace("<1>", "\u{1}").replace("<2>", "\u{1b}");
        assert!(serde_json::from_str::<Value>(&names).is_err());
        assert!(play(&g, &store, &names));
        let hits = Reference::default().search(&store, "mark", Show::All);
        assert_eq!(hits.hits[0].text, r#"const MARK = "\u0001node\u001b""#);
        // Once more, now from the list we saved ourselves.
        assert!(!play(&g, &store, ""));
    }

    #[test]
    fn a_game_that_was_cut_short_leaves_nothing_behind() {
        let t = tempfile::tempdir().unwrap();
        let (g, store) = (install(t.path()), t.path().join("names"));
        steam(t.path(), "1");
        prepare(&g, &store).unwrap();
        let dir = folder(&g).unwrap();
        fs::write(dir.join(LIST), before().to_string()).unwrap();
        // The guard never said which version this was.
        collect(&g, &store).unwrap();
        assert!(!dir.exists() && !store.exists());
    }

    #[test]
    fn keeps_a_folder_that_is_not_ours() {
        let t = tempfile::tempdir().unwrap();
        let (g, store) = (install(t.path()), t.path().join("names"));
        steam(t.path(), "1");
        add(&g.mod_roots[0], FOLDER, "");
        collect(&g, &store).unwrap();
        assert_eq!(mods::list(&g).len(), 1);
        prepare(&g, &store).unwrap();
        assert!(mods::list(&g).is_empty());
        let removed = fs::read_dir(g.dir.join("mods_removed")).unwrap();
        assert_eq!(removed.count(), 1);
    }

    #[test]
    fn looks_names_up() {
        let t = tempfile::tempdir().unwrap();
        let mut names = Reference::default();
        assert_eq!(names.search(t.path(), "oars", Show::All).made, None);
        write(&t.path().join(LATEST), &list(before(), "1"), "").unwrap();
        let hits = names.search(t.path(), "OARS", Show::All);
        assert_eq!(
            (hits.total, hits.hits[0].text.as_str()),
            (1, "var oars: int")
        );
        assert_eq!(names.search(t.path(), "oars", Show::Functions).total, 0);
        let hits = names.search(t.path(), "boat", Show::Functions);
        assert_eq!(hits.hits[0].text, "func row()");
        let hits = names.search(t.path(), "game lift", Show::All);
        assert_eq!(hits.hits[0].text, "func lift_bridge(by: float) -> bool");
        assert_eq!(names.search(t.path(), "", Show::Update).total, 0);
    }
}
