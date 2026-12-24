//! Mod settings, the same ones as in DefiladeSE's F9 menu.
//!
//! DefiladeSE saves only the values. Names, types and limits exist only in the mods' own
//! scripts, as `register_setting("key", { "type": ..., "label": ... })`. Those calls are
//! read here, never run, so whatever a script works out while running is left out.

use crate::{
    ctx, extender,
    game::Game,
    mods::{self, read_json, Mod},
    order::Key,
    signin,
    text::{one_line, paragraphs},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_SCRIPT: u64 = 1024 * 1024;
const MAX_SCRIPTS: usize = 500;
/// Each one can mean a search through the whole script.
const MAX_CALLS: usize = 1000;
/// Of one call or constant, in bytes. A mod decides how many there are and how often each is
/// used, so without a limit a small script could take minutes and gigabytes.
const MAX_LITERAL: usize = 64 * 1024;
/// Constants with the same name, in different classes of a script.
const MAX_SAME_NAME: usize = 10;
const MAX_KEY: usize = 200;
const MAX_LABEL: usize = 200;
const MAX_DESCRIPTION: usize = 4000;
const MAX_OPTIONS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Bool,
    Int,
    Float,
    Text,
    Choice,
    /// Exists, but its choices are only known while the game runs.
    InGame,
    /// A button in the F9 menu. It has no value.
    Action,
}

#[derive(Debug, Clone, Serialize)]
pub struct Setting {
    pub key: String,
    pub kind: Kind,
    pub label: String,
    pub description: String,
    pub value: Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub options: Vec<String>,
    /// What the mod starts with, if its script says so in place.
    pub default: Option<Value>,
    /// Differs from that default. False if the default isn't known.
    pub changed: bool,
    /// The mod is told at once when this changes in a running game.
    pub at_once: bool,
    /// Asks for the password of an account, going by its name.
    pub asks_password: bool,
    /// Only known because it has a saved value. It can also be something the mod notes for
    /// itself, such as a score.
    #[serde(skip)]
    pub(crate) guessed: bool,
}

/// Saved values, by mod and then by setting. Null where the mod uses its default.
pub(crate) type Saved = BTreeMap<String, BTreeMap<String, Option<Value>>>;

type Registered = BTreeMap<String, Vec<(Setting, Option<Value>)>>;

/// Every setting that the installed mods register, by the mod's id, with its saved value. Reads
/// the scripts of all mods, so it takes a moment.
pub(crate) fn registered(game: &Game) -> Result<Registered> {
    let config = config(game)?;
    let mut all = BTreeMap::new();
    let mut mods = mods::list(game);
    // Of two copies, the one that is on counts.
    mods.sort_by_key(|m| !m.enabled);
    for m in mods.iter().filter(|m| m.problem.is_none()) {
        if all.contains_key(&m.id) {
            continue;
        }
        let saved = &config["mod_settings"][&m.id];
        let scripts = scripts(&mods::path_of(game, m)).into_iter();
        let scripts: Vec<String> = scripts.map(|(_, text)| text).collect();
        let known = describe(&scripts, saved).into_iter();
        let known = known.filter(|s| !s.guessed && s.kind != Kind::Action);
        let with_saved = known.map(|s| {
            let value = saved.get(&s.key).cloned();
            (s, value)
        });
        all.insert(m.id.clone(), with_saved.collect());
    }
    Ok(all)
}

/// Saves many values at once, the later lists over the earlier ones. The game has to be closed.
pub(crate) fn put(game: &Game, lists: &[&Saved]) -> Result<()> {
    let bad = "DefiladeSE's settings file isn't in the expected form";
    let before = config(game)?;
    let mut after = if before.is_null() {
        json!({})
    } else {
        before.clone()
    };
    for (id, values) in lists.iter().flat_map(|l| l.iter()) {
        for (key, value) in values {
            if let Some(value) = value {
                let mut part = after.as_object_mut().ok_or(bad)?;
                for name in ["mod_settings", id] {
                    let next = part.entry(name).or_insert(Value::Null);
                    if next.is_null() {
                        *next = json!({});
                    }
                    part = next.as_object_mut().ok_or(bad)?;
                }
                part.insert(key.clone(), value.clone());
            } else if let Some(of_mod) = after
                .get_mut("mod_settings")
                .and_then(|all| all.get_mut(id)?.as_object_mut())
            {
                of_mod.remove(key);
            }
        }
    }
    if after == before || (before.is_null() && after == json!({})) {
        return Ok(());
    }
    change_config(game, |config| {
        *config = after;
        Ok(())
    })
}

/// DefiladeSE's settings file, or null if there is none yet.
pub(crate) fn config(game: &Game) -> Result<Value> {
    let path = game.loader_config.as_ref().filter(|p| p.exists());
    path.map_or(Ok(Value::Null), |p| read_json(p))
}

fn find(game: &Game, key: &Key) -> Result<Mod> {
    let mods = mods::list(game);
    mods.into_iter()
        .find(|m| Key::of(m) == *key)
        .ok_or_else(|| format!("\"{}\" is no longer there", key.entry))
}

