//! What stays of our helper mods if writing or deleting one was cut short, by a crash, a power cut
//! or a full disk. Such a folder does nothing in the game, but it would show up as a broken mod
//! that the player never installed.

use crate::{closing, developer, game::Game, live, mods, names, numbers, snapshots};
use serde_json::Value;
use std::fs;
use std::path::Path;

/// One of our helper mods. The one that moves keys isn't here, because it holds the player's choices.
pub(crate) struct Helper {
    pub folder: &'static str,
    pub manifest: Value,
    pub scripts: Vec<(&'static str, &'static str)>,
    /// Whether it uses a file with this name for something that changes.
    pub data: fn(&str) -> bool,
}

/// Whether a helper's `mod.json` is one we wrote. DefiladeSE 1.3.0 wants a line about battles in
/// two processes, and versions of this app with and without it have to know each other's helpers.
pub(crate) fn same_manifest(found: &Value, ours: &Value) -> bool {
    let plain = |json: &Value| {
        let marked = mods::works_in_both(json);
        let mut json = json.clone();
        if let Some(all) = json.as_object_mut().filter(|_| marked) {
            all.remove(mods::BATTLE_PROCESS);
        }
        json
    };
    plain(found) == plain(ours)
}

fn helpers() -> Vec<Helper> {
    vec![
        closing::helper(),
        live::helper(),
        names::helper(),
        numbers::helper(),
        developer::helper(),
        snapshots::as_helper(),
        #[cfg(feature = "lobby-mods")]
        crate::lobby::helper(),
    ]
}

impl Helper {
    /// True only if everything in the folder is ours. A script can be cut short, but not beside a
    /// `mod.json`, which is written last. Something else would have done that.
    fn left_this(&self, dir: &Path) -> bool {
        let Ok(mut files) = fs::read_dir(dir) else {
            return false;
        };
        let loads = dir.join("mod.json").exists();
        let ours = |file: fs::DirEntry| {
            let name = file.file_name().to_string_lossy().into_owned();
            // Not a link or a folder: only what we wrote ourselves is deleted.
            if !file.file_type().is_ok_and(|t| t.is_file()) {
                return false;
            }
            if name == "mod.json" {
                return crate::mods::read_json(&file.path())
                    .is_ok_and(|m| same_manifest(&m, &self.manifest));
            }
            if let Some((_, text)) = self.scripts.iter().find(|(script, _)| *script == name) {
                return fs::read(file.path()).is_ok_and(|b| match loads {
                    true => b == text.as_bytes(),
                    false => text.as_bytes().starts_with(&b),
                });
            }
            let name = name.strip_suffix(".tmp").unwrap_or(&name);
            name == "mod.json" || (self.data)(name)
        };
        files.all(|file| file.is_ok_and(ours))
    }

    fn is_whole(&self, dir: &Path) -> bool {
        let whole = |(name, text): &(&str, &str)| {
            fs::metadata(dir.join(name)).is_ok_and(|m| m.len() == text.len() as u64)
        };
        dir.join("mod.json").is_file() && self.scripts.iter().all(whole)
    }
}

/// Whether a folder in `mods` is a helper of ours that isn't complete. It may be deleted.
pub(crate) fn is_one(dir: &Path) -> bool {
    let name = dir.file_name().unwrap_or_default();
    // Asked for every mod, so nothing is put together for the others.
    if !name.to_string_lossy().starts_with("dmm_") {
        return false;
    }
    let helpers = helpers();
    let helper = helpers.iter().find(|h| name == h.folder);
    helper.is_some_and(|h| h.left_this(dir) && !h.is_whole(dir))
}

/// Only while no game with mods runs or starts. A failure doesn't matter, because `mods::list`
/// leaves them out as well.
pub(crate) fn clear(game: &Game) {
    let Some(root) = game.mod_roots.first() else {
        return;
    };
    for helper in helpers() {
        let dir = root.join(helper.folder);
        if is_one(&dir) {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::game;

    /// With or without the line for DefiladeSE 1.3.0, a helper is ours, whichever version wrote it.
    #[test]
    fn knows_helpers_with_and_without_the_line_about_two_processes() {
        for helper in helpers() {
            let mut other = helper.manifest.clone();
            let all = other.as_object_mut().unwrap();
            if all.remove(mods::BATTLE_PROCESS).is_none() {
                all.insert(mods::BATTLE_PROCESS.into(), "works".into());
            }
            assert!(same_manifest(&other, &helper.manifest));
            assert!(same_manifest(&helper.manifest, &other));
            other[mods::BATTLE_PROCESS] = "else".into();
            assert!(!same_manifest(&other, &helper.manifest));
            other[mods::BATTLE_PROCESS] = "works".into();
            other["name"] = "Else".into();
            assert!(!same_manifest(&other, &helper.manifest));
        }
    }

    /// Every state that a cut while writing or deleting can leave.
    #[test]
    fn what_a_cut_leaves_is_no_mod_and_goes_away() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for helper in helpers() {
            let dir = g.mod_roots[0].join(helper.folder);
            let (first, text) = helper.scripts[0];
            let cuts: [&dyn Fn(); 5] = [
                &|| {},
                &|| fs::write(dir.join(first), "").unwrap(),
                &|| fs::write(dir.join(first), &text.as_bytes()[..100]).unwrap(),
                // Deleting began with the script.
                &|| fs::write(dir.join("mod.json"), helper.manifest.to_string()).unwrap(),
                &|| {
                    fs::write(dir.join(first), text).unwrap();
                    fs::write(dir.join("mod.json.tmp"), "{\"id").unwrap();
                },
            ];
            for cut in cuts {
                fs::create_dir_all(&dir).unwrap();
                cut();
                assert!(mods::list(&g).is_empty(), "{}", helper.folder);
                clear(&g);
                assert!(!dir.exists(), "{}", helper.folder);
            }
        }
    }

    #[test]
    fn anything_else_with_such_a_name_stays_and_shows() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for helper in helpers() {
            let dir = g.mod_roots[0].join(helper.folder);
            let (first, text) = helper.scripts[0];
            for (name, holds) in [
                (first, format!("{text}\n")),
                (first, "OS.execute(\"x\")".into()),
                ("mod.json", "{\"id\": \"mine\"}".into()),
                ("notes.txt", String::new()),
            ] {
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join(name), holds).unwrap();
                clear(&g);
                assert_eq!(mods::list(&g).len(), 1, "{} {name}", helper.folder);
                fs::remove_dir_all(&dir).unwrap();
            }
            // A whole one is taken out by the module it belongs to, which may still need it.
            fs::create_dir_all(&dir).unwrap();
            for (name, text) in &helper.scripts {
                fs::write(dir.join(name), text).unwrap();
            }
            fs::write(dir.join("mod.json"), helper.manifest.to_string()).unwrap();
            clear(&g);
            assert!(
                dir.is_dir() && mods::list(&g).is_empty(),
                "{}",
                helper.folder
            );
            fs::remove_dir_all(&dir).unwrap();
        }
    }
}
