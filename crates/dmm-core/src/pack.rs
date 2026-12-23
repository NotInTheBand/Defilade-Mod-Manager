//! Packs a mod into a zip for Nexus Mods, and tries that zip before handing it over.
//!
//! What it finds is only shown. Whether a mod is ready is up to its author.

use crate::{
    check, ctx,
    developer::Config,
    game::Game,
    install,
    mistakes::{self, Mistake},
    mods::{self, is_plain_name, read_json, Manifest, Mod},
    notes, order,
    unpack::{is_safe_name, safe_path, MAX_FILES},
    Result,
};
use regex::Regex;
use serde::Serialize;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use zip::{write::SimpleFileOptions, ZipWriter};

#[derive(Debug, Serialize)]
pub struct Packed {
    pub path: PathBuf,
    pub files: usize,
    /// Files and folders that aren't in the zip.
    pub left_out: Vec<String>,
    pub mistakes: Vec<Mistake>,
}

/// Things that tools, systems and this app leave in a mod's folder.
fn is_leftover(name: &str) -> bool {
    let name = name.to_lowercase();
    let whole = [
        "dmm-source.json",
        "thumbs.db",
        "desktop.ini",
        "__macosx",
        "__pycache__",
    ];
    let ends = [".bak", ".orig", ".log", ".tmp", ".swp", "~"];
    name.starts_with('.')
        || whole.contains(&name.as_str())
        || ends.iter().any(|end| name.ends_with(end))
}

#[derive(Default)]
struct Files {
    /// Within the mod, with `/` between folders.
    take: Vec<(String, PathBuf)>,
    leave: Vec<String>,
}

impl Files {
    fn of(dir: &Path) -> Result<Files> {
        let mut files = Files::default();
        let mut waiting = vec![(dir.to_path_buf(), String::new())];
        while let Some((at, before)) = waiting.pop() {
            let read = "Could not read the mod's folder";
            for e in ctx(fs::read_dir(at), read)? {
                let e = ctx(e, read)?;
                let part = e.file_name().to_string_lossy().into_owned();
                let name = format!("{before}{part}");
                let kind = ctx(e.file_type(), read)?;
                // A link could lead anywhere, such as to the person's own documents.
                let is_note =
                    before.is_empty() && kind.is_file() && notes::is_ours(&part, &e.path());
                if is_leftover(&part) || is_note || !(kind.is_dir() || kind.is_file()) {
                    files.leave.push(name);
                } else if !is_safe_name(&part) {
                    return Err(format!(
                        "Rename {name} first. Some computers can't have a file with that name."
                    ));
                } else if kind.is_dir() {
                    waiting.push((e.path(), format!("{name}/")));
                } else {
                    safe_path(&name)?;
                    files.take.push((name, e.path()));
                }
                if files.take.len() > MAX_FILES {
                    return Err("The mod has too many files".into());
                }
            }
        }
        files.take.sort();
        files.leave.sort();
        Ok(files)
    }
}

/// A name for the zip, such as "my_mod-1.2.0.zip".
pub fn file_name(m: &Mod) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    let name = format!("{}-{}", m.id, m.version).replace(|c| !plain(c), "_");
    format!("{}.zip", name.trim_matches(['-', '.']))
}

/// Writes the zip. `to` is only replaced once the new one has been tried.
pub fn pack(game: &Game, m: &Mod, config: &Config, to: &Path) -> Result<Packed> {
    let what = "Could not make the zip";
    let dir = ctx(mods::path_of(game, m).canonicalize(), "Can't find the mod")?;
    let manifest = Manifest::read(&dir)?;
    if !is_plain_name(&manifest.id) || !is_safe_name(&manifest.id) {
        return Err("Give the mod an \"id\" in mod.json first, such as my_mod".into());
    }
    let parent = to.parent().and_then(|p| p.canonicalize().ok());
    if parent.is_none_or(|p| p.starts_with(&dir)) {
        return Err("Choose a place outside the mod's own folder".into());
    }
    let files = Files::of(&dir)?;
    let mut json = read_json(&dir.join("mod.json"))?;
    let moved = order::as_the_author_had_it(&mut json);

    let part = to.with_extension("zip.part");
    let made = write(&part, &manifest.id, &files, moved.then_some(&json))
        .map_err(|e| format!("{what}: {e}"))
        .and_then(|()| arrives(game, &part, &manifest.id, &files, moved))
        .and_then(|()| ctx(fs::rename(&part, to), what));
    if made.is_err() {
        let _ = fs::remove_file(&part);
    }
    made?;
    Ok(Packed {
        path: to.into(),
        files: files.take.len(),
        mistakes: to_look_at(game, m, &manifest, config, &dir, &files),
        left_out: files.leave,
    })
}

