//! Program files that turn up or change beside the game while mods run. Windows loads some
//! libraries by name from the folder of the program, so one left there would run at every
//! start of the game, also without mods.
//!
//! `extender::Before` already puts back the files that Defilade itself starts with. This
//! covers the rest, and only tells: the player may have added a file while playing.

use crate::{
    extender,
    game::{Build, Game},
    mods, Result,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What can run, or change what runs. Logs, pictures and settings also turn up beside games,
/// and are harmless.
const KINDS: [&str; 20] = [
    "dll",
    "exe",
    "com",
    "scr",
    "bat",
    "cmd",
    "ps1",
    "vbs",
    "js",
    "lnk",
    "asi",
    "pck",
    "local",
    "manifest",
    "config",
    "gd",
    "gdc",
    "gdextension",
    "dylib",
    "so",
];

type Files = BTreeMap<String, (u64, Option<SystemTime>)>;

/// How it was before a game with mods. The guard keeps this in memory, where mods can't
/// easily change it.
pub(crate) struct Beside {
    files: Files,
    steam_build: Option<String>,
    started: bool,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Changes {
    /// By name, or by the path in the app on Mac.
    pub new: Vec<String>,
    pub different: Vec<String>,
}

fn folders(build: Build) -> &'static [&'static str] {
    match build {
        Build::Windows => &[""],
        Build::Mac => &[
            "Defilade.app/Contents/MacOS/",
            "Defilade.app/Contents/Frameworks/",
        ],
    }
}

fn look(game: &Game) -> Files {
    let mut found = Files::new();
    for folder in folders(game.build) {
        for e in fs::read_dir(game.dir.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            // A folder called `Defilade.exe.local` works like a file here.
            if can_run(&name) && !extender::is_library_name(&name) {
                let about = e.metadata().ok();
                let size = about.as_ref().map_or(0, |m| m.len());
                let time = about
                    .filter(|m| m.is_file())
                    .and_then(|m| m.modified().ok());
                found.insert(format!("{folder}{name}"), (size, time));
            }
        }
    }
    found
}

fn can_run(name: &str) -> bool {
    let kind = name.rsplit_once('.').map(|(_, kind)| kind.to_lowercase());
    kind.is_some_and(|k| KINDS.contains(&k.as_str()))
}

impl Beside {
    pub fn take(game: &Game) -> Beside {
        Beside {
            files: look(game),
            steam_build: game.steam_build(),
            started: false,
        }
    }

    fn same_version(&self, game: &Game) -> bool {
        game.steam_is_done() && game.steam_build() == self.steam_build
    }

    /// Called when the game is first seen. Steam may have updated it until then, but not while it
    /// runs.
    pub fn game_started(&mut self, game: &Game) {
        if !self.same_version(game) {
            *self = Beside::take(game);
        }
        self.started = true;
    }

    /// Nothing if a Steam update before the game started can be why something is different.
    pub fn changes(&self, game: &Game) -> Changes {
        let mut changes = Changes::default();
        if !self.started && !self.same_version(game) {
            return changes;
        }
        for (name, now) in look(game) {
            match self.files.get(&name) {
                None => changes.new.push(name),
                Some(before) if *before != now => changes.different.push(name),
                Some(_) => {}
            }
        }
        changes
    }
}

/// The path of a file named in a report. Mods can write to the report, so it has to be one
/// that `Beside` could have found new, and never one that Defilade needs.
fn path_of(game: &Game, name: &str) -> Option<PathBuf> {
    let (folder, file) = match name.rsplit_once('/') {
        Some((folder, file)) => (format!("{folder}/"), file),
        None => (String::new(), name),
    };
    let known = folders(game.build).contains(&folder.as_str());
    let needed = ["defilade", "defilade.exe", "defilade.pck"];
    let fits = mods::is_plain_name(file)
        && can_run(file)
        && !extender::is_library_name(file)
        && !needed.contains(&file.to_lowercase().as_str());
    (known && fits).then(|| game.dir.join(name))
}

pub(crate) fn is_there(game: &Game, name: &str) -> bool {
    path_of(game, name).is_some_and(|p| p.symlink_metadata().is_ok())
}

/// Moves files to `mods_removed` in the game's folder, which is on the same drive.
pub(crate) fn take_out(game: &Game, names: &[String]) -> Result<()> {
    for name in names.iter().filter(|n| is_there(game, n)) {
        if let Some(path) = path_of(game, name) {
            mods::retire(&game.dir.join("mods"), Path::new(&path))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extender::DLL;
    use crate::mods::tests::{game, mac_game};

    #[test]
    fn notices_only_what_can_run() {
        let t = tempfile::tempdir().unwrap();
        for g in [
            game(&t.path().join("windows")),
            mac_game(&t.path().join("mac")),
        ] {
            let folder = folders(g.build)[0];
            let at = |name: &str| g.dir.join(folder).join(name);
            fs::create_dir_all(at("")).unwrap();
            fs::write(at("steam.dll"), "steam").unwrap();
            fs::write(at("other.dll"), "same").unwrap();
            let before = Beside::take(&g);
            assert_eq!(before.changes(&g), Changes::default());

            for name in ["game.log", "shot.png", "ReShade.ini", "mods.txt", DLL] {
                fs::write(at(name), "x").unwrap();
            }
            assert_eq!(before.changes(&g), Changes::default());

            fs::write(at("VERSION.DLL"), "x").unwrap();
            fs::create_dir(at("Defilade.exe.local")).unwrap();
            fs::write(at("steam.dll"), "changed").unwrap();
            let found = before.changes(&g);
            let named = |n: &str| format!("{folder}{n}");
            assert_eq!(
                found.new,
                [named("Defilade.exe.local"), named("VERSION.DLL")]
            );
            assert_eq!(found.different, [named("steam.dll")]);

            take_out(&g, &found.new).unwrap();
            assert!(!is_there(&g, &found.new[1]) && before.changes(&g).new.is_empty());
            let kept = fs::read_dir(g.dir.join("mods_removed")).unwrap().count();
            assert_eq!(kept, 2);
        }
    }

    #[test]
    fn a_steam_update_is_no_reason_to_warn() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("steamapps/common/Defilade"));
        fs::create_dir_all(&g.dir).unwrap();
        let steam = |state: u32, build: u32| {
            let acf = format!("\"StateFlags\"\t\t\"{state}\"\n\"buildid\"\t\t\"{build}\"\n");
            fs::write(t.path().join("steamapps/appmanifest_5246700.acf"), acf).unwrap();
        };
        steam(4, 1);
        let before = Beside::take(&g);
        fs::write(g.dir.join("new.dll"), "x").unwrap();
        for (state, build) in [(1026, 1), (4, 2)] {
            steam(state, build);
            assert_eq!(before.changes(&g), Changes::default());
        }
        steam(4, 1);
        assert_eq!(before.changes(&g).new, ["new.dll"]);
    }

    #[test]
    fn a_forged_report_cannot_take_out_anything_else() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        fs::create_dir_all(g.dir.join("mods/a")).unwrap();
        for name in [
            "x.dll",
            "game/mods/a/x.dll",
            "game/Defilade.exe",
            "game/save.txt",
        ] {
            fs::write(t.path().join(name), "x").unwrap();
        }
        let outside = t.path().join("x.dll").to_string_lossy().into_owned();
        for bad in [
            "../x.dll",
            "mods/a/x.dll",
            "DEFILADE.EXE",
            "Defilade.exe",
            "save.txt",
            DLL,
            &outside,
        ] {
            assert!(path_of(&g, bad).is_none(), "{bad}");
        }
    }
}
