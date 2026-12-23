//! Notes for AI assistants, put in the folder of a mod someone is making.
//!
//! Most assistants read `AGENTS.md` by themselves, and `CLAUDE.md` leads the others to it.
//! What DefiladeSE offers is read from the installed version, so the notes fit it. `DEFILADE.md`
//! goes with them and explains how the game is built.

use crate::{ctx, extender, game::Game, Result};
use regex::Regex;
use std::fs;
use std::path::Path;

const NOTES: &str = include_str!("../developer/notes.md");
const FILE: &str = "AGENTS.md";
/// How the game is built, for people's assistants.
pub const GUIDE: &str = include_str!("../developer/game.md");
const GUIDE_FILE: &str = "DEFILADE.md";
const POINTER: (&str, &str) = ("CLAUDE.md", "@AGENTS.md\n");

/// Whether `write` made this file. A person's own file of that name isn't ours.
pub(crate) fn is_ours(name: &str, file: &Path) -> bool {
    let first = NOTES.lines().next().unwrap_or_default();
    let text = || fs::read_to_string(file).unwrap_or_default();
    match name {
        FILE | GUIDE_FILE => text().starts_with(first),
        _ => name == POINTER.0 && text() == POINTER.1,
    }
}

/// Writes the notes. A file of that name that isn't ours is left alone.
pub fn write(game: &Game, dir: &Path) -> Result<()> {
    let what = "Could not write the notes";
    let files = [(FILE, text(game)?), (GUIDE_FILE, GUIDE.into())];
    for (name, _) in &files {
        let file = dir.join(name);
        if fs::symlink_metadata(&file).is_ok_and(|m| !m.is_file() || !is_ours(name, &file)) {
            return Err(format!(
                "This mod already has its own {name}, so nothing was added"
            ));
        }
    }
    for (name, text) in files {
        ctx(fs::write(dir.join(name), text), what)?;
    }
    let (name, text) = POINTER;
    match fs::symlink_metadata(dir.join(name)) {
        Ok(_) => Ok(()),
        Err(_) => ctx(fs::write(dir.join(name), text), what),
    }
}

fn text(game: &Game) -> Result<String> {
    let dir = extender::folder(game)
        .ok_or("Install DefiladeSE first, because the notes are about the version you have")?;
    let read = |file: &str| {
        ctx(
            fs::read_to_string(dir.join(file)),
            "Could not read DefiladeSE",
        )
    };
    let (api, core) = (read("core/DefiladeAPI.gd")?, read("core/DefiladeSE.gd")?);
    let find = |pattern: &str, text: &str| -> Vec<String> {
        let pattern = Regex::new(pattern).expect("a fixed pattern");
        let found = pattern.captures_iter(text);
        found.map(|c| c[1].to_string()).collect()
    };
    let version = find(r#"(?m)^const SE_VERSION := "([\w.-]+)""#, &core);
    let functions = find(r"(?m)^func ([a-z]\w*\(.*\)(?: -> \w+)?):", &api);
    let events = find(r#"(?m)^#\s+"(\w+)"\s+\("#, &api);
    if functions.is_empty() || events.is_empty() {
        return Err("Can't read what this version of DefiladeSE offers".into());
    }
    let functions: Vec<_> = functions.iter().map(|f| format!("- `{f}`")).collect();
    let events: Vec<_> = events.iter().map(|e| format!("`{e}`")).collect();
    Ok(NOTES
        .replace("{guide}", GUIDE_FILE)
        .replace("{version}", version.first().map_or("", |v| v))
        .replace("{functions}", &functions.join("\n"))
        .replace("{events}", &events.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::game;

    #[test]
    fn links_in_the_guide_lead_somewhere() {
        let place = |heading: &str| -> String {
            let kept = |c: &char| c.is_ascii_alphanumeric() || *c == ' ';
            let name: String = heading.chars().filter(kept).collect();
            name.to_lowercase().replace(' ', "-")
        };
        let places: Vec<_> = GUIDE
            .lines()
            .filter_map(|l| l.strip_prefix("## "))
            .collect();
        let places: Vec<_> = places.into_iter().map(place).collect();
        let links = Regex::new(r"\]\(#([^)]+)\)").unwrap();
        let links: Vec<_> = links
            .captures_iter(GUIDE)
            .map(|c| c[1].to_string())
            .collect();
        assert!(!links.is_empty());
        for link in links {
            assert!(places.contains(&link), "no section for #{link}");
        }
    }

    #[test]
    fn writes_what_the_installed_version_offers() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = t.path().join("mine");
        fs::create_dir(&dir).unwrap();
        assert!(write(&g, &dir).unwrap_err().contains("DefiladeSE"));

        let core = g.mod_roots[0].join("DefiladeSE/core");
        fs::create_dir_all(&core).unwrap();
        let api = "# Built-in:\r\n#   \"tick\"   (delta: float)\r\nfunc _init(a) -> void:\r\n\tpass\r\nfunc notify(m: String, d: float = 3.0) -> void:\r\n\tpass\r\n";
        fs::write(core.join("DefiladeAPI.gd"), api).unwrap();
        fs::write(
            core.join("DefiladeSE.gd"),
            "const SE_VERSION := \"1.1.3\"\n",
        )
        .unwrap();
        write(&g, &dir).unwrap();
        let made = fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(made.contains("- `notify(m: String, d: float = 3.0) -> void`\n"));
        assert!(made.contains("DefiladeSE 1.1.3") && made.contains("`api.on`: `tick`."));
        assert!(!made.contains("_init(a)") && !made.contains("{functions}"));

        assert!(made.contains("`DEFILADE.md` beside"));
        assert_eq!(fs::read_to_string(dir.join(GUIDE_FILE)).unwrap(), GUIDE);

        // Ours is renewed, and the person's own are kept.
        fs::write(dir.join("CLAUDE.md"), "mine").unwrap();
        write(&g, &dir).unwrap();
        fs::write(dir.join(FILE), "mine").unwrap();
        assert!(write(&g, &dir).is_err());
        for file in [FILE, "CLAUDE.md"] {
            assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), "mine");
        }
        fs::remove_file(dir.join(FILE)).unwrap();
        fs::write(dir.join(GUIDE_FILE), "mine").unwrap();
        assert!(write(&g, &dir).is_err() && !dir.join(FILE).exists());
    }
}
