//! Finds where two mods change the same thing, and which part of each mod does it.
//!
//! A clash is between parts, not whole mods. A part is a setting of the mod, when the
//! change depends on one, so a person can turn off just that and keep the rest.

use crate::game::Game;
use crate::mods::{self, read_json, Mod};
use crate::order::Key;
use crate::script::{self, Act, Hotkey, Touch, When};
use crate::settings::{self, Kind, Setting};
use crate::{
    choices::{self, Choice},
    keys::{self, Move},
    unpack::holds,
    Result,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// How sure and how bad it is, worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Only one of the two can work.
    Choose,
    /// Both replace the same game script, in ways that can be combined.
    Merge,
    /// Both work, but one has the last word on some values.
    Order,
}

/// Who ends up with their way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Winner {
    First,
    Second,
    /// It depends on what happens in the game.
    Unclear,
}

#[derive(Debug, Clone, Serialize)]
pub struct Part {
    pub key: Key,
    pub name: String,
    /// Settings that turn off just this part, best first. Empty if only the whole mod can go.
    pub switches: Vec<Setting>,
    /// For a clash over a key, if this mod can be given another one.
    pub hotkey: Option<Rebind>,
    /// Where it is in the mod's files, for mod authors.
    pub places: Vec<String>,
}

/// A key that can be changed.
#[derive(Debug, Clone, Serialize)]
pub struct Rebind {
    pub by: Handle,
    /// What the mod says the key does. Can be empty.
    pub label: String,
    pub now: String,
    /// Keys that neither another mod that is on nor the game seems to use.
    pub free: Vec<String>,
}

/// What changes a key: the mod's own setting, or our helper mod.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Handle {
    Setting(String),
    Action(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct Clash {
    pub level: Level,
    /// In load order.
    pub parts: [Part; 2],
    /// What both change, such as `soldier.move_speed`.
    pub what: Vec<String>,
    pub winner: Winner,
    /// Moving one mod after the other would change the winner.
    pub order_decides: bool,
    /// For scripts that can be combined: functions whose script has to go underneath,
    /// because it doesn't run the original. `dev/layers` does the combining.
    pub underneath: Vec<String>,
}

/// A mod whose changes can't all be read.
#[derive(Debug, Clone, Serialize)]
pub struct Unread {
    pub key: Key,
    pub name: String,
    pub file: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub clashes: Vec<Clash>,
    pub unread: Vec<Unread>,
}

/// What was changed to end clashes, all of it undoable.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Changes {
    pub settings: Vec<Choice>,
    pub keys: Vec<Move>,
    /// What else uses a key, for changes to one that is no longer on offer.
    pub used: BTreeMap<&'static str, &'static str>,
}

pub fn changes(game: &Game, choices: &Path) -> Result<Changes> {
    Ok(Changes {
        settings: choices::list(game, choices)?,
        keys: keys::moves(game),
        used: keys::USED.into(),
    })
}

/// Turns off one part of a mod through the mod's own setting. `choices` is the file that
/// remembers it for undoing.
pub fn turn_off(game: &Game, choices: &Path, key: &Key, setting: &str) -> Result<()> {
    let known = settings::list(game, key)?;
    let known = known.iter().find(|s| s.key == setting);
    let off = known.and_then(Setting::off);
    choices::set(
        game,
        choices,
        key,
        setting,
        off.ok_or("That is already off")?,
    )
}

/// Gives one of a mod's actions another key.
pub fn move_key(game: &Game, choices: &Path, key: &Key, by: &Handle, to: &str) -> Result<()> {
    if keys::USED.iter().any(|(used, _)| *used == to) {
        return Err("That key is already used for something else".into());
    }
    let action = match by {
        Handle::Setting(setting) => {
            return choices::set(game, choices, key, setting, to.into());
        }
        Handle::Action(action) => action,
    };
    let read = read_all(game, &mut vec![]);
    let read = read.iter().find(|r| Key::of(&r.info) == *key);
    let read = read.ok_or("That mod is no longer on")?;
    let found = read.touches.iter().find_map(|t| match &t.act {
        Act::Key(Some(h)) if h.action == *action => Some((h, key_name(t))),
        _ => None,
    });
    let (hotkey, from) = found.ok_or("That mod no longer uses this key")?;
    let new = Move {
        mod_id: read.info.id.clone(),
        action: action.clone(),
        mod_name: read.info.name.clone(),
        label: hotkey.label.clone(),
        from,
        to: to.into(),
    };
    keys::set(game, new)
}

