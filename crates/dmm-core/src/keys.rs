//! Gives a mod's action another key, without touching the mod.
//!
//! A mod's keys are written in its scripts. DefiladeSE keeps them in a list while the game
//! runs, so a small helper mod can change them there. The helper is ours, exists only while
//! there are moved keys, and `mods::list` leaves it out. It holds the moves itself, by mod
//! and action, so they survive an update of the mod and go unused once the mod is gone.

use crate::{
    ctx,
    game::Game,
    mods::{self, read_json},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

/// Also its id. `install` refuses a mod that calls itself this.
pub(crate) const FOLDER: &str = "dmm_keys";
const SCRIPT: &str = include_str!("../helper/main.gd");
const PLAN: &str = "plan.json";
/// The keys on offer: ones without a use while typing, in the game, or in what runs with it.
pub(crate) const OFFERED: [&str; 10] = [
    "F1", "F2", "F5", "F6", "F7", "Insert", "Home", "End", "PageUp", "PageDown",
];
/// Keys that are never on offer, with who uses them for what. The game's are its defaults, from
/// its menu (F3, F11), tried in it (F4, F8, F11) and read in v0.1.275 (F10). A mod on F11 stops it going fullscreen.
/// F12 is Steam's default.
pub(crate) const USED: [(&str, &str); 7] = [
    ("F3", "Defilade uses to show the frame time"),
    ("F4", "Defilade uses to hide what it shows over your units"),
    ("F8", "Defilade uses for its tilt-shift view"),
    ("F9", "DefiladeSE uses for its mod menu"),
    ("F10", "Defilade uses to change the lighting"),
    ("F11", "Defilade uses for fullscreen"),
    ("F12", "Steam uses for screenshots"),
];

/// Every key we know by name.
pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    OFFERED.into_iter().chain(USED.map(|(key, _)| key))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub mod_id: String,
    pub action: String,
    /// The names and the old key are only there to show the person.
    pub mod_name: String,
    pub label: String,
    pub from: String,
    pub to: String,
}

fn folder(game: &Game) -> Option<PathBuf> {
    Some(game.mod_roots.first()?.join(FOLDER))
}

fn manifest() -> serde_json::Value {
    json!({
        "id": FOLDER,
        "name": "Moved keys",
        "version": "1",
        "author": "Defilade Mod Management",
        "description": "Gives other mods the keys you chose in Defilade Mod Management.",
        "entry": "main.gd",
        (mods::BATTLE_PROCESS): "works",
    })
}

/// True only for exactly what we wrote. Anything else with this name has to stay visible.
pub(crate) fn is_ours(dir: &Path) -> bool {
    let known = |e: fs::DirEntry| {
        let name = e.file_name();
        ["mod.json", "main.gd", PLAN].iter().any(|n| name == *n)
    };
    dir.file_name().is_some_and(|n| n == FOLDER)
        && fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(known)))
        && fs::read_to_string(dir.join("main.gd")).is_ok_and(|s| s == SCRIPT)
        && read_json(&dir.join("mod.json"))
            .is_ok_and(|m| crate::leftovers::same_manifest(&m, &manifest()))
}

/// Every moved key.
pub fn moves(game: &Game) -> Vec<Move> {
    let plan = folder(game).and_then(|dir| read_json(&dir.join(PLAN)).ok());
    let moves = plan.and_then(|mut p| serde_json::from_value(p["moves"].take()).ok());
    let mut moves: Vec<Move> = moves.unwrap_or_default();
    // Also the ones on a key that is no longer on offer: the person decides about those.
    moves.retain(|m| names().any(|k| k == m.to));
    moves
}

/// The moves that count now. The helper can be switched off in the F9 menu, like any mod.
pub(crate) fn active(game: &Game) -> Vec<Move> {
    if mods::switched_off_in_game(game).iter().any(|d| d == FOLDER) {
        return vec![];
    }
    moves(game)
}

pub(crate) fn set(game: &Game, new: Move) -> Result<()> {
    if !OFFERED.contains(&new.to.as_str()) {
        return Err("That key can't be used here".into());
    }
    let mut moves = moves(game);
    let same = |m: &Move| m.mod_id == new.mod_id && m.action == new.action;
    let old = moves.iter().position(same).map(|i| moves.remove(i));
    let from = old.map_or(new.from.clone(), |m| m.from);
    if from != new.to {
        moves.push(Move { from, ..new });
    }
    write(game, &moves)
}

pub fn undo(game: &Game, mod_id: &str, action: &str) -> Result<()> {
    let mut moves = moves(game);
    moves.retain(|m| m.mod_id != mod_id || m.action != action);
    write(game, &moves)
}