pub fn list(game: &Game, key: &Key) -> Result<Vec<Setting>> {
    let m = find(game, key)?;
    let config = config(game)?;
    let saved = &config["mod_settings"][&m.id];
    let scripts = scripts(&mods::path_of(game, &m));
    let scripts: Vec<String> = scripts.into_iter().map(|(_, text)| text).collect();
    Ok(describe(&scripts, saved))
}

/// One of a mod's settings, and the mod's id.
pub(crate) fn one(game: &Game, key: &Key, setting: &str) -> Result<(String, Setting)> {
    let known = list(game, key)?.into_iter().find(|s| s.key == setting);
    let known = known.ok_or("That setting is no longer there")?;
    Ok((find(game, key)?.id, known))
}

/// Saves one value. The game has to be closed, because it overwrites this file.
pub fn set(game: &Game, key: &Key, setting: &str, value: Value) -> Result<()> {
    let (id, known) = one(game, key, setting)?;
    let value = known.accept(value)?;
    change_config(game, |config| {
        for part in [&config["mod_settings"], &config["mod_settings"][&id]] {
            if !part.is_object() && !part.is_null() {
                return Err("DefiladeSE's settings file isn't in the expected form".into());
            }
        }
        config["mod_settings"][&id][setting] = value;
        Ok(())
    })
}

/// Lets the mod use its own defaults again, for one setting or for all of them. Other things a
/// mod keeps among its settings stay. The game has to be closed.
pub fn reset(game: &Game, key: &Key, setting: Option<&str>) -> Result<()> {
    let id = find(game, key)?.id;
    let known = list(game, key)?;
    // One without a readable default can come from the saved values alone.
    let known = known
        .iter()
        .filter(|s| setting.map_or(s.default.is_some(), |k| k == s.key));
    let keys: Vec<&str> = known.map(|s| s.key.as_str()).collect();
    if !game.loader_config.as_ref().is_some_and(|p| p.exists()) {
        return Ok(());
    }
    change_config(game, |config| {
        let all = config.get_mut("mod_settings");
        if let Some(of_mod) = all.and_then(|a| a.get_mut(&id)?.as_object_mut()) {
            of_mod.retain(|k, _| !keys.contains(&k.as_str()));
        }
        Ok(())
    })
}

/// Changes DefiladeSE's settings file, and leaves everything else in it alone.
fn change_config(game: &Game, action: impl FnOnce(&mut Value) -> Result<()>) -> Result<()> {
    let path = game.loader_config.as_ref();
    let path = path.ok_or("Could not find where the game keeps its settings")?;
    let mut config = if path.exists() {
        read_json(path)?
    } else {
        json!({})
    };
    action(&mut config)?;
    if let Some(dir) = path.parent() {
        ctx(fs::create_dir_all(dir), "Could not save the setting")?;
    }
    write_json(path, &config, "Could not save the setting")
}

/// DefiladeSE's own switches. Before 1.3.0, its F9 menu had only the second one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Switch {
    /// Runs solo battles in the game's own process, where mods can change them. From 1.3.0 on,
    /// `BattleProcess` takes its place.
    SingleProcessSp,
    /// The small Mods button in a corner of the game.
    ShowCornerBadge,
}

impl Switch {
    const ALL: [Switch; 2] = [Switch::SingleProcessSp, Switch::ShowCornerBadge];

    fn key(self) -> &'static str {
        match self {
            Switch::SingleProcessSp => "single_process_sp",
            Switch::ShowCornerBadge => "show_corner_badge",
        }
    }
}

/// The switches that are on. DefiladeSE turns both on by default.
pub fn switches(game: &Game) -> Vec<Switch> {
    let config = game.loader_config.as_ref().and_then(|p| read_json(p).ok());
    let on = |s: &Switch| {
        let value = config.as_ref().map(|c| &c[s.key()]);
        value.and_then(Value::as_bool).unwrap_or(true)
    };
    Switch::ALL.into_iter().filter(on).collect()
}

pub fn set_switch(game: &Game, switch: Switch, on: bool) -> Result<()> {
    change_config(game, |config| {
        config[switch.key()] = on.into();
        Ok(())
    })
}

/// Where solo battles run, since DefiladeSE 1.3.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BattleProcess {
    /// In two processes, unless a mod that is on doesn't say that it works there.
    Auto,
    One,
    Two,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SoloBattles {
    pub choice: BattleProcess,
    /// Mods that are on and don't say in `mod.json` that they work in two processes, or that the
    /// player keeps in one. That isn't a fault: most were made before DefiladeSE asked.
    pub unsaid: Vec<String>,
}

/// What DefiladeSE's settings say about solo battles.
pub(crate) struct Battles {
    pub choice: BattleProcess,
    mods: Value,
}