struct Read {
    info: Mod,
    touches: Vec<Touch>,
    settings: Vec<Setting>,
    /// Keys it could use, also with other settings than now.
    keys: BTreeSet<String>,
}

/// Compares every mod that is on.
pub fn find(game: &Game) -> Report {
    let mut report = Report::default();
    let read = read_all(game, &mut report.unread);
    for (i, a) in read.iter().enumerate() {
        for b in &read[i + 1..] {
            report.clashes.extend(compare(a, b, &read));
        }
    }
    report.clashes.sort_by_key(|c| c.level);
    report
}

/// Two mods that change the same thing.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shared {
    pub ids: [String; 2],
    /// Starting them the other way round can end differently.
    pub by_order: bool,
}

/// All pairs that share something, whatever comes of it: when one leaves the running game, it puts
/// back what it found when it came, and that can undo what the other did. Keys don't count, because
/// they are each player's own. With the mods in `also`, although they are off.
pub(crate) fn shared(game: &Game, also: &[String]) -> Vec<Shared> {
    let mods = mods::list(game).into_iter();
    let mods = mods.filter(|m| m.enabled || also.contains(&m.id)).collect();
    let read = read_these(game, mods, &mut vec![]);
    let mut out = vec![];
    for (i, a) in read.iter().enumerate() {
        for b in &read[i + 1..] {
            let same = |x: &Touch, y: &Touch| match (&x.act, &y.act) {
                // Both work in any order, but adding first and then doubling comes to something else.
                (Act::Set(_), Act::Set(_)) if x.relative && y.relative => {
                    Some(x.when != When::Asked && y.when != When::Asked)
                }
                (Act::Set(_), Act::Set(_)) => {
                    Some(judge(x, y).is_some_and(|(_, _, by_order)| by_order))
                }
                // Both swap it at the same moment, and then the one that started later comes last.
                (Act::Swap(_), Act::Swap(_)) => Some(true),
                _ => None,
            };
            let all = a.touches.iter().flat_map(|x| {
                let there = b.touches.iter().filter(|y| y.target == x.target);
                there.filter_map(move |y| same(x, y))
            });
            if let Some(by_order) = all.reduce(|a, b| a || b) {
                out.push(Shared {
                    ids: [a.info.id.clone(), b.info.id.clone()],
                    by_order,
                });
            }
        }
    }
    out
}

fn read_all(game: &Game, unread: &mut Vec<Unread>) -> Vec<Read> {
    let on = mods::list(game).into_iter().filter(|m| m.enabled);
    read_these(game, on.collect(), unread)
}

fn read_these(game: &Game, mods: Vec<Mod>, unread: &mut Vec<Unread>) -> Vec<Read> {
    let moves = keys::active(game);
    let mut read = Vec::new();
    for info in mods {
        let dir = mods::path_of(game, &info);
        let files = settings::scripts(&dir);
        let mut touches = script::touches(&files, &|name| holds(&dir, name));
        let manifest = read_json(&dir.join("mod.json")).unwrap_or_default();
        touches.extend(patches(&dir, &manifest));
        for file in packs(&files, &manifest) {
            unread.push(Unread {
                key: Key::of(&info),
                name: info.name.clone(),
                file,
            });
        }
        let settings = settings::list(game, &Key::of(&info)).unwrap_or_default();
        for t in &mut touches {
            follow_key_setting(t, &settings);
            let Act::Key(Some(h)) = &t.act else { continue };
            if let Some(m) = moves
                .iter()
                .find(|m| m.mod_id == info.id && m.action == h.action)
            {
                t.target = key_target(&m.to);
            }
        }
        let keys = touches.iter().filter(|t| matches!(t.act, Act::Key(_)));
        let mut keys: BTreeSet<String> = keys.map(|t| t.target.clone()).collect();
        // Less usual keys aren't followed, so a mention is enough to stay clear of one. A mod
        // that lets the person choose mentions them all.
        let choosable: BTreeSet<String> = settings
            .iter()
            .flat_map(|s| s.options.iter().map(|o| key_target(o)))
            .collect();
        for (_, text) in &files {
            let named = script::keys_named(text).map(|k| key_target(&k));
            keys.extend(named.filter(|k| !script::is_followed(k) && !choosable.contains(k)));
        }
        touches.retain(|t| {
            t.needs
                .iter()
                .all(|g| g.iter().any(|n| is_on(&settings, n)))
        });
        read.push(Read {
            info,
            touches,
            settings,
            keys,
        });
    }
    read
}

