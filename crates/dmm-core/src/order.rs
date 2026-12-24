//! The order mods load in.
//!
//! DefiladeSE sorts by the `priority` in each `mod.json` (lower first, 100 if there is
//! none), then by id, and then moves a mod's `depends` in front of it. It has no other
//! place to set the order, so changing it means changing `priority`. The mod's own value is
//! kept beside it, which is also how an update knows to carry the chosen one over.

use crate::game::Game;
use crate::{
    mods::{self, read_json, Mod},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

const DEFAULT: i64 = 100;
/// The furthest a mod may be from zero before it is brought closer. A mod that asks for the
/// highest number there is would otherwise leave no room for one after it.
const FURTHEST: i64 = 1 << 40;
/// Our own key in `mod.json`. DefiladeSE ignores keys it doesn't know.
const OWN: &str = "dmm_own_priority";

/// Names one installed copy of a mod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub root: usize,
    pub entry: String,
    pub active_folder: bool,
}

impl Key {
    pub fn of(m: &Mod) -> Key {
        Key {
            root: m.root,
            entry: m.entry.clone(),
            active_folder: m.active_folder,
        }
    }
}

/// `priority` as the loader's `int()` reads it.
pub(crate) fn priority(json: &Value) -> i64 {
    match &json["priority"] {
        Value::Number(n) => n.as_f64().unwrap_or(0.0) as i64,
        Value::String(s) => s.trim().parse::<f64>().unwrap_or(0.0) as i64,
        Value::Bool(b) => i64::from(*b),
        _ => DEFAULT,
    }
}

/// Sorts mods the way the loader does. Ones it can't read go last.
pub(crate) fn sort(mods: Vec<Mod>) -> Vec<Mod> {
    let mut mods = mods;
    mods.sort_by(|a, b| {
        let key = |m: &Mod| (m.problem.is_some(), m.priority);
        key(a)
            .cmp(&key(b))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| (a.root, !a.active_folder).cmp(&(b.root, !b.active_folder)))
    });
    dependencies_first(mods)
}