/// `mods/<id>/` also works by hand: unpack the zip into the game's folder.
fn write(to: &Path, id: &str, files: &Files, json: Option<&serde_json::Value>) -> io::Result<()> {
    let mut zip = ZipWriter::new(File::create(to)?);
    for (name, path) in &files.take {
        zip.start_file(format!("mods/{id}/{name}"), SimpleFileOptions::default())?;
        match json.filter(|_| name == "mod.json") {
            Some(json) => zip.write_all(&serde_json::to_vec_pretty(json)?)?,
            None => io::copy(&mut File::open(path)?, &mut zip).map(|_| ())?,
        }
    }
    zip.finish()?.sync_all()
}

/// Unpacks the zip the way it is for players, and compares what comes out.
fn arrives(game: &Game, zip: &Path, id: &str, files: &Files, moved: bool) -> Result<()> {
    let wrong = "The zip came out wrong, so it wasn't saved";
    install::look_at_all(game, zip, |found| {
        let [(dir, m)] = found.mods.as_slice() else {
            return Err(wrong.into());
        };
        if m.id != id {
            return Err(wrong.into());
        }
        for (name, path) in &files.take {
            let same = fs::read(path).ok() == fs::read(dir.join(name)).ok();
            if !same && !(moved && name == "mod.json") {
                return Err(format!(
                    "{name} changed while the mod was being packed. Try again."
                ));
            }
        }
        Ok(())
    })
}

fn to_look_at(
    game: &Game,
    m: &Mod,
    manifest: &Manifest,
    config: &Config,
    dir: &Path,
    files: &Files,
) -> Vec<Mistake> {
    let config = Config {
        mods: vec![m.id.clone()],
        ..config.clone()
    };
    let mut found = mistakes::check(game, &config).mistakes;
    // In the zip, the folder is always called after the id.
    found.retain(|m| !m.text.starts_with("The id is "));
    let mut say = |file: &str, text: String| {
        found.push(Mistake {
            id: m.id.clone(),
            file: file.into(),
            line: None,
            text,
            sure: false,
        });
    };
    for (key, value) in [
        ("version", &manifest.version),
        ("description", &manifest.description),
    ] {
        if value.trim().is_empty() {
            say("mod.json", format!("It has no \"{key}\"."));
        }
    }
    let author = manifest.author.trim();
    // Seen in published mods, or in DefiladeSE's guide.
    let nobody = [
        "you",
        "yourname",
        "your name",
        "local",
        "project",
        "unknown",
    ];
    if author.is_empty() {
        say("mod.json", "It doesn't name its \"author\".".into());
    } else if nobody.contains(&author.to_lowercase().as_str()) {
        say("mod.json", format!("The author is \"{author}\"."));
    }
    for file in written_by_the_mod(files) {
        say(
            &file,
            "The mod writes this file, so it may hold your own settings or progress.".into(),
        );
    }
    for f in check::folder(dir).iter().filter(|f| f.asks) {
        let places = match f.places.is_empty() {
            true => String::new(),
            false => format!(" ({})", f.places.join("; ")),
        };
        say(
            "",
            format!("Players are asked about this first: {}{places}", f.text),
        );
    }
    found
}

