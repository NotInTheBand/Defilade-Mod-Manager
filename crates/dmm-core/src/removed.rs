//! Lists what is in `mods_removed`, and puts a mod from there back: one that was removed, or a
//! version that an update replaced.

use crate::{
    check::Trusted,
    ctx,
    extender::EXTENDER_FOLDER,
    game::Game,
    install,
    mods::{self, is_plain_name, sibling, Manifest},
    order,
    scan::{self, Candidate},
    Result,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const FOLDER: &str = "mods_removed";

/// Which one it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// Index into `Game::mod_roots`.
    pub root: usize,
    /// Folder name on disk, with the time in front.
    pub entry: String,
}

#[derive(Debug, Serialize)]
pub struct Removed {
    #[serde(flatten)]
    pub place: Place,
    pub id: String,
    pub name: String,
    pub version: String,
    /// When it went there, in seconds since 1970.
    pub at: u64,
    /// The version of the same mod that is installed now.
    pub installed: Option<String>,
}

/// The time and the name that `mods::retire` puts together.
fn split(entry: &str) -> Option<(u64, &str)> {
    let (time, name) = entry.split_once('-')?;
    Some((time.parse().ok()?, name))
}

/// A mod folder's name, without the time it was removed.
pub(crate) fn own_name(dir: &Path) -> String {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let is_removed = dir.parent().is_some_and(|p| p.ends_with(FOLDER));
    match split(&name) {
        Some((_, own)) if is_removed => own.into(),
        _ => name.into(),
    }
}

/// Every mod in there, the latest first. Leaves out what isn't a mod, because other things the
/// manager took away are kept there too, and links, which only ever led to the real folder.
pub fn list(game: &Game) -> Vec<Removed> {
    let now = mods::list(game);
    let mut found = Vec::new();
    for (root, dir) in game.mod_roots.iter().enumerate() {
        let entries = fs::read_dir(sibling(dir, FOLDER)).into_iter().flatten();
        for e in entries.flatten() {
            let entry = e.file_name().to_string_lossy().into_owned();
            let Some((time, own)) = split(&entry) else {
                continue;
            };
            if own.eq_ignore_ascii_case(EXTENDER_FOLDER) || !is_folder(&e.path()) {
                continue;
            }
            let Ok(m) = Manifest::read(&e.path()) else {
                continue;
            };
            let id = if m.id.is_empty() { own.into() } else { m.id };
            if !install::is_usable(&id) {
                continue;
            }
            let installed = mods::copy_of(&now, &id);
            found.push((
                time,
                Removed {
                    name: if m.name.is_empty() {
                        id.clone()
                    } else {
                        m.name
                    },
                    id,
                    version: m.version,
                    at: time / 1000,
                    installed: installed.map(|o| o.version.clone()),
                    place: Place { root, entry },
                },
            ));
        }
    }
    found.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    found.into_iter().map(|(_, m)| m).collect()
}

fn is_folder(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !m.is_symlink())
}

fn path_of(game: &Game, place: &Place) -> Result<PathBuf> {
    let root = game.mod_roots.get(place.root).filter(|_| {
        // The name comes from the window, so it must not lead anywhere else.
        is_plain_name(&place.entry) && split(&place.entry).is_some_and(|(_, n)| is_plain_name(n))
    });
    let path = root.map(|r| sibling(r, FOLDER).join(&place.entry));
    path.filter(|p| is_folder(p))
        .ok_or_else(|| "That mod is no longer in mods_removed".into())
}

/// What it can do, and how it compares with the installed copy. Changes nothing.
pub fn look(game: &Game, place: &Place) -> Result<Candidate> {
    let path = path_of(game, place)?;
    scan::one(game, &path, &own_name(&path))
}

/// Puts a mod back and returns its name. It starts turned off, or takes the place of the
/// installed version, which goes to `mods_removed` in turn. `trusted` is what the person has
/// approved.
pub fn put_back(game: &Game, place: &Place, trusted: &Trusted) -> Result<String> {
    let from = path_of(game, place)?;
    let found = look(game, place)?;
    install::refuse_unless(trusted, &found.id, &found.name, &found.findings)?;

    let all = mods::list(game);
    let old = mods::copy_of(&all, &found.id);
    let Some(old) = old else {
        let root = &game.mod_roots[place.root];
        let (off, name) = (mods::disabled_dir(root), own_name(&from));
        // It needs a free place to be turned on, too.
        if off.join(&name).exists() || root.join(&name).exists() {
            return Err(format!("The folder \"{name}\" in your mods folder belongs to another mod. Remove or rename that one first."));
        }
        ctx(fs::create_dir_all(&off), "Could not create the mods folder")?;
        ctx(
            fs::rename(&from, off.join(&name)),
            format!("Could not put back \"{}\"", found.name),
        )?;
        return Ok(found.name);
    };
    let target = mods::path_of(game, old);
    install::keep_settings(&target, &from)?;
    order::carry_over(&target, &from)?;
    let kept = mods::retire(&game.mod_roots[old.root], &target)?;
    install::move_or_undo(&from, &target, Some(&kept))
        .map_err(|e| format!("Could not put back \"{}\": {e}", found.name))?;
    Ok(found.name)
}