/// Keeps the given order, except that what a mod needs comes before it.
fn dependencies_first(mods: Vec<Mod>) -> Vec<Mod> {
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for (i, m) in mods.iter().enumerate() {
        by_id.entry(&m.id).or_insert(i);
    }
    let (mut seen, mut done) = (HashSet::new(), Vec::new());
    for start in 0..mods.len() {
        // A stack of (mod, next thing it needs), so a long chain can't overflow.
        let mut stack = Vec::new();
        if seen.insert(start) {
            stack.push((start, 0));
        }
        while let Some((i, next)) = stack.pop() {
            let Some(need) = mods[i].after.get(next) else {
                done.push(i);
                continue;
            };
            stack.push((i, next + 1));
            if let Some(&d) = by_id.get(need.as_str()) {
                if seen.insert(d) {
                    stack.push((d, 0));
                }
            }
        }
    }
    let mut slots: Vec<Option<Mod>> = mods.into_iter().map(Some).collect();
    done.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// Makes the mods load in exactly this order. `wanted` has to name every readable mod.
pub fn set(game: &Game, wanted: &[Key]) -> Result<()> {
    let mods: Vec<Mod> = readable(game);
    let mut sorted = Vec::new();
    for key in wanted {
        sorted.extend(mods.iter().find(|m| Key::of(m) == *key).cloned());
    }
    let unique: HashSet<_> = sorted
        .iter()
        .map(|m| (m.root, &m.entry, m.active_folder))
        .collect();
    if unique.len() != mods.len() || sorted.len() != mods.len() {
        return Err("The mods in the folder have changed. Try again.".into());
    }
    let fixed = dependencies_first(sorted.clone());
    if let Some((early, _)) = sorted
        .iter()
        .zip(&fixed)
        .find(|(a, b)| Key::of(a) != Key::of(b))
    {
        let name = |id: &String| mods.iter().find(|m| m.id == *id).map(|m| m.name.clone());
        let needs: Vec<_> = early.after.iter().filter_map(name).collect();
        return Err(format!(
            "{} needs {}, so it has to load after it.",
            early.name,
            needs.join(", ")
        ));
    }
    write(game, &sorted)
}

/// Puts the mods with these ids first, in this order, and leaves the rest as they were.
pub(crate) fn set_ids(game: &Game, ids: &[&str]) -> Result<()> {
    write(game, &with_ids_first(readable(game), ids))
}

pub(crate) fn with_ids_first(mods: Vec<Mod>, ids: &[&str]) -> Vec<Mod> {
    let mut mods = mods;
    let place = |m: &Mod| ids.iter().position(|id| *id == m.id).unwrap_or(ids.len());
    mods.sort_by_key(place);
    dependencies_first(mods)
}

fn readable(game: &Game) -> Vec<Mod> {
    let mods = mods::list(game).into_iter();
    mods.filter(|m| m.problem.is_none()).collect()
}

/// Changes as few files as it can, since most mods can keep the priority they have.
fn write(game: &Game, sorted: &[Mod]) -> Result<()> {
    let mut last: Option<(i64, &str)> = None;
    for m in sorted {
        let own = m.priority.clamp(-FURTHEST, FURTHEST);
        let priority = match last {
            Some(l) if (own, m.id.as_str()) <= l => l.0 + i64::from(m.id.as_str() <= l.1),
            _ => own,
        };
        if priority != m.priority {
            let path = mods::path_of(game, m).join("mod.json");
            let mut json = read_json(&path)?;
            if json.get(OWN).is_none() {
                json[OWN] = json["priority"].clone();
            }
            json["priority"] = priority.into();
            write_json(
                &path,
                &json,
                format!("Could not change when {} loads", m.name),
            )?;
        }
        last = Some((priority, &m.id));
    }
    Ok(())
}

/// After an update: keeps the priority the person chose for the old version, if they did.
pub(crate) fn carry_over(old: &Path, new: &Path) -> Result<()> {
    let old = read_json(&old.join("mod.json")).unwrap_or_default();
    let path = new.join("mod.json");
    let mut json = read_json(&path)?;
    let what = "Could not keep the mod's place in the load order";
    // A version that is put back can still have the place it had back then.
    let had_place = as_the_author_had_it(&mut json);
    if old.get(OWN).is_none() {
        return match had_place {
            true => write_json(&path, &json, what),
            false => Ok(()),
        };
    }
    json[OWN] = json["priority"].clone();
    json["priority"] = old["priority"].clone();
    write_json(&path, &json, what)
}

/// Takes the person's own place in the load order out of a `mod.json`. False if there is none.
pub(crate) fn as_the_author_had_it(json: &mut Value) -> bool {
    let Some(own) = json.as_object_mut().and_then(|j| j.shift_remove(OWN)) else {
        return false;
    };
    match own {
        Value::Null => json
            .as_object_mut()
            .and_then(|j| j.shift_remove("priority")),
        own => json
            .as_object_mut()
            .and_then(|j| j.insert("priority".into(), own)),
    };
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};

    fn ids(g: &Game) -> Vec<String> {
        mods::list(g).into_iter().map(|m| m.id).collect()
    }

    fn keys(g: &Game, ids: &[&str]) -> Vec<Key> {
        let mods = mods::list(g);
        let key = |id: &&str| Key::of(mods.iter().find(|m| m.id == *id).unwrap());
        ids.iter().map(key).collect()
    }

    #[test]
    fn reorders_without_touching_other_keys() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b", "c", "d"] {
            add(&g.mod_roots[0], id, "");
        }
        mods::set_enabled(&g, 0, "c", true, false).unwrap();
        for want in [
            ["c", "a", "b", "d"],
            ["d", "c", "b", "a"],
            ["a", "b", "c", "d"],
        ] {
            set(&g, &keys(&g, &want)).unwrap();
            assert_eq!(ids(&g), want);
        }
        let json = read_json(&g.mod_roots[0].join("d/mod.json")).unwrap();
        assert_eq!(json["name"], "d");
        assert!(set(&g, &keys(&g, &["a", "b"])).is_err());
        assert!(set(&g, &keys(&g, &["a", "a", "b", "c"])).is_err());
    }

    #[test]
    fn orders_around_a_mod_with_the_highest_priority() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for (id, priority) in [
            ("a", 100),
            ("b", 100),
            ("last", i64::MAX),
            ("first", i64::MIN),
        ] {
            add(&g.mod_roots[0], id, "");
            let json = format!(r#"{{"id":"{id}","priority":{priority}}}"#);
            std::fs::write(g.mod_roots[0].join(id).join("mod.json"), json).unwrap();
        }
        assert_eq!(ids(&g), ["first", "a", "b", "last"]);
        for want in [["last", "b", "a", "first"], ["first", "last", "a", "b"]] {
            set(&g, &keys(&g, &want)).unwrap();
            assert_eq!(ids(&g), want);
        }
    }

    #[test]
    fn dependencies_always_load_first() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "addon", "\"base\"");
        add(&g.mod_roots[0], "base", "\"loop\"");
        add(&g.mod_roots[0], "loop", "\"base\"");
        assert_eq!(ids(&g), ["loop", "base", "addon"]);
        let e = set(&g, &keys(&g, &["addon", "loop", "base"])).unwrap_err();
        assert!(e.starts_with("addon needs base"), "{e}");
        set_ids(&g, &["addon", "base"]).unwrap();
        // Two mods that need each other swap places with whichever is reached first, as in
        // DefiladeSE. What needs them still comes after both.
        assert_eq!(ids(&g), ["base", "loop", "addon"]);
    }

    #[test]
    fn reads_priority_like_the_loader() {
        let p = |s: &str| priority(&serde_json::from_str(s).unwrap());
        assert_eq!(p("{}"), 100);
        assert_eq!(p(r#"{"priority":50.9}"#), 50);
        assert_eq!(p(r#"{"priority":"-5"}"#), -5);
    }

    #[test]
    fn an_update_keeps_only_a_chosen_place() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        for id in ["a", "b", "new"] {
            add(root, id, "");
        }
        carry_over(&root.join("a"), &root.join("new")).unwrap();
        assert!(read_json(&root.join("new/mod.json"))
            .unwrap()
            .get(OWN)
            .is_none());
        set(&g, &keys(&g, &["b", "a", "new"])).unwrap();
        // An update brings a freshly unpacked manifest.
        add(root, "new", "");
        carry_over(&root.join("a"), &root.join("new")).unwrap();
        let json = read_json(&root.join("new/mod.json")).unwrap();
        assert_eq!(
            (json["priority"].as_i64(), &json[OWN]),
            (Some(101), &Value::Null)
        );
    }
}
