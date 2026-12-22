//! Which mods are new since the last game that went well. When a game crashes or freezes,
//! those are the first to try without.
//!
//! This is a hint and no more: all mods run inside one program, so nothing here can tell
//! which of them did it.

use crate::{
    game::Game,
    mods::{self, Mod},
    order::Key,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// The mods that were on, by id, each with a fingerprint of its version and program parts.
pub(crate) type Lineup = BTreeMap<String, String>;

/// What the game loads and runs. Mods keep their own settings and logs beside these, and
/// those change without the mod being any newer.
const PARTS: [&str; 12] = [
    "gd",
    "gdc",
    "gdextension",
    "gdshader",
    "tscn",
    "scn",
    "tres",
    "res",
    "pck",
    "dll",
    "so",
    "dylib",
];
/// Larger files count by their size alone, because this also runs when the window refreshes.
const MAX_READ: u64 = 1024 * 1024;
const MAX_FILES: usize = 5_000;

/// A mod to leave out of the next try.
#[derive(Debug, PartialEq, Serialize)]
pub struct Newest {
    #[serde(flatten)]
    pub key: Key,
    pub name: String,
    /// Not new itself, but it can't load without one that is.
    pub needs_new: bool,
}

pub(crate) fn lineup(game: &Game, mods: &[Mod]) -> Lineup {
    let mut found = Lineup::new();
    for m in mods.iter().filter(|m| m.enabled) {
        // The first copy of a mod is the one that loads.
        found
            .entry(m.id.clone())
            .or_insert_with(|| fingerprint(&mods::path_of(game, m), &m.version));
    }
    found
}

/// The ids in `played` that weren't in `good`, or not in this form.
pub(crate) fn changed(played: &Lineup, good: &Lineup) -> BTreeSet<String> {
    let new = played
        .iter()
        .filter(|(id, print)| good.get(*id) != Some(print));
    new.map(|(id, _)| id.clone()).collect()
}

/// Those of `changed` that are still on and still as they were in that game, and the mods
/// that need them. In load order.
pub(crate) fn still_there(
    game: &Game,
    mods: &[Mod],
    played: &Lineup,
    changed: &BTreeSet<String>,
) -> Vec<Newest> {
    let mut seen = BTreeSet::new();
    let on: Vec<&Mod> = mods
        .iter()
        .filter(|m| m.enabled && seen.insert(&m.id))
        .collect();
    let same =
        |m: &Mod| played.get(&m.id) == Some(&fingerprint(&mods::path_of(game, m), &m.version));
    let new: BTreeSet<&str> = on
        .iter()
        .filter(|m| changed.contains(&m.id) && same(m))
        .map(|m| m.id.as_str())
        .collect();
    let mut out = new.clone();
    loop {
        let before = out.len();
        for m in &on {
            if m.after.iter().any(|id| out.contains(id.as_str())) {
                out.insert(&m.id);
            }
        }
        if out.len() == before {
            break;
        }
    }
    on.into_iter()
        .filter(|m| out.contains(m.id.as_str()))
        .map(|m| Newest {
            key: Key::of(m),
            name: m.name.clone(),
            needs_new: !new.contains(m.id.as_str()),
        })
        .collect()
}

fn fingerprint(dir: &Path, version: &str) -> String {
    let mut files = vec![];
    let (mut dirs, mut seen) = (vec![(String::new(), dir.to_path_buf())], 0);
    'all: while let Some((at, dir)) = dirs.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_FILES {
                break 'all;
            }
            let name = format!("{at}/{}", e.file_name().to_string_lossy());
            // Links aren't followed, so this can't go round in circles.
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push((name, e.path())),
                Ok(t) if t.is_file() && is_part(&name) => files.push((name, e.path())),
                _ => {}
            }
        }
    }
    files.sort();
    let mut all = Sha256::new();
    all.update(Sha256::digest(version));
    for (name, path) in files {
        all.update(Sha256::digest(name));
        let size = fs::metadata(&path).map_or(0, |m| m.len());
        all.update(size.to_le_bytes());
        if size <= MAX_READ {
            all.update(Sha256::digest(fs::read(path).unwrap_or_default()));
        }
    }
    all.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn is_part(name: &str) -> bool {
    let kind = name.rsplit_once('.').map(|(_, kind)| kind.to_lowercase());
    kind.is_some_and(|k| PARTS.contains(&k.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};

    #[test]
    fn only_a_mods_own_parts_make_it_new() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b", "c", "d"] {
            add(&g.mod_roots[0], id, "");
            fs::write(g.mod_roots[0].join(id).join("main.gd"), "one").unwrap();
        }
        let dir = |id: &str| g.mod_roots[0].join(id);
        let good = lineup(&g, &mods::list(&g));
        // Settings, a log and a place in the load order aren't a newer mod.
        fs::write(dir("a").join("state.json"), "{}").unwrap();
        fs::write(dir("a").join("a.log"), "x").unwrap();
        let json = fs::read_to_string(dir("a").join("mod.json")).unwrap();
        let moved = json.replacen('{', "{\"priority\": 7,", 1);
        fs::write(dir("a").join("mod.json"), moved).unwrap();
        // The same size, so only the contents tell.
        fs::write(dir("b").join("main.gd"), "two").unwrap();
        fs::create_dir(dir("c").join("deep")).unwrap();
        fs::write(dir("c").join("deep/Pack.PCK"), "").unwrap();
        fs::remove_dir_all(dir("d")).unwrap();
        add(&g.mod_roots[0], "e", "");
        let now = lineup(&g, &mods::list(&g));
        let new: Vec<_> = changed(&now, &good).into_iter().collect();
        assert_eq!(new, ["b", "c", "e"]);
    }

    #[test]
    fn takes_along_what_needs_a_new_mod() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "base", "");
        add(&g.mod_roots[0], "addon", "\"base\"");
        add(&g.mod_roots[0], "more", "\"addon\"");
        add(&g.mod_roots[0], "other", "");
        let mods = mods::list(&g);
        let played = lineup(&g, &mods);
        let new = BTreeSet::from(["base".to_string()]);
        let found = |mods: &[Mod]| -> Vec<(String, bool)> {
            let found = still_there(&g, mods, &played, &new).into_iter();
            found.map(|n| (n.name, n.needs_new)).collect()
        };
        let expected = [("base", false), ("addon", true), ("more", true)];
        assert_eq!(found(&mods), expected.map(|(n, b)| (n.to_string(), b)));

        // Updated since, which may well have fixed it.
        fs::write(g.mod_roots[0].join("base/main.gd"), "fixed").unwrap();
        assert!(found(&mods::list(&g)).is_empty());
    }
}