/// Puts back what an update replaced, while the game runs and couldn't load the new version. Only
/// for a mod that is off, because the game may be using the files of any other.
pub fn undo_update(game: &Game, place: &Place, trusted: &Trusted) -> Result<String> {
    let found = look(game, place)?;
    let all = mods::list(game);
    match mods::copy_of(&all, &found.id) {
        Some(now) if !now.active_folder => put_back(game, place, trusted),
        _ => Err(format!(
            "The version of {} from before is under Put back a mod in Options, for when Defilade is closed.",
            found.name
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::{from_zip, tests::make_zip};
    use crate::mods::tests::game;

    fn zip(dir: &Path, version: &str, script: &str) -> PathBuf {
        let path = dir.join(format!("smoke-{version}.zip"));
        let json = format!(r#"{{"id":"smoke","name":"Smoke","version":"{version}"}}"#);
        make_zip(
            &path,
            &[("smoke/mod.json", &json), ("smoke/main.gd", script)],
        );
        path
    }

    fn state(g: &Game) -> Vec<(String, bool)> {
        let all = mods::list(g).into_iter();
        all.map(|m| (m.version, m.active_folder)).collect()
    }

    fn removed(g: &Game) -> Vec<(String, Option<String>)> {
        let all = list(g).into_iter();
        all.map(|m| (m.version, m.installed)).collect()
    }

    #[test]
    fn goes_back_to_a_version_and_forward_again() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        from_zip(&g, &zip(t.path(), "1", "extends Node")).unwrap();
        mods::set_enabled(&g, 0, "smoke", false, true).unwrap();
        from_zip(&g, &zip(t.path(), "2", "extends Node")).unwrap();
        fs::write(t.path().join("mods/smoke/saved.json"), "{}").unwrap();
        assert_eq!(removed(&g), [("1".into(), Some("2".into()))]);

        let place = list(&g).remove(0).place;
        assert_eq!(put_back(&g, &place, &Trusted::default()).unwrap(), "Smoke");
        // Still on, with what it had saved.
        assert_eq!(state(&g), [("1".into(), true)]);
        assert!(t.path().join("mods/smoke/saved.json").exists());
        assert_eq!(removed(&g), [("2".into(), Some("1".into()))]);
        assert!(put_back(&g, &place, &Trusted::default()).is_err());

        let place = list(&g).remove(0).place;
        put_back(&g, &place, &Trusted::default()).unwrap();
        assert_eq!(state(&g), [("2".into(), true)]);
    }

    #[test]
    fn an_update_is_undone_only_while_the_mod_is_off() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        from_zip(&g, &zip(t.path(), "1", "extends Node")).unwrap();
        from_zip(&g, &zip(t.path(), "2", "extends")).unwrap();
        let place = list(&g).remove(0).place;
        assert_eq!(list(&g)[0].id, "smoke");
        mods::set_enabled(&g, 0, "smoke", false, true).unwrap();
        assert!(undo_update(&g, &place, &Trusted::default()).is_err());
        assert_eq!(state(&g), [("2".into(), true)]);
        mods::set_enabled(&g, 0, "smoke", true, false).unwrap();
        undo_update(&g, &place, &Trusted::default()).unwrap();
        assert_eq!(state(&g), [("1".into(), false)]);
        assert_eq!(removed(&g), [("2".into(), Some("1".into()))]);
    }

    #[test]
    fn a_removed_mod_comes_back_off() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        from_zip(&g, &zip(t.path(), "1", "extends Node")).unwrap();
        mods::set_enabled(&g, 0, "smoke", false, true).unwrap();
        // Without an id of its own, the folder's name counts, not the time in front of it.
        fs::write(t.path().join("mods/smoke/mod.json"), r#"{"version":"1"}"#).unwrap();
        mods::remove(&g, 0, "smoke", true).unwrap();
        assert_eq!(removed(&g), [("1".into(), None)]);

        let place = list(&g).remove(0).place;
        assert_eq!(look(&g, &place).unwrap().id, "smoke");
        fs::create_dir_all(t.path().join("mods/smoke")).unwrap();
        fs::write(t.path().join("mods/smoke/mod.json"), r#"{"id":"other"}"#).unwrap();
        let taken = put_back(&g, &place, &Trusted::default());
        assert!(taken.unwrap_err().contains("another mod"));
        fs::remove_dir_all(t.path().join("mods/smoke")).unwrap();

        put_back(&g, &place, &Trusted::default()).unwrap();
        assert_eq!(state(&g), [("1".into(), false)]);
        assert!(list(&g).is_empty());
    }

    #[test]
    fn asks_about_what_it_can_do() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let script = "func _init():\n\tOS.execute(\"cmd\", [])\n";
        from_zip(&g, &zip(t.path(), "1", script)).unwrap();
        mods::remove(&g, 0, "smoke", false).unwrap();

        let place = list(&g).remove(0).place;
        assert!(put_back(&g, &place, &Trusted::default()).is_err());
        assert!(mods::list(&g).is_empty());
        let mut trusted = Trusted::default();
        trusted.trust("smoke", &look(&g, &place).unwrap().findings);
        put_back(&g, &place, &trusted).unwrap();
        assert_eq!(mods::list(&g).len(), 1);
    }

    #[test]
    fn lists_only_mods_and_stays_in_its_folder() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let bin = t.path().join(FOLDER);
        for (entry, json) in [
            ("5-DefiladeSE", r#"{"id":"example"}"#),
            ("6-dmm_live", r#"{"id":"dmm_live"}"#),
            ("7-broken", "no"),
            ("8-bad", r#"{"id":"../bad"}"#),
            ("mine", r#"{"id":"mine"}"#),
            ("9000-good", r#"{"id":"good"}"#),
        ] {
            fs::create_dir_all(bin.join(entry)).unwrap();
            fs::write(bin.join(entry).join("mod.json"), json).unwrap();
        }
        fs::write(bin.join("10-loose.dll"), "").unwrap();
        let found = list(&g);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name.as_str(), found[0].at), ("good", 9));

        for entry in ["../mods", "1-../mods", "1-..", "mine", "", "11-gone"] {
            let entry = entry.into();
            assert!(look(&g, &Place { root: 0, entry }).is_err());
        }
        let entry = "9000-good".into();
        assert!(look(&g, &Place { root: 7, entry }).is_err());
    }
}