/// Files that a script saves with a plain name and that are in the zip.
fn written_by_the_mod(files: &Files) -> Vec<String> {
    let Ok(saves) = Regex::new(r#"\.save_json\(\s*"([^"]+)""#) else {
        return vec![];
    };
    let mut found = Vec::new();
    for (_, path) in files.take.iter().filter(|(name, _)| name.ends_with(".gd")) {
        let text = String::from_utf8_lossy(&fs::read(path).unwrap_or_default()).into_owned();
        for saved in saves.captures_iter(&text) {
            let name = saved[1].to_string();
            if files.take.iter().any(|(n, _)| *n == name) && !found.contains(&name) {
                found.push(name);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mods::tests::{add, game},
        order::Key,
    };

    fn texts(p: &Packed) -> String {
        p.mistakes
            .iter()
            .map(|m| format!("{} {}\n", m.file, m.text))
            .collect()
    }

    #[test]
    fn packs_what_players_need_and_nothing_else() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        add(root, "other", "");
        let dir = root.join("mine");
        fs::create_dir_all(&dir).unwrap();
        let json = r#"{"id":"mine","version":"1.0","priority":7,"author":"you"}"#;
        fs::write(dir.join("mod.json"), json).unwrap();
        fs::create_dir_all(dir.join("icons/.git")).unwrap();
        fs::create_dir_all(dir.join(".godot")).unwrap();
        for (file, text) in [
            (
                "main.gd",
                "extends Node\nfunc a(api): api.save_json(\"own.json\", {})\n",
            ),
            ("own.json", "{}"),
            ("icons/a.svg", "<svg/>"),
            ("old.gd.bak", ""),
            ("dmm-source.json", "{}"),
            // Our notes for an assistant stay out. Ones the author wrote don't.
            ("DEFILADE.md", notes::GUIDE),
            ("CLAUDE.md", "@AGENTS.md\n"),
            ("AGENTS.md", "How I work on this mod"),
        ] {
            fs::write(dir.join(file), text).unwrap();
        }
        // A place in the load order is the person's own choice, not the author's.
        let list = mods::list(&g);
        let of = |id: &str| list.iter().find(|m| m.id == id).unwrap();
        order::set(&g, &[Key::of(of("other")), Key::of(of("mine"))]).unwrap();
        let before = fs::read(dir.join("mod.json")).unwrap();

        let out = tempfile::tempdir().unwrap();
        let to = out.path().join(file_name(of("mine")));
        let packed = pack(&g, of("mine"), &Config::default(), &to).unwrap();
        assert_eq!(packed.files, 5);
        let left = [
            ".godot",
            "CLAUDE.md",
            "DEFILADE.md",
            "dmm-source.json",
            "icons/.git",
            "old.gd.bak",
        ];
        assert_eq!(packed.left_out, left);
        let said = texts(&packed);
        assert!(said.contains("own.json The mod writes this") && said.contains("\"you\""));
        assert_eq!(fs::read(dir.join("mod.json")).unwrap(), before);
        assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);

        let there = tempfile::tempdir().unwrap();
        let new = game(there.path());
        install::from_zip(&new, &to).unwrap();
        let mine = there.path().join("mods_disabled/mine"); // New mods start turned off.
        let json = read_json(&mine.join("mod.json")).unwrap();
        assert_eq!(json["priority"], 7);
        assert!(json.get("dmm_own_priority").is_none());
        assert!(mine.join("icons/a.svg").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_failure_keeps_the_zip_from_last_time() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        add(root, "mine", "");
        let m = &mods::list(&g)[0];
        let inside = root.join("mine/mine.zip");
        assert!(pack(&g, m, &Config::default(), &inside).is_err());

        let out = tempfile::tempdir().unwrap();
        let to = out.path().join("mine.zip");
        fs::write(&to, "last time").unwrap();
        // Windows can't have a file with this name, so a player there couldn't unpack it.
        fs::write(root.join("mine/aux.gd"), "").unwrap();
        assert!(pack(&g, m, &Config::default(), &to).is_err());
        assert_eq!(fs::read_to_string(&to).unwrap(), "last time");
        fs::remove_file(root.join("mine/aux.gd")).unwrap();
        pack(&g, m, &Config::default(), &to).unwrap();
        assert_ne!(fs::read(&to).unwrap(), b"last time");
        assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn packs_a_linked_mod_but_follows_no_link_in_it() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let own = tempfile::tempdir().unwrap();
        add(own.path(), "mine", "");
        let secret = own.path().join("secret.txt");
        fs::write(&secret, "private").unwrap();
        std::os::unix::fs::symlink(&secret, own.path().join("mine/notes.txt")).unwrap();
        fs::create_dir_all(&g.mod_roots[0]).unwrap();
        std::os::unix::fs::symlink(own.path().join("mine"), g.mod_roots[0].join("mine")).unwrap();
        let out = tempfile::tempdir().unwrap();
        let to = out.path().join("mine.zip");
        let packed = pack(&g, &mods::list(&g)[0], &Config::default(), &to).unwrap();
        assert_eq!(packed.left_out, ["notes.txt"]);
    }
}