impl Battles {
    /// Nothing if DefiladeSE is older or its version can't be read. Then the old switch counts.
    pub fn read(game: &Game) -> Option<Battles> {
        let version = extender::version(game)?;
        let mut parts = version.split('.').map(|p| p.parse::<u32>().ok());
        if (parts.next()??, parts.next()??) < (1, 3) {
            return None;
        }
        let config = game.loader_config.as_ref().and_then(|p| read_json(p).ok());
        let config = config.unwrap_or_default();
        let choice = match &config[mods::BATTLE_PROCESS] {
            // DefiladeSE takes over the old switch this way.
            Value::Null if config[Switch::SingleProcessSp.key()] == false => BattleProcess::Two,
            saved => {
                serde_json::from_value(json!(mods::word(saved))).unwrap_or(BattleProcess::Auto)
            }
        };
        let mods = config["battle_process_mods"].clone();
        Some(Battles { choice, mods })
    }

    /// What the player chose for a mod in the F9 menu. It counts more than its author's word.
    pub fn chosen(&self, id: &str) -> Option<bool> {
        mods::both(&self.mods[id])
    }
}

/// Nothing before DefiladeSE 1.3.0, as in `Battles::read`.
pub fn solo_battles(game: &Game, mods: &[Mod]) -> Option<SoloBattles> {
    let battles = Battles::read(game)?;
    let works = |m: &Mod| battles.chosen(&m.id).unwrap_or(m.both_processes);
    let unsaid = mods.iter().filter(|m| m.enabled && !works(m));
    Some(SoloBattles {
        choice: battles.choice,
        unsaid: unsaid.map(|m| m.name.clone()).collect(),
    })
}

pub fn set_solo_battles(game: &Game, choice: BattleProcess) -> Result<()> {
    change_config(game, |config| {
        config[mods::BATTLE_PROCESS] = json!(choice);
        Ok(())
    })
}

/// The id a mod's settings are saved under, and its name.
pub(crate) fn owner(game: &Game, key: &Key) -> Result<(String, String)> {
    find(game, key).map(|m| (m.id, m.name))
}

/// The saved value, or nothing while the mod uses its default.
pub(crate) fn saved(game: &Game, id: &str, setting: &str) -> Result<Option<Value>> {
    let config = config(game)?;
    Ok(config["mod_settings"][id].get(setting).cloned())
}

/// Puts back what `saved` gave.
pub(crate) fn restore(game: &Game, id: &str, setting: &str, value: Option<Value>) -> Result<()> {
    let path = game.loader_config.as_ref();
    let path = path.ok_or("Could not find where the game keeps its settings")?;
    let mut config = read_json(path)?;
    let all = config.get_mut("mod_settings");
    let of_mod = all.and_then(|a| a.get_mut(id)?.as_object_mut());
    if let Some(of_mod) = of_mod {
        match value {
            Some(v) => of_mod.insert(setting.into(), v),
            None => of_mod.remove(setting),
        };
    }
    write_json(path, &config, "Could not save the setting")
}

impl Setting {
    /// The value that turns this off, if it has one and isn't off already.
    pub(crate) fn off(&self) -> Option<Value> {
        match &self.value {
            Value::Bool(true) if self.kind == Kind::Bool => Some(json!(false)),
            Value::String(now) if self.kind == Kind::Choice && !means_off(now) => {
                self.options.iter().find(|o| means_off(o)).map(|o| json!(o))
            }
            _ => None,
        }
    }

    /// False if what depends on it does nothing now.
    pub(crate) fn is_on(&self) -> bool {
        match &self.value {
            Value::Bool(on) => *on,
            Value::String(text) => !means_off(text),
            _ => true,
        }
    }

    pub(crate) fn accept(&self, value: Value) -> Result<Value> {
        let bad = || format!("That value doesn't work for \"{}\"", self.label);
        match self.kind {
            Kind::Bool if value.is_boolean() => Ok(value),
            Kind::Text if value.is_string() => Ok(value),
            Kind::Choice if self.options.iter().any(|o| value == **o) => Ok(value),
            Kind::Int | Kind::Float => {
                let n = value.as_f64().filter(|n| n.is_finite()).ok_or_else(bad)?;
                match (self.min, self.max) {
                    (Some(min), _) if n < min => {
                        Err(format!("{} can't be below {min}", self.label))
                    }
                    (_, Some(max)) if n > max => {
                        Err(format!("{} can't be above {max}", self.label))
                    }
                    _ if self.kind == Kind::Int => Ok(json!(n.round() as i64)),
                    _ => Ok(json!(n)),
                }
            }
            _ => Err(bad()),
        }
    }
}

/// The path in the mod and the text of every script, in a steady order.
pub(crate) fn scripts(root: &Path) -> Vec<(String, String)> {
    let (mut dirs, mut files) = (vec![(root.to_path_buf(), 0)], Vec::<PathBuf>::new());
    while let Some((dir, depth)) = dirs.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = e.file_type() else { continue };
            let path = e.path();
            if kind.is_dir() && depth < 6 {
                dirs.push((path, depth + 1));
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("gd"))
                && e.metadata().is_ok_and(|m| m.len() <= MAX_SCRIPT)
            {
                files.push(path);
            }
        }
    }
    files.sort_by_key(|p| (p.components().count(), p.clone()));
    files.truncate(MAX_SCRIPTS);
    let read = |p: &PathBuf| {
        let name = p.strip_prefix(root).unwrap_or(p).to_string_lossy();
        let text = fs::read(p).ok()?;
        Some((
            name.replace('\\', "/"),
            String::from_utf8_lossy(&text).into(),
        ))
    };
    files.iter().filter_map(read).collect()
}

