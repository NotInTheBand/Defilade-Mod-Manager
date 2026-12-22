//! Finds where two mods change the same thing, and which part of each mod does it.
//!
//! A clash is between parts, not whole mods. A part is a setting of the mod, when the
//! change depends on one, so a person can turn off just that and keep the rest.

use crate::game::Game;
use crate::mods::{self, read_json, Mod};
use crate::order::Key;
use crate::script::{self, Act, Touch, When};
use crate::settings::{self, Kind, Setting};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
    /// Switches that turn this part off, best first. Empty if only the whole mod can go.
    pub switches: Vec<Setting>,
    /// Where it is in the mod's files, for mod authors.
    pub places: Vec<String>,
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

struct Read {
    info: Mod,
    touches: Vec<Touch>,
    settings: Vec<Setting>,
}

/// Compares every mod that is on.
pub fn find(game: &Game) -> Report {
    let mut report = Report::default();
    let mut read = Vec::new();
    for info in mods::list(game).into_iter().filter(|m| m.enabled) {
        let dir = mods::path_of(game, &info);
        let files = settings::scripts(&dir);
        let mut touches = script::touches(&files, &|name| dir.join(name).exists());
        let manifest = read_json(&dir.join("mod.json")).unwrap_or_default();
        touches.extend(patches(&dir, &manifest));
        for file in packs(&files, &manifest) {
            report.unread.push(Unread {
                key: Key::of(&info),
                name: info.name.clone(),
                file,
            });
        }
        let settings = settings::list(game, &Key::of(&info)).unwrap_or_default();
        for t in touches.iter_mut().filter(|t| t.act == Act::Key(true)) {
            follow_key_setting(t, &settings);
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
        });
    }
    for (i, a) in read.iter().enumerate() {
        for b in &read[i + 1..] {
            report.clashes.extend(compare(a, b));
        }
    }
    report.clashes.sort_by_key(|c| c.level);
    report
}

/// Some mods have a setting for their key. Then the saved key counts, and changing that
/// setting is all it takes to end a clash.
fn follow_key_setting(touch: &mut Touch, settings: &[Setting]) {
    let key = touch.target.trim_start_matches("key ").to_string();
    let mut keys = settings.iter().filter(|s| s.kind == Kind::Choice);
    let Some(setting) = keys.find(|s| s.options.contains(&key)) else {
        return;
    };
    if let Some(now) = setting.value.as_str() {
        touch.target = format!("key {now}");
        touch.needs.insert([setting.key.clone()].into());
    }
}

/// A part that is switched off right now can't clash.
fn is_on(settings: &[Setting], key: &str) -> bool {
    let setting = settings.iter().find(|s| s.key == key);
    setting.is_none_or(|s| match &s.value {
        Value::Bool(on) => *on,
        // Choices such as "Off" and "Default (Native)".
        Value::String(text) => {
            let text = text.to_lowercase();
            let off = ["off", "none", "default", "vanilla", "disabled"];
            !off.iter().any(|w| text.starts_with(w))
        }
        _ => true,
    })
}

/// The values in the file that `patches` names. DefiladeSE sets them when a match starts.
fn patches(dir: &std::path::Path, manifest: &Value) -> Vec<Touch> {
    let Some(file) = manifest["patches"].as_str().filter(|f| !f.is_empty()) else {
        return vec![];
    };
    // The path is the mod's own text, so it must not lead out of the mod's folder.
    if !std::path::Path::new(file)
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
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

fn compare(a: &Read, b: &Read) -> Vec<Clash> {
    // One clash for each pair of parts, however many values they both change.
    type Groups = Vec<BTreeSet<String>>;
    type Pair = (Level, Groups, Groups, bool, u8);
    let mut found: BTreeMap<Pair, [BTreeSet<String>; 4]> = BTreeMap::new();
    for x in &a.touches {
        for y in b.touches.iter().filter(|y| y.target == x.target) {
            let Some((level, winner, by_order)) = judge(x, y) else {
                continue;
            };
            let needs = |t: &Touch| t.needs.iter().cloned().collect::<Vec<_>>();
            let entry = found.entry((level, needs(x), needs(y), by_order, winner as u8));
            let [what, in_a, in_b, under] = entry.or_default();
            what.insert(x.target.clone());
            if let (Level::Merge, Act::Swap(p), Act::Swap(q)) = (level, &x.act, &y.act) {
                let shared = |n: &String| p.iter().chain(q).filter(|m| m.0 == *n).count() > 1;
                let bare = p.iter().chain(q).filter(|(n, runs)| !runs && shared(n));
                under.extend(bare.map(|m| m.0.clone()));
            }
            in_a.insert(format!("{}:{}", x.file, x.line));
            in_b.insert(format!("{}:{}", y.file, y.line));
        }
    }
    let part = |m: &Read, needs: Groups, places: BTreeSet<String>| Part {
        key: Key::of(&m.info),
        name: m.info.name.clone(),
        switches: switches(&m.settings, &needs),
        places: places.into_iter().collect(),
    };
    let clashes = found.into_iter().map(|(pair, [what, in_a, in_b, under])| {
        let (level, needs_a, needs_b, order_decides, winner) = pair;
        Clash {
            level,
            parts: [part(a, needs_a, in_a), part(b, needs_b, in_b)],
            what: what.into_iter().collect(),
            winner: match winner {
                0 => Winner::First,
                1 => Winner::Second,
                _ => Winner::Unclear,
            },
            order_decides,
            underneath: under.into_iter().collect(),
        }
    });
    clashes.collect()
}

/// The narrowest switch first: a mod's main switch would turn off everything else too.
fn switches(settings: &[Setting], needs: &[BTreeSet<String>]) -> Vec<Setting> {
    // Where either of two settings is enough, turning off one changes nothing.
    let single = needs.iter().filter(|g| g.len() == 1).flatten();
    let known = single.filter_map(|n| settings.iter().find(|s| s.key == *n));
    let mut out: Vec<Setting> = known.cloned().collect();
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
        (Act::Key(true), Act::Key(true)) => Some((Level::Choose, Winner::First, true)),
        // It takes keys before mods that listen for ones nobody used.
        (Act::Key(true), Act::Key(false)) => Some((Level::Choose, Winner::First, false)),
        (Act::Key(false), Act::Key(true)) => Some((Level::Choose, Winner::Second, false)),
        (Act::Key(false), Act::Key(false)) => Some((Level::Choose, Winner::Second, true)),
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
func _mod_init(api):
	_api = api
	_api.register_setting("god", {"type": "bool", "label": "God mode", "default": true,
		"callback": func(v): god = bool(v)})
	god = bool(_api.get_setting("god", true))
	_api.register_setting("menu_key", {"type": "choice", "options": ["F9", "F10"], "default": "F10"})
	_api.register_hotkey("menu", KEY_F10, "Menu", _toggle)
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
        assert_eq!(key.parts[1].switches[0].key, "menu_key");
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
        // A path out of the mod's folder is not followed.
        fs::write(dir.join("mod.json"), json.replace("p.json", "../b/p.json")).unwrap();
        assert!(find(&g).clashes.is_empty());
    }
}
