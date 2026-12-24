//! Keeps mods from crashing the game while it closes.
//!
//! Godot can crash as it closes if models are left outside the scene, and DefiladeSE 1.1.3
//! doesn't ask mods to clean up then. While a modded game runs, a small helper mod of ours
//! frees what is left once every mod is gone, and names the mod in DefiladeSE's log. `play`
//! puts it in place and the guard takes it out again.

use crate::{
    ctx,
    game::Game,
    leftovers::Helper,
    mods::{self, read_json},
    write_json, Result,
};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

/// Also its id. `install` refuses a mod that calls itself this.
pub(crate) const FOLDER: &str = "dmm_closing";
const SCRIPT: &str = include_str!("../closing/main.gd");

fn folder(game: &Game) -> Option<PathBuf> {
    Some(game.mod_roots.first()?.join(FOLDER))
}

fn manifest() -> serde_json::Value {
    json!({
        "id": FOLDER,
        "name": "Safe closing",
        "version": "1",
        "author": "Defilade Mod Management",
        "description": "Keeps mods from crashing Defilade while it closes. Only here while you play.",
        // The first mod is deleted last, when nothing of the others runs any more.
        "priority": -2_000_000,
        "entry": "main.gd",
        (mods::BATTLE_PROCESS): "works",
    })
}

pub(crate) fn helper() -> Helper {
    Helper {
        folder: FOLDER,
        manifest: manifest(),
        scripts: vec![("main.gd", SCRIPT)],
        data: |_| false,
    }
}

/// True only for exactly what we wrote. Anything else with this name has to stay visible.
pub(crate) fn is_ours(dir: &Path) -> bool {
    let known = |e: fs::DirEntry| ["mod.json", "main.gd"].iter().any(|n| e.file_name() == *n);
    dir.file_name().is_some_and(|n| n == FOLDER)
        && fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(known)))
        && fs::read_to_string(dir.join("main.gd")).is_ok_and(|s| s == SCRIPT)
        && read_json(&dir.join("mod.json"))
            .is_ok_and(|m| crate::leftovers::same_manifest(&m, &manifest()))
}

pub(crate) fn prepare(game: &Game) -> Result<()> {
    let what = "Could not set up safe closing";
    let dir = folder(game).ok_or("No mod folder found")?;
    if is_ours(&dir) {
        return Ok(());
    }
    if dir.exists() {
        // From another version of the app, or not ours at all. Either way it is kept.
        mods::retire(&game.mod_roots[0], &dir)?;
    }
    ctx(fs::create_dir_all(&dir), what)?;
    // Without a mod.json the folder does nothing yet.
    ctx(fs::write(dir.join("main.gd"), SCRIPT), what)?;
    write_json(&dir.join("mod.json"), &manifest(), what)
}

/// It does no harm if it stays, so a failure doesn't matter.
pub(crate) fn clean(game: &Game) {
    if let Some(dir) = folder(game).filter(|d| is_ours(d)) {
        let _ = fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::game;

    #[test]
    fn only_our_own_helper_is_hidden_and_removed() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = g.mod_roots[0].join(FOLDER);
        prepare(&g).unwrap();
        assert!(mods::list(&g).is_empty());
        fs::write(dir.join("main.gd"), "extends Node").unwrap();
        assert_eq!(mods::list(&g).len(), 1);
        clean(&g);
        assert!(dir.is_dir());
        prepare(&g).unwrap();
        assert!(mods::list(&g).is_empty() && t.path().join("mods_removed").is_dir());
        clean(&g);
        assert!(!dir.exists());
    }
}