/// Choices such as "Off" and "Default (Native)".
fn means_off(choice: &str) -> bool {
    let choice = choice.to_lowercase();
    let off = ["off", "none", "default", "vanilla", "disabled"];
    off.iter().any(|w| choice.starts_with(w))
}

fn describe(scripts: &[String], saved: &Value) -> Vec<Setting> {
    let mut found = Vec::<Setting>::new();
    let mut unclear = false;
    let mut left = MAX_CALLS;
    for text in scripts {
        let constants = Constants::of(text);
        let calls = calls(text, &constants, left);
        left -= calls.len();
        for call in calls {
            let Some((key, spec)) = call else {
                unclear = true;
                continue;
            };
            if found.iter().any(|s| s.key == key) {
                continue;
            }
            found.push(setting(&constants, &key, &spec, saved.get(&key)));
        }
    }
    // Anything registered in a way that can't be read still shows up once it has a value.
    if unclear || found.iter().all(|s| s.kind == Kind::Action) {
        for (key, value) in saved.as_object().into_iter().flatten() {
            let kind = match value {
                Value::Bool(_) => Kind::Bool,
                Value::Number(_) => Kind::Float,
                Value::String(_) => Kind::Text,
                _ => continue,
            };
            if !found.iter().any(|s| s.key == *key) {
                found.push(Setting {
                    key: key.clone(),
                    kind,
                    label: readable(key),
                    description: String::new(),
                    value: value.clone(),
                    min: None,
                    max: None,
                    step: None,
                    options: vec![],
                    default: None,
                    changed: false,
                    at_once: false,
                    asks_password: kind == Kind::Text && signin::asks(&readable(key)),
                    guessed: true,
                });
            }
        }
    }
    found
}

/// "camera_pitch" becomes "Camera pitch".
fn readable(key: &str) -> String {
    let text = key.replace('_', " ");
    let mut chars = text.trim().chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + chars.as_str()
}

fn setting(
    constants: &Constants,
    key: &str,
    spec: &[(String, Lit)],
    saved: Option<&Value>,
) -> Setting {
    let get = |name: &str| {
        let value = spec.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());
        match value {
            Some(Lit::Name(n)) => constants.get(&n),
            other => other,
        }
    };
    let words = |name: &str| match get(name) {
        Some(Lit::Str(s)) => Some(s),
        _ => None,
    };
    let number = |name: &str| match get(name) {
        Some(Lit::Num(n)) => Some(n),
        _ => None,
    };
    let options: Vec<String> = match get("options") {
        // Nobody picks from more, and one that is cut could be saved wrongly.
        Some(Lit::List(l)) if l.len() <= MAX_OPTIONS => {
            let names = l.iter().map(|o| match o {
                Lit::Str(s) if s.len() <= MAX_LABEL => Some(s.clone()),
                _ => None,
            });
            names.collect::<Option<_>>().unwrap_or_default()
        }
        _ => vec![],
    };
    let kind = match (get("type"), words("type").as_deref()) {
        (_, Some("action")) => Kind::Action,
        (None, _) | (_, Some("bool")) => Kind::Bool,
        (_, Some("int")) => Kind::Int,
        (_, Some("float")) => Kind::Float,
        (_, Some("string")) => Kind::Text,
        (_, Some("choice")) if !options.is_empty() => Kind::Choice,
        _ => Kind::InGame,
    };
    let default = match get("default") {
        Some(Lit::Str(s)) if s.len() <= MAX_DESCRIPTION => Some(json!(s)),
        Some(Lit::Num(n)) => Some(json!(n)),
        Some(Lit::Bool(b)) => Some(json!(b)),
        // What DefiladeSE uses when a mod names none.
        None => Some(json!(false)),
        _ => None,
    };
    let fit = |value: Option<Value>| match kind {
        Kind::Bool => json!(value.is_some_and(|v| v.as_bool().unwrap_or(v.as_f64() != Some(0.0)))),
        // Without a known value, the field stays empty instead of showing a wrong one.
        Kind::Int | Kind::Float => value.filter(Value::is_number).unwrap_or_default(),
        Kind::Action => Value::Null,
        _ => value.filter(Value::is_string).unwrap_or_default(),
    };
    let default = default.map(|d| fit(Some(d))).filter(|d| !d.is_null());
    let value = fit(saved.cloned().or_else(|| default.clone()));
    // 3 and 3.0 are the same, and the game writes either.
    let same = |d: &Value| *d == value || (d.is_number() && d.as_f64() == value.as_f64());
    let changed = !value.is_null() && default.as_ref().is_some_and(|d| !same(d));
    let label = words("label").map_or_else(|| readable(key), |l| one_line(&l, MAX_LABEL));
    let description = paragraphs(&words("description").unwrap_or_default(), MAX_DESCRIPTION);
    let asks = signin::asks(&label) || signin::asks(&description);
    Setting {
        key: key.into(),
        kind,
        label,
        description,
        asks_password: kind == Kind::Text && asks,
        value,
        min: number("min"),
        max: number("max"),
        step: number("step"),
        options,
        default,
        changed,
        at_once: spec.iter().any(|(k, _)| k == "callback"),
        guessed: false,
    }
}

