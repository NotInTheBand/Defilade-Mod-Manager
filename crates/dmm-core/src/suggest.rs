//! Guesses where a mod would have to run in an online match, for mods whose author didn't say.
//!
//! This is a suggestion for a person to accept, never a fact, and it comes with its reason. It
//! never suggests that a mod only changes how things look: `script.rs` misses about half of what
//! mods change, so finding nothing proves nothing, and a wrong guess there could let two PCs
//! play different battles without anybody noticing.

use crate::{
    conflicts,
    mods::read_json,
    online::Record,
    script::{self, Act},
    settings,
};
use serde::Serialize;
use std::fs;
use std::path::Path;

/// Places named for one suggestion.
const MAX_PLACES: usize = 3;
const MAX_FILES: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hint {
    pub kind: Kind,
    pub why: Why,
    pub places: Vec<Place>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Only on the PC that works out the battle.
    Host,
    /// The same files on every PC.
    Everyone,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Everyone: a PC without its models has nothing to show.
    BringsModels,
    /// Everyone: soldiers or vehicles run the mod's own script.
    ReplacesUnits,
    /// Host: all that was found changes the battle.
    ChangesBattle,
    /// Unknown: changes the battle and how it looks.
    Mixed,
    /// Unknown: nothing was found that changes the battle, which doesn't prove it.
    NothingFound,
    /// Unknown: there are files nobody can look inside.
    Unread,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Place {
    /// Such as `soldier.hp`, or the name of a model.
    pub what: String,
    pub file: String,
    /// 0 if it isn't about a line.
    pub line: usize,
}

/// `record` is what `online` knows about the mod in this folder.
pub fn suggest(dir: &Path, record: &Record) -> Hint {
    let hint = |kind, why, mut places: Vec<Place>| {
        places.truncate(MAX_PLACES);
        Hint { kind, why, places }
    };
    let models = models(dir);
    if !models.is_empty() {
        return hint(Kind::Everyone, Why::BringsModels, models);
    }
    let files = settings::scripts(dir);
    let mut touches = script::touches(&files, &|name| dir.join(name).is_file());
    let manifest = read_json(&dir.join("mod.json")).unwrap_or_default();
    touches.extend(conflicts::patches(dir, &manifest));
    let (mut units, mut battle, mut looks) = (Vec::new(), Vec::new(), false);
    for t in touches {
        let list = match &t.act {
            Act::Key(_) => continue,
            Act::Swap(_) if is_unit(&t.target) => &mut units,
            _ if is_look(&t.target) => {
                looks = true;
                continue;
            }
            _ if is_battle(&t.target) => &mut battle,
            _ => continue,
        };
        let place = Place {
            what: t.target,
            file: t.file,
            line: t.line,
        };
        if list.iter().all(|p: &Place| p.what != place.what) {
            list.push(place);
        }
    }
    if !units.is_empty() {
        hint(Kind::Everyone, Why::ReplacesUnits, units)
    } else if !record.unread.is_empty() {
        hint(Kind::Unknown, Why::Unread, Vec::new())
    } else if battle.is_empty() {
        hint(Kind::Unknown, Why::NothingFound, Vec::new())
    } else if looks {
        hint(Kind::Unknown, Why::Mixed, battle)
    } else {
        hint(Kind::Host, Why::ChangesBattle, battle)
    }
}

fn models(dir: &Path) -> Vec<Place> {
    const KINDS: [&str; 7] = ["glb", "gltf", "fbx", "obj", "blend", "dae", "mesh"];
    let (mut found, mut dirs, mut seen) = (Vec::new(), vec![dir.to_path_buf()], 0);
    while let Some(at) = dirs.pop() {
        let mut inside: Vec<_> = fs::read_dir(&at).into_iter().flatten().flatten().collect();
        inside.sort_by_key(|e| e.file_name());
        for e in inside {
            seen += 1;
            if seen > MAX_FILES || found.len() >= MAX_PLACES {
                return found;
            }
            let path = e.path();
            let kind = path.extension().unwrap_or_default().to_ascii_lowercase();
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push(path),
                Ok(t) if t.is_file() && KINDS.iter().any(|k| kind == *k) => found.push(Place {
                    what: e.file_name().to_string_lossy().into_owned(),
                    file: crate::check::shown(dir, &path),
                    line: 0,
                }),
                _ => {}
            }
        }
    }
    found
}

/// Soldiers, vehicles and who sits in them, by class, by object or by the script's path.
fn is_unit(target: &str) -> bool {
    matches!(
        target,
        "Soldier" | "Vehicle" | "VehicleCrew" | "soldier" | "vehicle"
    ) || target.starts_with("res://scripts/units/")
        || target.starts_with("res://scripts/vehicles/")
}

fn is_look(target: &str) -> bool {
    target.contains("shader:")
        || target.contains("shadow")
        || target.starts_with("res://scripts/fx/")
}

/// What decides how a battle goes. The values a script of the game keeps for all of its objects
/// don't count, because they are often switches for graphics.
fn is_battle(target: &str) -> bool {
    const PARTS: [&str; 13] = [
        "soldier",
        "vehicle",
        "squad",
        "CommandLayer",
        "game.supply",
        "game.command",
        "game.rts_commander",
        "game.cfg",
        "game.campaign",
        "game.hunt",
        "game.survival",
        "game.winner",
        "game.surrender",
    ];
    let last = target.rsplit('.').next().unwrap_or_default();
    if matches!(last, "visible" | "scale") || last.contains("color") {
        return false;
    }
    let under = |p: &str| {
        let rest = target.strip_prefix(p);
        rest.is_some_and(|r| r.is_empty() || r.starts_with(['.', '[']))
    };
    PARTS.iter().any(|p| under(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online;

    fn of(files: &[(&str, &str)]) -> (Kind, Why) {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("mod.json"), r#"{"id":"a"}"#).unwrap();
        for (name, text) in files {
            fs::write(t.path().join(name), text).unwrap();
        }
        let h = suggest(t.path(), &online::look(t.path()));
        (h.kind, h.why)
    }

    fn script(body: &str) -> String {
        format!("extends Node\nvar _api\nfunc _process(_d):\n\tvar g = _api.get_game()\n{body}")
    }

    #[test]
    fn suggests_only_what_the_files_show() {
        let battle = script("\tfor s in g.soldiers:\n\t\ts.hp = 100.0\n");
        let looks = format!("{battle}\t\ts._casts_shadow = false\n");
        let menu = script("\tg._cam_zoom = 2.0\n");
        let swap = script(
            "\tvar own = load(\"user://x.gd\")\n\tfor s in g.soldiers:\n\t\ts.set_script(own)\n",
        );
        for (files, wanted) in [
            (
                vec![("main.gd", battle.as_str())],
                (Kind::Host, Why::ChangesBattle),
            ),
            (vec![("main.gd", &looks)], (Kind::Unknown, Why::Mixed)),
            (vec![("main.gd", &menu)], (Kind::Unknown, Why::NothingFound)),
            (
                vec![("main.gd", &swap)],
                (Kind::Everyone, Why::ReplacesUnits),
            ),
            (
                vec![("main.gd", &battle), ("ork.GLB", "glTF")],
                (Kind::Everyone, Why::BringsModels),
            ),
            (
                vec![("main.gd", &battle), ("a.gdc", "GDSC")],
                (Kind::Unknown, Why::Unread),
            ),
        ] {
            assert_eq!(of(&files), wanted, "{files:?}");
        }
    }
}