/// "PageUp", "PAGEUP" and "Page Up" are the same key.
fn key_target(name: &str) -> String {
    format!("key {}", name.replace(' ', "").to_uppercase())
}

/// The key as the person knows it.
fn key_name(touch: &Touch) -> String {
    let known = keys::names().find(|k| key_target(k) == touch.target);
    let bare = || touch.target.trim_start_matches("key ").to_string();
    known.map_or_else(bare, |k| k.to_string())
}

/// The setting that holds this key, if the mod has one.
fn key_setting<'a>(touch: &Touch, settings: &'a [Setting]) -> Option<&'a Setting> {
    let Act::Key(Some(Hotkey { fixed: false, .. })) = touch.act else {
        return None;
    };
    let mut keys = settings.iter().filter(|s| s.kind == Kind::Choice);
    keys.find(|s| s.options.iter().any(|o| key_target(o) == touch.target))
}

/// Some mods have a setting for their key. Then the saved key counts.
fn follow_key_setting(touch: &mut Touch, settings: &[Setting]) {
    if let Some(now) = key_setting(touch, settings).and_then(|s| s.value.as_str()) {
        touch.target = key_target(now);
    }
}

/// A part that is switched off right now can't clash.
fn is_on(settings: &[Setting], key: &str) -> bool {
    let setting = settings.iter().find(|s| s.key == key);
    setting.is_none_or(Setting::is_on)
}

/// The values in the file that `patches` names. DefiladeSE sets them when a match starts.
pub(crate) fn patches(dir: &std::path::Path, manifest: &Value) -> Vec<Touch> {
    let Some(file) = manifest["patches"].as_str().filter(|f| !f.is_empty()) else {
        return vec![];
    };
    if !holds(dir, file) {
        return vec![];
    }
    let json = read_json(&dir.join(file)).unwrap_or_default();
    let values = json["game_properties"].as_object().into_iter().flatten();
    let touch = |(name, value): (&String, &Value)| Touch {
        target: format!("game.{name}"),
        act: Act::Set(Some(value.to_string().trim_end_matches(".0").to_string())),
        when: When::Once,
        relative: false,
        dead: None,
        needs: BTreeSet::new(),
        file: file.into(),
        line: 0,
    };
    values.map(touch).collect()
}

/// Packs replace whole game files, and the names inside aren't read yet.
fn packs(files: &[(String, String)], manifest: &Value) -> Vec<String> {
    let listed = manifest["packs"].as_array().into_iter().flatten();
    let mut out: Vec<String> = listed
        .filter_map(|p| p.as_str().map(String::from))
        .collect();
    for (name, text) in files {
        if text.contains("load_resource_pack(") || text.contains(".mount_pack(") {
            out.push(name.clone());
        }
    }
    out
}

/// Whether a mod puts files of its own among the game's.
pub(crate) fn has_packs(dir: &Path) -> bool {
    let manifest = mods::read_json(&dir.join("mod.json")).unwrap_or_default();
    !packs(&settings::scripts(dir), &manifest).is_empty()
}