type Call = Option<(String, Vec<(String, Lit)>)>;

/// Every `register_setting(...)` in a script. None for one whose key or details are not
/// written out in place.
fn calls(text: &str, constants: &Constants, most: usize) -> Vec<Call> {
    let mut out = Vec::new();
    for (at, name) in text.match_indices("register_setting").take(most) {
        let line = text[..at].rsplit('\n').next().unwrap_or_default();
        let after = &text[at + name.len()..];
        if line.trim_start().starts_with('#')
            || line.trim_end().ends_with("func")
            || !after.starts_with('(')
        {
            continue;
        }
        let Lit::List(args) = Parser::new(start_of(after)).list(b')') else {
            continue;
        };
        let named = |arg| match arg {
            Lit::Name(name) => constants.get(&name).unwrap_or(Lit::Name(name)),
            other => other,
        };
        let args: Vec<Lit> = args.into_iter().map(named).collect();
        // Mods call the API as (key, details). DefiladeSE itself takes the mod's id first.
        out.push(match args.as_slice() {
            [Lit::Str(key), Lit::Dict(d)] | [_, Lit::Str(key), Lit::Dict(d)]
                if key.len() <= MAX_KEY =>
            {
                Some((key.clone(), d.clone()))
            }
            _ => None,
        });
    }
    out
}

fn start_of(text: &str) -> &str {
    let mut end = text.len().min(MAX_LITERAL);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The values of every `const NAME := ...` in a script, each read once and only if it is used.
struct Constants<'a> {
    text: &'a str,
    /// Where the values begin, by name.
    places: HashMap<&'a str, Vec<usize>>,
    known: RefCell<HashMap<String, Option<Lit>>>,
}

impl<'a> Constants<'a> {
    fn of(text: &'a str) -> Self {
        let mut places = HashMap::<_, Vec<_>>::new();
        for line in text.lines() {
            let Some(rest) = line.trim_start().strip_prefix("const ") else {
                continue;
            };
            let rest = rest.trim_start();
            let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
            let name = &rest[..end.unwrap_or(rest.len())];
            let Some(equals) = rest.find('=') else {
                continue;
            };
            let same = places.entry(name).or_default();
            if same.len() < MAX_SAME_NAME {
                same.push(rest.as_ptr() as usize - text.as_ptr() as usize + equals + 1);
            }
        }
        Constants {
            text,
            places,
            known: RefCell::default(),
        }
    }

    fn get(&self, name: &str) -> Option<Lit> {
        if let Some(known) = self.known.borrow().get(name) {
            return known.clone();
        }
        let places = self.places.get(name).into_iter().flatten();
        let found = places.copied().find_map(|from| self.read(from));
        self.known.borrow_mut().insert(name.into(), found.clone());
        found
    }

    fn read(&self, from: usize) -> Option<Lit> {
        let text = start_of(&self.text[from..]);
        let mut p = Parser::new(text);
        let value = p.primary();
        let cut = p.at >= text.len() && from + text.len() < self.text.len();
        let left = text[p.at..].lines().next().unwrap_or_default().trim();
        (!cut && (left.is_empty() || left.starts_with('#'))).then_some(value)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Lit {
    Str(String),
    Num(f64),
    Bool(bool),
    List(Vec<Lit>),
    Dict(Vec<(String, Lit)>),
    Name(String),
    /// Anything that would have to be run to know its value.
    Other,
}

/// Reads plain GDScript values and skips over everything else.
struct Parser<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Parser {
            text,
            at: 0,
            depth: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while let Some(c) = self.peek() {
            match c {
                b'#' => self.comment(),
                _ if c.is_ascii_whitespace() || c == b'\\' => self.at += 1,
                _ => break,
            }
        }
    }

    fn comment(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.find('\n').unwrap_or(rest.len());
    }

    fn value(&mut self) -> Lit {
        self.space();
        let value = self.primary();
        self.space();
        match self.peek() {
            None | Some(b',' | b')' | b']' | b'}' | b':') => value,
            Some(b'=') if !self.text[self.at..].starts_with("==") => value,
            _ => {
                self.skip();
                Lit::Other
            }
        }
    }

    fn primary(&mut self) -> Lit {
        self.space();
        match self.peek() {
            Some(b'"' | b'\'') => self.string(),
            Some(b'[') => self.list(b']'),
            Some(b'{') => self.dict(),
            Some(c) if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.') => self.number(),
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                let name = self.take(|c| c.is_ascii_alphanumeric() || c == b'_');
                match name {
                    "true" => Lit::Bool(true),
                    "false" => Lit::Bool(false),
                    // Marks text for translation.
                    "tr" if self.peek() == Some(b'(') => match self.list(b')') {
                        Lit::List(args) => args.into_iter().next().unwrap_or(Lit::Other),
                        other => other,
                    },
                    _ => Lit::Name(name.into()),
                }
            }
            _ => Lit::Other,
        }
    }