/// This helper stays in place between games, unlike the others. So one that an older version of the
/// app wrote gets what `manifest` says now.
pub(crate) fn renew(game: &Game) -> Result<()> {
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        return Ok(());
    };
    let file = dir.join("mod.json");
    if read_json(&file).is_ok_and(|m| m == manifest()) {
        return Ok(());
    }
    write_json(&file, &manifest(), "Could not renew the keys")
}

fn write(game: &Game, moves: &[Move]) -> Result<()> {
    let what = "Could not change the keys";
    let dir = folder(game).ok_or("No mod folder found")?;
    if dir.exists() && !is_ours(&dir) {
        // From another version of the app, or not ours at all. Either way it is kept.
        mods::retire(&game.mod_roots[0], &dir)?;
    }
    if moves.is_empty() {
        return match dir.exists() {
            true => ctx(fs::remove_dir_all(&dir), what),
            false => Ok(()),
        };
    }
    ctx(fs::create_dir_all(&dir), what)?;
    // The plan first: without a mod.json the folder does nothing yet.
    write_json(&dir.join(PLAN), &json!({ "moves": moves }), what)?;
    ctx(fs::write(dir.join("main.gd"), SCRIPT), what)?;
    write_json(&dir.join("mod.json"), &manifest(), what)?;
    mods::switch_on_in_game(game, FOLDER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::game;

    #[test]
    fn a_helper_from_an_older_version_is_renewed() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        renew(&g).unwrap();
        assert!(!folder(&g).unwrap().exists());
        set(&g, to("F7")).unwrap();
        let file = folder(&g).unwrap().join("mod.json");
        // With the line about two processes or without it, whichever isn't what we write now.
        let mut other = manifest();
        let all = other.as_object_mut().unwrap();
        if all.remove(mods::BATTLE_PROCESS).is_none() {
            all.insert(mods::BATTLE_PROCESS.into(), "works".into());
        }
        write_json(&file, &other, "").unwrap();
        renew(&g).unwrap();
        assert_eq!(read_json(&file).unwrap(), manifest());
        assert_eq!(moves(&g).len(), 1);

        // Somebody else's stays as it is.
        fs::write(&file, r#"{"id":"dmm_keys","entry":"other.gd"}"#).unwrap();
        renew(&g).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains("other.gd"));
    }

    fn to(key: &str) -> Move {
        let s = String::from;
        Move {
            mod_id: s("undead"),
            action: s("welcome"),
            mod_name: s("The Undead"),
            label: s("Welcome"),
            from: s("F5"),
            to: s(key),
        }
    }

    #[test]
    fn the_helper_comes_and_goes_with_the_moves() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = g.mod_roots[0].join(FOLDER);
        set(&g, to("F7")).unwrap();
        assert!(is_ours(&dir) && mods::list(&g).is_empty());
        // A second move remembers the mod's own key, and going back to that ends it.
        let again = Move {
            from: "F7".into(),
            ..to("F6")
        };
        set(&g, again).unwrap();
        assert_eq!(moves(&g), [to("F6")]);
        assert!(set(&g, to("Escape")).is_err() && set(&g, to("F11")).is_err());
        set(&g, to("F5")).unwrap();
        assert!(!dir.exists());
        set(&g, to("F7")).unwrap();
        undo(&g, "undead", "welcome").unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn a_mod_posing_as_the_helper_stays_visible_and_is_kept() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = g.mod_roots[0].join(FOLDER);
        for (file, text) in [
            ("main.gd", "extends Node"),
            ("mod.json", r#"{"id":"dmm_keys","entry":"other.gd"}"#),
            ("other.gd", "extends Node"),
        ] {
            set(&g, to("F7")).unwrap();
            assert!(mods::list(&g).is_empty());
            fs::write(dir.join(file), text).unwrap();
            assert_eq!(mods::list(&g).len(), 1, "{file}");
        }
        set(&g, to("F6")).unwrap();
        assert!(is_ours(&dir));
        assert!(t.path().join("mods_removed").is_dir());
    }

    #[test]
    fn switching_the_helper_off_in_the_game_ends_the_moves() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        set(&g, to("F7")).unwrap();
        let config = g.loader_config.clone().unwrap();
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(&config, r#"{"disabled_mods":["dmm_keys"]}"#).unwrap();
        assert!(active(&g).is_empty() && moves(&g).len() == 1);
        set(&g, to("F6")).unwrap();
        assert_eq!(active(&g).len(), 1);
    }

    #[test]
    fn a_move_to_a_key_no_longer_on_offer_is_kept() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        write(&g, &[to("F11")]).unwrap();
        assert_eq!(active(&g), [to("F11")]);
        let other = Move {
            action: "late".into(),
            ..to("F7")
        };
        set(&g, other).unwrap();
        assert_eq!(moves(&g)[0], to("F11"));
        assert!(OFFERED
            .iter()
            .all(|k| USED.iter().all(|(used, _)| k != used)));
    }
}