fn compare(a: &Read, b: &Read, all: &[Read]) -> Vec<Clash> {
    #[derive(Default)]
    struct Found<'r> {
        what: BTreeSet<String>,
        touches: [Vec<&'r Touch>; 2],
        winners: BTreeSet<Winner>,
        by_order: bool,
        under: BTreeSet<String>,
    }
    // One clash for each pair of parts, however many values they both change. Each key is one
    // of its own, because the person gives a new key to one action at a time.
    let mut found: BTreeMap<_, Found> = BTreeMap::new();
    for x in &a.touches {
        for y in b.touches.iter().filter(|y| y.target == x.target) {
            let Some((level, winner, by_order)) = judge(x, y) else {
                continue;
            };
            let action = |t: &Touch| match &t.act {
                Act::Key(h) => Some((t.target.clone(), h.as_ref().map(|h| h.action.clone()))),
                _ => None,
            };
            let part = |t: &Touch| (action(t), t.needs.clone());
            let f = found.entry((level, part(x), part(y))).or_default();
            f.what.insert(x.target.clone());
            if let (Level::Merge, Act::Swap(p), Act::Swap(q)) = (level, &x.act, &y.act) {
                let shared = |n: &String| p.iter().chain(q).filter(|m| m.0 == *n).count() > 1;
                let bare = p.iter().chain(q).filter(|(n, runs)| !runs && shared(n));
                f.under.extend(bare.map(|m| m.0.clone()));
            }
            f.touches[0].push(x);
            f.touches[1].push(y);
            f.winners.insert(winner);
            f.by_order |= by_order;
        }
    }
    let clashes = found.into_iter().map(|((level, ..), f)| Clash {
        level,
        parts: [part(a, &f.touches[0], all), part(b, &f.touches[1], all)],
        what: f.what.into_iter().collect(),
        winner: match f.winners.len() {
            1 => f.winners.into_iter().next().unwrap_or(Winner::Unclear),
            _ => Winner::Unclear,
        },
        order_decides: f.by_order,
        underneath: f.under.into_iter().collect(),
    });
    clashes.collect()
}

/// `touches` are those of one clash, so they all need the same settings.
fn part(m: &Read, touches: &[&Touch], all: &[Read]) -> Part {
    let first = touches[0];
    let places: BTreeSet<_> = touches.iter().map(|t| (&t.file, t.line)).collect();
    let mut switches = switches(&m.settings, &first.needs);
    let hotkey = match &first.act {
        Act::Key(Some(h)) => Some(rebind(m, first, h, all)),
        _ => None,
    };
    if let Some(Rebind {
        by: Handle::Setting(s),
        ..
    }) = &hotkey
    {
        switches.retain(|w| w.key != *s);
    }
    Part {
        key: Key::of(&m.info),
        name: m.info.name.clone(),
        switches,
        hotkey,
        places: places
            .iter()
            .map(|(file, line)| format!("{file}:{line}"))
            .collect(),
    }
}

fn rebind(m: &Read, touch: &Touch, hotkey: &Hotkey, all: &[Read]) -> Rebind {
    let taken = |k: &str| {
        let k = key_target(k);
        keys::USED.iter().any(|(used, _)| key_target(used) == k)
            || all.iter().any(|r| r.keys.contains(&k))
    };
    let free = |k: &String| !taken(k);
    let offered = keys::OFFERED.map(String::from).into_iter();
    let (by, label, free) = match key_setting(touch, &m.settings) {
        Some(s) => {
            let options = s.options.iter().filter(|k| free(k));
            let by = Handle::Setting(s.key.clone());
            (by, s.label.clone(), options.cloned().collect())
        }
        None => {
            let by = Handle::Action(hotkey.action.clone());
            (by, hotkey.label.clone(), offered.filter(free).collect())
        }
    };
    Rebind {
        by,
        label,
        now: key_name(touch),
        free,
    }
}

/// The narrowest switch first: a mod's main switch would turn off everything else too.
fn switches(settings: &[Setting], needs: &script::Needs) -> Vec<Setting> {
    // Where either of two settings is enough, turning off one changes nothing.
    let single = needs.iter().filter(|g| g.len() == 1).flatten();
    let known = single.filter_map(|n| settings.iter().find(|s| s.key == *n));
    let mut out: Vec<Setting> = known.filter(|s| s.off().is_some()).cloned().collect();
    out.sort_by_key(|s| (s.kind != Kind::Bool, s.key.contains("enabled")));
    out
}