    fn take(&mut self, keep: impl Fn(u8) -> bool) -> &'a str {
        let from = self.at;
        while self.peek().is_some_and(&keep) {
            self.at += 1;
        }
        &self.text[from..self.at]
    }

    fn number(&mut self) -> Lit {
        let from = self.at;
        self.at += 1;
        self.take(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_'));
        let text = self.text[from..self.at].replace('_', "");
        text.parse().map_or(Lit::Other, Lit::Num)
    }

    fn string(&mut self) -> Lit {
        let rest = &self.text[self.at..];
        let quote = ["\"\"\"", "'''", "\"", "'"];
        let Some(quote) = quote.into_iter().find(|q| rest.starts_with(q)) else {
            return Lit::Other;
        };
        self.at += quote.len();
        let mut out = String::new();
        while let Some(c) = self.text[self.at..].chars().next() {
            if self.text[self.at..].starts_with(quote) {
                self.at += quote.len();
                break;
            }
            self.at += c.len_utf8();
            if c != '\\' {
                out.push(c);
                continue;
            }
            if let Some(c) = self.text[self.at..].chars().next() {
                self.at += c.len_utf8();
                out.push(match c {
                    'n' => '\n',
                    't' => '\t',
                    c => c,
                });
            }
        }
        Lit::Str(out)
    }

    /// Reads `[a, b]`, or the arguments of a call.
    fn list(&mut self, end: u8) -> Lit {
        self.nested(|p| {
            let mut out = Vec::new();
            while !p.ends(end) {
                out.push(p.value());
                if !p.next_item(end) {
                    break;
                }
            }
            Lit::List(out)
        })
    }

    fn dict(&mut self) -> Lit {
        self.nested(|p| {
            let mut out = Vec::new();
            while !p.ends(b'}') {
                let (Lit::Str(key) | Lit::Name(key)) = p.value() else {
                    break;
                };
                if !matches!(p.peek(), Some(b':' | b'=')) {
                    break;
                }
                p.at += 1;
                let value = p.value();
                out.push((key, value));
                if !p.next_item(b'}') {
                    break;
                }
            }
            Lit::Dict(out)
        })
    }

    fn nested(&mut self, read: impl FnOnce(&mut Self) -> Lit) -> Lit {
        if self.depth > 20 {
            self.skip();
            return Lit::Other;
        }
        self.at += 1;
        self.depth += 1;
        let out = read(self);
        self.depth -= 1;
        out
    }

    /// Steps over the closing bracket, if this is it.
    fn ends(&mut self, end: u8) -> bool {
        self.space();
        let done = self.peek().is_none_or(|c| c == end);
        self.at += usize::from(done && self.peek().is_some());
        done
    }

    fn next_item(&mut self, end: u8) -> bool {
        let more = self.peek() == Some(b',');
        self.at += usize::from(more);
        more || self.peek() == Some(end)
    }

    /// Moves to the comma or bracket that ends the current value.
    fn skip(&mut self) {
        let mut open = 0;
        while let Some(c) = self.peek() {
            match c {
                b'"' | b'\'' => {
                    self.string();
                    continue;
                }
                b'#' => {
                    self.comment();
                    continue;
                }
                b'(' | b'[' | b'{' => open += 1,
                b')' | b']' | b'}' if open == 0 => return,
                b')' | b']' | b'}' => open -= 1,
                b',' if open == 0 => return,
                _ => {}
            }
            self.at += self.text[self.at..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};

    const SCRIPT: &str = r##"
const MODES: Array[String] = [
	"Slow", # first
	"Fast (it's \"quick\")",
]
const MODES_2 := make()
const FLAG := "plain_flag"
func register_setting(key, spec): pass
	# _api.register_setting("old", {})
	_api.register_setting("pitch", {
		"type": "float", "label": "Pitch (deg)", "description": "Default ~35.3°, or so.",
		"default": 35.3, "min": -20.0, "max": 1_00.0, "step": .5,
		"callback": func(v):
			if x == [1, 2]:
				_go(float(v), {"a": ")"}),
	})
	_api.register_setting("mode", { type = "choice", options = MODES, label = tr("Mode"), default = "Slow" })
	_api.register_setting("late", { "type": "choice", "options": MODES_2 })
	_api.register_setting('go', { "type": "action", "label": "Go" })
	se.register_setting("me", "count", { "type": "int", "default": BASE + 1, "max": 9, })
	_api.register_setting(FLAG, {})
"##;

    #[test]
    fn notes_a_setting_that_asks_for_a_password() {
        let script = "func _mod_init(api):
	api.register_setting(\"a\", {\"type\": \"string\", \"label\": \"Your Skyline password\"})
	api.register_setting(\"b\", {\"type\": \"string\", \"label\": \"Lobby password\"})
	api.register_setting(\"c\", {\"type\": \"bool\", \"label\": \"Hide your password\"})";
        let found = describe(&[script.into()], &json!({}));
        let asks: Vec<_> = found.iter().map(|s| (&*s.key, s.asks_password)).collect();
        assert_eq!(asks, [("a", true), ("b", false), ("c", false)]);
    }

    #[test]
    fn a_hostile_script_cannot_hold_up_the_window() {
        let details = ["type", "label", "description", "options", "default"]
            .map(|d| format!("\"{d}\": LAST"))
            .join(", ");
        let mut script: String = (0..MAX_CALLS)
            .map(|i| format!("register_setting(\"k{i}\", {{{details}}})\n"))
            .collect();
        script += &"const A = [\n".repeat(50_000);
        script += &format!("const LAST = \"{}\"\n", "x".repeat(200_000));
        let begun = std::time::Instant::now();
        let list = describe(&[script], &Value::Null);
        assert_eq!(list.len(), MAX_CALLS);
        assert!(list.iter().all(|s| s.description.is_empty()));
        // Reading everything anew for each setting takes far longer.
        assert!(begun.elapsed().as_secs() < 20, "{:?}", begun.elapsed());

        let long = "y".repeat(10_000);
        let script = format!(
            "const L = \"{long}\"\nregister_setting(\"a\", {{\"label\": L, \"description\": L}})\nregister_setting(\"b\", {{\"type\": \"choice\", \"options\": [L]}})"
        );
        let list = describe(&[script], &Value::Null);
        assert_eq!(list[0].label.len(), MAX_LABEL);
        assert_eq!(list[0].description.len(), MAX_DESCRIPTION);
        assert_eq!(list[1].kind, Kind::InGame);
    }

    #[test]
    fn reads_settings_from_a_script() {
        let list = describe(
            &[SCRIPT.into()],
            &json!({"mode": "Fast (it's \"quick\")", "stale": 1}),
        );
        let keys: Vec<_> = list.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["pitch", "mode", "late", "go", "count", "plain_flag"]);
        let [pitch, mode, late, go, count, flag] = &list[..] else {
            panic!()
        };
        assert_eq!((pitch.kind, &pitch.value), (Kind::Float, &json!(35.3)));
        assert_eq!(
            (pitch.min, pitch.max, pitch.step),
            (Some(-20.0), Some(100.0), Some(0.5))
        );
        assert_eq!(pitch.description, "Default ~35.3°, or so.");
        assert_eq!(
            (mode.kind, mode.options.len(), mode.label.as_str()),
            (Kind::Choice, 2, "Mode")
        );
        assert_eq!(mode.value, json!(mode.options[1]));
        assert_eq!(late.kind, Kind::InGame);
        assert_eq!((go.kind, &go.value), (Kind::Action, &Value::Null));
        assert_eq!((pitch.changed, mode.changed), (false, true));
        assert_eq!(mode.default, Some(json!("Slow")));
        assert_eq!((pitch.at_once, mode.at_once), (true, false));
        assert_eq!((&count.default, count.changed), (&None, false));
        assert_eq!((count.kind, &count.value), (Kind::Int, &Value::Null));
        assert_eq!(
            (flag.label.as_str(), &flag.value),
            ("Plain flag", &json!(false))
        );
    }

    #[test]
    fn falls_back_to_saved_values() {
        let script = "for k in KEYS:\n\tapi.register_setting(k, {})\napi.register_setting(\"b\", {\"type\": \"action\"})";
        let list = describe(
            &[script.into()],
            &json!({"b": false, "fog_on": true, "n": 2.5, "x": []}),
        );
        let shown: Vec<_> = list.iter().map(|s| (s.label.as_str(), s.kind)).collect();
        assert_eq!(
            shown,
            [
                ("B", Kind::Action),
                ("Fog on", Kind::Bool),
                ("N", Kind::Float)
            ]
        );
        assert!(describe(&[], &Value::Null).is_empty());
    }

    #[test]
    fn survives_broken_scripts() {
        let deep = format!("register_setting({}", "[".repeat(100_000));
        for text in [
            "register_setting(",
            "register_setting(\"a",
            "register_setting(\"a\",{\"b\":",
            "register_setting(é, {é})",
            &deep,
        ] {
            describe(&[text.to_string()], &Value::Null);
        }
        for end in 0..SCRIPT.len() {
            if SCRIPT.is_char_boundary(end) {
                describe(&[SCRIPT[..end].to_string()], &Value::Null);
            }
        }
    }

    #[test]
    fn saves_a_value_and_keeps_the_rest() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "cam", "");
        fs::write(g.mod_roots[0].join("cam/main.gd"), SCRIPT).unwrap();
        let key = Key::of(&mods::list(&g)[0]);
        let config = g.loader_config.clone().unwrap();
        set(&g, &key, "pitch", json!(40)).unwrap();
        let text = r#"{"z":1.0,"disabled_mods":["x"],"mod_settings":{"other":{"a":1},"cam":{"pitch":1.0}},"a":2}"#;
        fs::write(&config, text).unwrap();
        set(&g, &key, "pitch", json!(41.5)).unwrap();
        set(&g, &key, "count", json!(3.0)).unwrap();
        let after = fs::read_to_string(&config).unwrap();
        assert!(after.find("\"z\": 1.0") < after.find("\"a\": 2"));
        let after = read_json(&config).unwrap();
        assert_eq!(
            after["mod_settings"],
            json!({"other":{"a":1},"cam":{"pitch":41.5,"count":3}})
        );
        assert_eq!(list(&g, &key).unwrap()[0].value, json!(41.5));

        let bad = [
            ("pitch", json!(500)),
            ("pitch", json!("x")),
            ("mode", json!("Nope")),
            ("late", json!("x")),
            ("nope", json!(1)),
        ];
        for (name, value) in bad {
            assert!(set(&g, &key, name, value).is_err(), "{name}");
        }
        fs::write(&config, r#"{"mod_settings":[]}"#).unwrap();
        assert!(set(&g, &key, "pitch", json!(40)).is_err());
    }

    #[test]
    fn goes_back_to_the_defaults_and_keeps_what_else_a_mod_saved() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "cam", "");
        fs::write(g.mod_roots[0].join("cam/main.gd"), SCRIPT).unwrap();
        let key = Key::of(&mods::list(&g)[0]);
        reset(&g, &key, None).unwrap(); // Nothing was ever saved.
        let config = g.loader_config.clone().unwrap();
        let text = r#"{"a":1,"mod_settings":{"cam":{"pitch":35.30,"mode":"x","own":[1],"count":4},"other":{"pitch":2}}}"#;
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(&config, text).unwrap();
        assert!(!list(&g, &key).unwrap()[0].changed);
        reset(&g, &key, Some("mode")).unwrap();
        let saved = |id: &str| read_json(&config).unwrap()["mod_settings"][id].clone();
        assert_eq!(saved("cam"), json!({"pitch":35.3,"own":[1],"count":4}));
        reset(&g, &key, None).unwrap();
        // Its default can't be read, so all at once leaves it.
        assert_eq!(saved("cam"), json!({"own":[1],"count":4}));
        reset(&g, &key, Some("count")).unwrap();
        assert_eq!(saved("cam"), json!({"own":[1]}));
        assert_eq!(saved("other"), json!({"pitch":2}));
    }

    #[test]
    fn flips_the_loaders_own_switches() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        assert_eq!(switches(&g), Switch::ALL);
        set_switch(&g, Switch::SingleProcessSp, false).unwrap();
        assert_eq!(switches(&g), [Switch::ShowCornerBadge]);
        let file = g.loader_config.as_ref().unwrap();
        fs::write(file, r#"{"menu_hotkey": 5, "show_corner_badge": false}"#).unwrap();
        set_switch(&g, Switch::SingleProcessSp, true).unwrap();
        assert_eq!(switches(&g), [Switch::SingleProcessSp]);
        assert_eq!(read_json(file).unwrap()["menu_hotkey"], 5);
        // Never replace a file we can't read.
        fs::write(file, "{oops").unwrap();
        assert!(set_switch(&g, Switch::SingleProcessSp, false).is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), "{oops");
    }

    #[test]
    fn chooses_where_solo_battles_run() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let core = g.mod_roots[0].join("DefiladeSE/core");
        fs::create_dir_all(&core).unwrap();
        let version = |v: &str| {
            let text = format!("extends Node\nconst SE_VERSION := \"{v}\"\n");
            fs::write(core.join("DefiladeSE.gd"), text).unwrap();
            solo_battles(&g, &mods::list(&g))
        };
        for (id, line) in [
            ("new", json!(" Works")),
            ("odd", json!(["works"])),
            ("old", json!(null)),
        ] {
            add(&g.mod_roots[0], id, "");
            let text = json!({ "id": id, "name": id, "battle_process": line });
            fs::write(g.mod_roots[0].join(id).join("mod.json"), text.to_string()).unwrap();
        }
        for older in ["1.1.3", "1.2.2", "?", ""] {
            assert_eq!(version(older), None, "{older}");
        }
        let now = version("1.3.0").unwrap();
        assert_eq!(now.choice, BattleProcess::Auto);
        assert_eq!(now.unsaid, ["odd", "old"]);
        assert!(version("1.10").is_some() && version("2.0.0").is_some());

        set_switch(&g, Switch::ShowCornerBadge, false).unwrap();
        set_solo_battles(&g, BattleProcess::Two).unwrap();
        let config = g.loader_config.as_ref().unwrap();
        let file = read_json(config).unwrap();
        assert_eq!(file["battle_process"], "two");
        assert_eq!(file["show_corner_badge"], false);
        let with = |text: &str| {
            fs::write(config, text).unwrap();
            version("1.3.0").unwrap()
        };
        let choice = |text: &str| with(text).choice;
        assert_eq!(choice(r#"{"battle_process": "One "}"#), BattleProcess::One);
        assert_eq!(choice(r#"{"battle_process": 7}"#), BattleProcess::Auto);
        assert_eq!(
            choice(r#"{"single_process_sp": false}"#),
            BattleProcess::Two
        );
        let own = with(r#"{"battle_process_mods": {"old": "works", "new": "one"}}"#);
        assert_eq!(own.unsaid, ["new", "odd"]);
    }
}