/// What happens when both do their thing. `x` belongs to the mod that loads first.
fn judge(x: &Touch, y: &Touch) -> Option<(Level, Winner, bool)> {
    if x.dead.is_some_and(|dead| y.dead == Some(!dead)) {
        return None;
    }
    match (&x.act, &y.act) {
        // Writing the same value twice is no clash.
        (Act::Set(Some(a)), Act::Set(Some(b))) if a == b => None,
        // Adding to a value works for both, one after the other.
        (Act::Set(_), Act::Set(_)) if x.relative && y.relative => None,
        (Act::Set(_), Act::Set(_)) => match (x.when, y.when) {
            // The person pressed a button, so they expect a change.
            (When::Asked, _) | (_, When::Asked) => None,
            // Whoever keeps setting it wins, in any order.
            (When::Always, When::Once) => Some((Level::Order, Winner::First, false)),
            (When::Once, When::Always) => Some((Level::Order, Winner::Second, false)),
            _ => Some((Level::Order, Winner::Second, true)),
        },
        (Act::Swap(a), Act::Swap(b)) => {
            let keeps = |other: &[(String, bool)], (name, original): &(String, bool)| {
                *original || !other.iter().any(|(n, _)| n == name)
            };
            // One of the two has to go on top of the other and still run it.
            let merges = !a.is_empty()
                && !b.is_empty()
                && (b.iter().all(|m| keeps(a, m)) || a.iter().all(|m| keeps(b, m)));
            let level = if merges { Level::Merge } else { Level::Choose };
            Some((level, Winner::Unclear, false))
        }
        // DefiladeSE gives a key to the first mod that asked for it.
        (Act::Key(Some(_)), Act::Key(Some(_))) => Some((Level::Choose, Winner::First, true)),
        // It takes keys before mods that listen for ones nobody used.
        (Act::Key(Some(_)), Act::Key(None)) => Some((Level::Choose, Winner::First, false)),
        (Act::Key(None), Act::Key(Some(_))) => Some((Level::Choose, Winner::Second, false)),
        (Act::Key(None), Act::Key(None)) => Some((Level::Choose, Winner::Second, true)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::game;
    use std::fs;

    const GOD: &str = r#"extends Node
var _api
var god := false
var menu_only := false
var menu_key := KEY_F10
func _mod_init(api):
	_api = api
	_api.register_setting("god", {"type": "bool", "label": "God mode", "default": true,
		"callback": func(v): god = bool(v)})
	god = bool(_api.get_setting("god", true))
	_api.register_setting("menu_key", {"type": "choice", "options": ["F7", "F9", "F10", "F11"], "default": "F10"})
	_api.register_hotkey("menu", menu_key, "Menu", _toggle)
func _toggle():
	menu_only = not menu_only
func _process(_delta):
	for v in _api.get_vehicles():
		if god:
			_protect(v)
		if menu_only:
			v.set("fuel", 1.0)
func _protect(v):
	v.set("burn", 0.0)
	v.set("same", 5)
"#;
    const FIRE: &str = r#"extends Node
var _api
func _mod_init(api):
	_api = api
	_api.register_setting("smoulder", {"type": "bool", "label": "Long fires", "default": true})
	_api.register_hotkey("fire", KEY_F10, "Fire", func(): pass)
func _process(_delta):
	if not bool(_api.get_setting("smoulder", true)):
		return
	for wreck in _api.get_game().get("vehicles"):
		var left = wreck.get("burn") # comment with wreck.set("nothing", 1)
		wreck.set("burn", maxf(24.0, 1.0))
		wreck.set("fuel", 0.0)
		wreck.set("same", 5.0)
"#;

    fn add(g: &Game, id: &str, priority: i64, script: &str) {
        let dir = g.mod_roots[0].join(id);
        fs::create_dir_all(&dir).unwrap();
        let json = format!(r#"{{"id":"{id}","name":"{id}","priority":{priority}}}"#);
        fs::write(dir.join("mod.json"), json).unwrap();
        fs::write(dir.join("main.gd"), script).unwrap();
    }

    #[test]
    fn copes_with_endless_expressions() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g, "god", 1, GOD);
        let many = 40_000;
        for value in [
            format!("{}1{}", "(".repeat(many), ")".repeat(many)),
            format!("{}b", "a.".repeat(many)),
            format!("{}b", "a if b else ".repeat(many)),
            // Short enough to be read, and still far deeper than anybody writes.
            format!("{}b", "a.".repeat(1900)),
            format!("{}b", "a if b else ".repeat(330)),
        ] {
            let long = format!("extends Node\nfunc _process(_d):\n\tvar x = {value}\n");
            add(&g, "fire", 2, &(long + FIRE));
            // What is on the lines of a usual length still counts.
            assert!(!find(&g).clashes.is_empty());
        }
    }

    #[test]
    fn living_and_dead_units_are_kept_apart() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let script = |check: &str, value: u8| {
            format!(
                "extends Node\nfunc _process(_d):\n\tfor v in _api.get_vehicles():\n\t\tif {check}:\n\
                 \t\t\tcontinue\n\t\t_set(v)\nfunc _set(v):\n\tv.set(\"burn\", {value})\n"
            )
        };
        add(&g, "a", 1, &script("bool(v.get(\"dead\"))", 1));
        add(&g, "b", 2, &script("not bool(v.get(\"dead\"))", 2));
        assert!(find(&g).clashes.is_empty());
        add(&g, "b", 2, &script("v == null", 2));
        assert_eq!(find(&g).clashes.len(), 1);
    }

    fn save(g: &Game, settings: &str) {
        let path = g.loader_config.as_ref().unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!(r#"{{"mod_settings":{settings}}}"#)).unwrap();
    }

    #[test]
    fn names_the_parts_that_clash() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g, "god", 1, GOD);
        add(&g, "fire", 2, FIRE);
        let found = find(&g).clashes;
        assert_eq!(found.len(), 2, "{found:#?}");

        // Not `fuel`, which waits for a switch in the mod's own menu, nor the equal value.
        let burn = &found[1];
        assert_eq!(burn.what, ["vehicle.burn"]);
        assert_eq!((burn.level, burn.winner), (Level::Order, Winner::Second));
        let labels = |p: &Part| {
            p.switches
                .iter()
                .map(|s| s.label.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            burn.parts.each_ref().map(labels),
            [["God mode"], ["Long fires"]]
        );

        // Turning off one part, or picking another key, settles it.
        save(&g, r#"{"god":{"god":false,"menu_key":"F9"}}"#);
        assert!(find(&g).clashes.is_empty());
    }

    #[test]
    fn the_first_mod_gets_a_shared_key() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g, "god", 2, GOD);
        add(&g, "fire", 1, FIRE);
        let key = &find(&g).clashes[0];
        assert_eq!(key.what, ["key F10"]);
        assert_eq!((key.level, key.winner), (Level::Choose, Winner::First));
        assert_eq!(key.parts[0].name, "fire");
        let rebind = |p: &Part| p.hotkey.clone().unwrap();
        let [fire, god] = key.parts.each_ref().map(rebind);
        assert_eq!(god.by, Handle::Setting("menu_key".into()));
        // F9 opens DefiladeSE's menu, and F11 is the game's.
        assert_eq!((god.free, god.now.as_str()), (vec!["F7".into()], "F10"));
        assert_eq!(fire.by, Handle::Action("fire".into()));
        assert_eq!((fire.label.as_str(), fire.free.len()), ("Fire", 10));
    }

    #[test]
    fn choices_end_a_clash_survive_an_update_and_can_be_undone() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let file = t.path().join("clashes.json");
        add(&g, "god", 2, GOD);
        add(&g, "fire", 1, FIRE);
        let clashes = || find(&g).clashes;
        let fire = clashes()[0].parts[0].clone();
        let god = clashes()[1].parts[1].clone();

        move_key(&g, &file, &fire.key, &fire.hotkey.unwrap().by, "F6").unwrap();
        assert_eq!(clashes().len(), 1);
        turn_off(&g, &file, &god.key, "god").unwrap();
        assert!(clashes().is_empty());
        assert!(turn_off(&g, &file, &god.key, "god").is_err());

        // New versions of both mods.
        add(&g, "god", 2, &format!("# 2.0\n{GOD}"));
        add(&g, "fire", 1, &format!("# 2.0\n{FIRE}"));
        assert!(clashes().is_empty());

        let made = changes(&g, &file).unwrap();
        assert_eq!((made.keys[0].from.as_str(), made.keys.len()), ("F10", 1));
        assert_eq!(made.settings[0].label, "God mode");
        keys::undo(&g, "fire", "fire").unwrap();
        choices::undo(&g, &file, "god", "god").unwrap();
        assert_eq!(clashes().len(), 2);
        // Back to the mod's own default, not to a saved copy of it.
        assert_eq!(settings::saved(&g, "god", "god").unwrap(), None);
        assert!(choices::undo(&g, &file, "god", "god").is_err());

        // Something changed in the game since then is the person's newer choice.
        turn_off(&g, &file, &god.key, "god").unwrap();
        settings::set(&g, &god.key, "god", true.into()).unwrap();
        assert!(changes(&g, &file).unwrap().settings.is_empty());

        // A key setting: undoing goes back to the first key, however often it changed.
        let by = Handle::Setting("menu_key".into());
        move_key(&g, &file, &god.key, &by, "F7").unwrap();
        assert!(move_key(&g, &file, &god.key, &by, "F11").is_err());
        assert!(move_key(&g, &file, &god.key, &by, "Q").is_err());
        assert_eq!(changes(&g, &file).unwrap().settings[0].shown, "F10");
        move_key(&g, &file, &god.key, &by, "F10").unwrap();
        assert!(changes(&g, &file).unwrap().settings.is_empty());
    }

    fn swap(body: &str) -> String {
        format!(
            "extends Node\nfunc _process(_d):\n\tvar supply = get_node(\"/root/Main/Supply\")\n\
             \tvar s := GDScript.new()\n\ts.source_code = \"\"\"\nextends \"res://supply.gd\"\n\
             {body}\"\"\"\n\tsupply.set_script(s)\n"
        )
    }

    #[test]
    fn tells_which_replaced_scripts_can_be_combined() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let level = |a: &str, b: &str| {
            add(&g, "a", 1, &swap(a));
            add(&g, "b", 2, &swap(b));
            let found = find(&g).clashes;
            assert_eq!(found.len(), 1, "{found:#?}");
            assert_eq!(found[0].what, ["game.supply", "res://supply.gd"]);
            (found[0].level, found[0].underneath.join(" "))
        };
        let fixed = "func cap(team):\n\treturn 99\n";
        let doubled = "func cap(team):\n\treturn super.cap(team) * 2\n";
        let other = "func spacing():\n\treturn 0\n";
        assert_eq!(level(fixed, other), (Level::Merge, String::new()));
        assert_eq!(level(fixed, doubled), (Level::Merge, "cap".into()));
        assert_eq!(level(fixed, fixed), (Level::Choose, String::new()));
    }

    #[test]
    fn compares_listed_values_and_reports_packs() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(
            &g,
            "a",
            1,
            "extends Node\nfunc _mod_init(api):\n\tapi.set_game_prop(\"fog\", true)\n",
        );
        add(&g, "b", 2, "");
        let dir = g.mod_roots[0].join("b");
        let json = r#"{"id":"b","name":"b","priority":2,"patches":"p.json","packs":["x.pck"]}"#;
        fs::write(dir.join("mod.json"), json).unwrap();
        fs::write(dir.join("p.json"), r#"{"game_properties":{"fog":false}}"#).unwrap();
        let report = find(&g);
        assert_eq!(report.clashes[0].what, ["game.fog"]);
        assert_eq!(report.unread[0].file, "x.pck");
        // A path out of the mod's folder is not followed. On Windows, the last two would sign
        // in to someone's server.
        fs::write(
            t.path().join("p.json"),
            r#"{"game_properties":{"fog":false}}"#,
        )
        .unwrap();
        let outside = t.path().join("p.json").to_string_lossy().replace('\\', "/");
        for path in [
            "../b/p.json",
            &outside,
            "//server/p.json",
            r"\\\\server\\p.json",
        ] {
            fs::write(dir.join("mod.json"), json.replace("p.json", path)).unwrap();
            assert!(find(&g).clashes.is_empty(), "{path}");
        }
        // Nor is one in a script, when it asks whether the mod has a file.
        fs::write(dir.join("mod.json"), json).unwrap();
        fs::remove_file(dir.join("p.json")).unwrap();
        let asks = |file: &str| {
            let script = format!("extends Node\nfunc _mod_init(api):\n\tif FileAccess.file_exists(api.resolve_path(\"{file}\")):\n\t\tapi.set_game_prop(\"fog\", false)\n");
            fs::write(dir.join("main.gd"), script).unwrap();
            find(&g).clashes.len()
        };
        assert_eq!((asks("mod.json"), asks(&outside)), (1, 0));
    }
}
