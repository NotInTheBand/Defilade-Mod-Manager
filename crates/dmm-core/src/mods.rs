//! Lists mods and turns them on, off or removes them.
//!
//! A mod is off when it sits in `mods_disabled`, next to `mods`. The loader never looks
//! there. DefiladeSE's F9 menu has its own off switch, which is read here too, and cleared
//! when a mod is turned on, so both agree.

use crate::{
    closing, ctx, developer,
    extender::EXTENDER_FOLDER,
    game::Game,
    keys, leftovers, live, names,
    nexus::Source,
    numbers,
    order::{self, Key},
    pages, snapshots,
    text::{one_line, paragraphs},
    write_json, Result,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_JSON: u64 = 16 * 1024 * 1024;
/// Far more than real mods use. Anything longer would only bury the rest of the window.
const MAX_NAME: usize = 100;
/// A folder's name can't be longer on any system.
const MAX_ID: usize = 255;
const MAX_DESCRIPTION: usize = 10_000;
const MAX_NEEDS: usize = 100;

/// The parts of `mod.json` shown to the person. Real mods vary, so anything missing or of
/// an unexpected type is left empty instead of failing the whole mod.
#[derive(Debug, Clone, Default)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub depends: Vec<String>,
    /// The part of `depends` that DefiladeSE reads.
    pub after: Vec<String>,
    pub priority: i64,
    /// Its author says that it works while a battle runs in a second process.
    pub both_processes: bool,
}

impl Manifest {
    pub fn read(mod_dir: &Path) -> Result<Manifest> {
        let json = read_json(&mod_dir.join("mod.json"))?;
        let text = |key: &str| match &json[key] {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        let line = |key: &str| one_line(&text(key), MAX_NAME);
        // Cut the same way everywhere, so that they still match.
        let id = |text: &str| text.chars().take(MAX_ID).collect::<String>();
        let ids = |key: &str| -> Vec<String> {
            let list = json[key].as_array().into_iter().flatten().take(MAX_NEEDS);
            list.filter_map(|v| v.as_str().map(id)).collect()
        };
        // The loader reads `depends`; some mods write `requires` instead.
        let after = ids("depends");
        let mut depends = after.clone();
        depends.extend(ids("requires"));
        Ok(Manifest {
            id: id(&text("id")),
            name: line("name"),
            version: line("version"),
            author: line("author"),
            description: paragraphs(&text("description"), MAX_DESCRIPTION),
            depends,
            after,
            priority: order::priority(&json),
            both_processes: works_in_both(&json),
        })
    }
}

/// The line in `mod.json` that DefiladeSE 1.3.0 looks for before it lets solo battles run in a
/// second process.
pub(crate) const BATTLE_PROCESS: &str = "battle_process";

/// A choice about battles, read as loosely as DefiladeSE does.
pub(crate) fn word(value: &Value) -> String {
    value.as_str().unwrap_or_default().trim().to_lowercase()
}

pub(crate) fn works_in_both(json: &Value) -> bool {
    both(&json[BATTLE_PROCESS]) == Some(true)
}

/// Whether a mod works in both processes, as its author or the player put it. Nothing if they
/// didn't say.
pub(crate) fn both(said: &Value) -> Option<bool> {
    match word(said).as_str() {
        "works" => Some(true),
        "one" => Some(false),
        _ => None,
    }
}

pub(crate) fn read_json(path: &Path) -> Result<Value> {
    parse_file(path, |text| {
        serde_json::from_str(text)
            .or_else(|e| serde_json::from_str(&as_godot_reads(text)).map_err(|_| e))
    })
}

/// Also refuses what Godot lets pass, for telling a mod's author.
pub(crate) fn read_strict_json(path: &Path) -> Result<Value> {
    parse_file(path, |text| serde_json::from_str(text))
}

fn parse_file(path: &Path, parse: fn(&str) -> serde_json::Result<Value>) -> Result<Value> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Read again at every refresh, so a huge one would lock up the app.
    let mut bytes = Vec::new();
    let read = fs::File::open(path).and_then(|f| f.take(MAX_JSON + 1).read_to_end(&mut bytes));
    ctx(read, format!("Could not read {name}"))?;
    if bytes.len() as u64 > MAX_JSON {
        return Err(format!("{name} is too large"));
    }
    let text = String::from_utf8_lossy(&bytes);
    let json = parse(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{name} is not valid: {e}"))?;
    if json.is_object() {
        Ok(json)
    } else {
        Err(format!("{name} is not valid: it should be a JSON object"))
    }
}

/// Godot, and so the loader, takes two slips that the standard doesn't: a comma after the last
/// item, and line breaks inside a text. Without this, a mod that loads would be shown as
/// broken, and the check wouldn't know what it starts.
fn as_godot_reads(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    let mut chars = json.chars();
    let mut in_text = false;
    // Where the last comma is, while nothing but spaces has followed.
    let mut comma = None;
    while let Some(c) = chars.next() {
        if in_text {
            match c {
                '\\' => {
                    out.push(c);
                    out.extend(chars.next());
                    continue;
                }
                '"' => in_text = false,
                c if c < ' ' => {
                    out.push_str(&format!("\\u{:04x}", c as u32));
                    continue;
                }
                _ => {}
            }
        } else {
            match c {
                ',' => comma = Some(out.len()),
                '}' | ']' => {
                    if let Some(at) = comma.take() {
                        out.remove(at);
                    }
                }
                c if c.is_whitespace() => {}
                _ => comma = None,
            }
            in_text = c == '"';
        }
        out.push(c);
    }
    out
}

/// Ids switched off in the loader's own F9 menu.
pub(crate) fn switched_off_in_game(game: &Game) -> Vec<String> {
    game.loader_config
        .as_ref()
        .and_then(|p| read_json(p).ok())
        .and_then(|c| {
            let ids = c["disabled_mods"].as_array()?;
            Some(
                ids.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect(),
            )
        })
        .unwrap_or_default()
}

/// Clears a mod's F9 "off" switch and leaves the loader's other settings alone.
pub(crate) fn switch_on_in_game(game: &Game, id: &str) -> Result<()> {
    let Some(path) = &game.loader_config else {
        return Ok(());
    };
    if !switched_off_in_game(game).iter().any(|d| d == id) {
        return Ok(());
    }
    let mut config = read_json(path)?;
    if let Some(ids) = config["disabled_mods"].as_array_mut() {
        ids.retain(|v| v.as_str() != Some(id));
    }
    write_json(path, &config, "Could not update DefiladeSE's settings")
}

#[derive(Debug, Clone, Serialize)]
pub struct Mod {
    /// Index into `Game::mod_roots`.
    pub root: usize,
    /// Folder name on disk.
    pub entry: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    /// In `mods`, not `mods_disabled`.
    pub active_folder: bool,
    /// Will load: in `mods`, and not switched off in the F9 menu.
    pub enabled: bool,
    pub missing: Vec<String>,
    /// Ids of all mods it needs, also those that are on.
    pub needs: Vec<String>,
    #[serde(skip)]
    pub(crate) after: Vec<String>,
    #[serde(skip)]
    pub(crate) priority: i64,
    #[serde(skip)]
    pub(crate) both_processes: bool,
    pub problem: Option<String>,
    /// There is a problem, but the loader may run it all the same.
    pub may_load: bool,
    /// The download it came from, if that is known.
    pub source: Option<Source>,
    /// It has a page of its own for the manager to show.
    pub page: bool,
}

/// The installed copy of a mod that counts: the one that is on, if there are several.
pub(crate) fn copy_of<'a>(mods: &'a [Mod], id: &str) -> Option<&'a Mod> {
    let copies = mods.iter().filter(|m| m.id.eq_ignore_ascii_case(id));
    copies.min_by_key(|m| (!m.enabled, !m.active_folder))
}

pub(crate) fn sibling(root: &Path, name: &str) -> PathBuf {
    root.with_file_name(name)
}

pub(crate) fn disabled_dir(root: &Path) -> PathBuf {
    sibling(root, "mods_disabled")
}

/// Every mod, in the order it loads.
pub fn list(game: &Game) -> Vec<Mod> {
    let mut found = Vec::new();
    for (i, root) in game.mod_roots.iter().enumerate() {
        scan(root, i, true, &mut found);
        scan(&disabled_dir(root), i, false, &mut found);
    }
    let off = switched_off_in_game(game);
    for m in &mut found {
        m.enabled = m.active_folder && m.problem.is_none() && !off.contains(&m.id);
    }
    let active: HashSet<String> = found
        .iter()
        .filter(|m| m.enabled)
        .map(|m| m.id.clone())
        .collect();
    for m in &mut found {
        m.missing
            .retain(|d| !d.eq_ignore_ascii_case(EXTENDER_FOLDER) && !active.contains(d));
    }
    order::sort(found)
}

#[cfg(feature = "lobby-mods")]
use crate::lobby::is_ours as is_for_lobbies;
#[cfg(not(feature = "lobby-mods"))]
fn is_for_lobbies(_: &Path) -> bool {
    false
}

fn scan(dir: &Path, root: usize, active_folder: bool, out: &mut Vec<Mod>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let entry = e.file_name().to_string_lossy().into_owned();
        let path = e.path();
        // The loader only looks at folders; anything loose in `mods` does nothing.
        if entry.starts_with('.')
            || is_extender(&entry, &path)
            || !path.is_dir()
            || keys::is_ours(&path)
            || developer::is_ours(&path)
            || closing::is_ours(&path)
            || live::is_ours(&path)
            || names::is_ours(&path)
            || numbers::is_ours(&path)
            || snapshots::is_ours(&path)
            || is_for_lobbies(&path)
            || leftovers::is_one(&path)
        {
            continue;
        }
        let (manifest, problem) = match Manifest::read(&path) {
            Ok(m) => (m, None),
            Err(e) => (Manifest::default(), Some(e)),
        };
        let inside = problem.as_ref().and_then(|_| manifest_in(&path, 0));
        let may_load = active_folder && inside.is_some();
        let problem = problem.map(|e| match inside.filter(|_| may_load) {
            None => format!("Won't load. {e}"),
            Some(at) if at.is_empty() => {
                format!("The manager can't read this mod, but Defilade may still load it. {e}")
            }
            Some(at) => format!("This mod is in a folder inside its folder ({at}), so the manager can't read it. Defilade may still load it. Turn it off, then add its download again."),
        });
        let source = Source::read(&path, &manifest);
        let or_entry = |s: String| if s.is_empty() { entry.clone() } else { s };
        out.push(Mod {
            root,
            id: or_entry(manifest.id),
            name: or_entry(manifest.name),
            version: manifest.version,
            author: manifest.author,
            description: manifest.description,
            active_folder,
            enabled: false,
            needs: manifest.depends.clone(),
            missing: manifest.depends,
            after: manifest.after,
            priority: manifest.priority,
            both_processes: manifest.both_processes,
            problem,
            may_load,
            source,
            page: pages::has(&path),
            entry,
        });
    }
}

/// The loader only leaves out its own folder when it is spelled exactly like this. With other
/// capitals it loads what is in there as a mod, so that has to be shown.
fn is_extender(entry: &str, path: &Path) -> bool {
    entry == EXTENDER_FOLDER
        || (entry.eq_ignore_ascii_case(EXTENDER_FOLDER) && manifest_in(path, 0).is_none())
}

/// Where the loader would find a mod in this folder. It also looks up to two folders deeper, for
/// downloads that were unpacked with a folder too many. Empty for this folder itself.
fn manifest_in(dir: &Path, depth: usize) -> Option<String> {
    /// Nobody can tell what a stranger puts there, and this runs at every refresh.
    const MOST: usize = 1000;
    let mut folders = Vec::new();
    for (i, e) in fs::read_dir(dir).ok()?.flatten().enumerate() {
        if i == MOST {
            return Some(String::new());
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let path = e.path();
        // Under Proton, capitals don't matter to the game.
        if name.eq_ignore_ascii_case("mod.json") && path.is_file() {
            return Some(String::new());
        }
        let skipped =
            name.starts_with('.') || [EXTENDER_FOLDER, "dumps", "__MACOSX"].contains(&&*name);
        if depth < 2 && !skipped && path.is_dir() {
            folders.push((name, path));
        }
    }
    folders.sort();
    folders.into_iter().find_map(|(name, path)| {
        let rest = manifest_in(&path, depth + 1)?;
        let name = one_line(&name, MAX_NAME);
        Some(match rest.is_empty() {
            true => name,
            false => format!("{name}/{rest}"),
        })
    })
}

/// True for one plain file name, so a request can never reach outside the mod folders.
pub(crate) fn is_plain_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(p)) if p == name)
        && parts.next().is_none()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
}

fn find(game: &Game, root: usize, entry: &str, active_folder: bool) -> Result<Mod> {
    if !is_plain_name(entry) {
        return Err(format!("\"{entry}\" is not a mod"));
    }
    list(game)
        .into_iter()
        .find(|m| m.root == root && m.entry == entry && m.active_folder == active_folder)
        .ok_or_else(|| format!("\"{entry}\" is no longer there"))
}

pub fn path_of(game: &Game, m: &Mod) -> PathBuf {
    let root = &game.mod_roots[m.root];
    if m.active_folder {
        root.join(&m.entry)
    } else {
        disabled_dir(root).join(&m.entry)
    }
}

pub fn set_enabled(
    game: &Game,
    root: usize,
    entry: &str,
    active_folder: bool,
    enabled: bool,
) -> Result<()> {
    switch(game, &find(game, root, entry, active_folder)?, enabled)
}

/// Turns several mods on or off. One that can't be changed doesn't stop the others.
pub fn set_all_enabled(game: &Game, keys: &[Key], enabled: bool) -> Result<()> {
    let mods = list(game);
    let mut failed = Vec::new();
    for key in keys {
        let done = match mods.iter().find(|m| Key::of(m) == *key) {
            Some(m) => switch(game, m, enabled),
            None => Err(format!("\"{}\" is no longer there", key.entry)),
        };
        failed.extend(done.err());
    }
    if failed.is_empty() {
        return Ok(());
    }
    Err(failed.join("\n"))
}

fn switch(game: &Game, m: &Mod, enabled: bool) -> Result<()> {
    move_to(game, m, enabled)?;
    if enabled {
        switch_on_in_game(game, &m.id)?;
    }
    Ok(())
}

/// Moves a mod between `mods` and `mods_disabled`, and leaves the F9 switches alone.
pub(crate) fn move_to(game: &Game, m: &Mod, enabled: bool) -> Result<()> {
    if enabled == m.active_folder {
        return Ok(());
    }
    let entry = &m.entry;
    let root = &game.mod_roots[m.root];
    let to = if enabled {
        root.clone()
    } else {
        disabled_dir(root)
    };
    if to.join(entry).exists() {
        return Err(format!("{} already has a \"{entry}\"", to.display()));
    }
    ctx(fs::create_dir_all(&to), "Could not create the mod folder")?;
    ctx(
        fs::rename(path_of(game, m), to.join(entry)),
        format!("Could not move \"{entry}\" (is the game running?)"),
    )
}

/// Moves a mod to `mods_removed`, where it can still be recovered. Returns its new place.
pub fn remove(game: &Game, root: usize, entry: &str, active_folder: bool) -> Result<PathBuf> {
    let m = find(game, root, entry, active_folder)?;
    retire(&game.mod_roots[root], &path_of(game, &m))
}

pub(crate) fn retire(root: &Path, path: &Path) -> Result<PathBuf> {
    let bin = sibling(root, "mods_removed");
    ctx(fs::create_dir_all(&bin), "Could not create mods_removed")?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // The same mod can be replaced twice within one millisecond.
    let to = (stamp..)
        .map(|n| bin.join(format!("{n}-{name}")))
        .find(|p| !p.exists())
        .ok_or("Could not find a free name in mods_removed")?;
    ctx(
        fs::rename(path, &to),
        format!("Could not remove \"{name}\" (is the game running?)"),
    )?;
    Ok(to)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::game::Build;

    pub fn game(dir: &Path) -> Game {
        Game {
            dir: dir.to_path_buf(),
            build: Build::Windows,
            mod_roots: vec![dir.join("mods"), dir.join("user/mods")],
            loader_config: Some(dir.join("user/defiladese_config.json")),
        }
    }

    /// A Mac game as Steam installs it, without mods.
    pub fn mac_game(dir: &Path) -> Game {
        let frameworks = dir.join(crate::extender::MAC_FRAMEWORKS);
        fs::create_dir_all(&frameworks).unwrap();
        fs::write(frameworks.join(crate::extender::MAC_DYLIB), "game").unwrap();
        Game {
            build: Build::Mac,
            mod_roots: vec![dir.join("user/mods"), dir.join("mods")],
            ..game(dir)
        }
    }

    pub fn add(dir: &Path, id: &str, depends: &str) {
        let d = dir.join(id);
        fs::create_dir_all(&d).unwrap();
        let json = format!("\u{feff}{{\"id\":\"{id}\",\"name\":\"{id}\",\"depends\":[{depends}]}}");
        fs::write(d.join("mod.json"), json).unwrap();
    }

    #[test]
    fn switches_many_and_goes_on_after_one_that_fails() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b", "c"] {
            add(&g.mod_roots[0], id, "");
        }
        // Turning this one off would put it in the way of its other copy.
        add(&t.path().join("mods_disabled"), "b", "");
        let on = |g: &Game| -> Vec<String> {
            let mods = list(g).into_iter().filter(|m| m.enabled);
            mods.map(|m| m.id).collect()
        };
        let keys = |g: &Game, active: bool| -> Vec<Key> {
            let mods = list(g);
            let mods = mods.iter().filter(|m| m.active_folder == active);
            mods.map(Key::of).collect()
        };
        let mut all = keys(&g, true);
        all[0].entry = "../a".into();
        let error = set_all_enabled(&g, &all, false).unwrap_err();
        assert!(error.contains("../a") && error.contains("\"b\""));
        assert_eq!(on(&g), ["a", "b"]);

        remove(&g, 0, "b", false).unwrap();
        set_all_enabled(&g, &keys(&g, true), false).unwrap();
        assert!(on(&g).is_empty());
        set_all_enabled(&g, &keys(&g, false), true).unwrap();
        assert_eq!(on(&g), ["a", "b", "c"]);
    }

    #[test]
    fn toggles_and_reports_missing_dependencies() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "base", "");
        add(&g.mod_roots[0], "addon", "\"base\"");
        fs::create_dir_all(g.mod_roots[0].join(EXTENDER_FOLDER)).unwrap();
        assert_eq!(list(&g).len(), 2);
        assert!(list(&g)[1].missing.is_empty());

        set_enabled(&g, 0, "base", true, false).unwrap();
        let mods = list(&g);
        assert_eq!(mods[1].missing, ["base"]);
        assert!(!mods[0].enabled);

        set_enabled(&g, 0, "base", false, true).unwrap();
        assert!(list(&g).iter().all(|m| m.enabled));
    }

    #[test]
    fn removing_keeps_a_copy() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "base", "");
        let kept = remove(&g, 0, "base", true).unwrap();
        assert!(kept.join("mod.json").is_file());
        assert!(list(&g).is_empty());
    }

    #[test]
    fn a_mod_cannot_bury_or_garble_the_window() {
        let t = tempfile::tempdir().unwrap();
        let long = "9".repeat(300);
        let needs: Vec<String> = (0..5000).map(|i| format!("{i}{long}")).collect();
        let json = serde_json::json!({
            "id": long, "name": format!("Nice\u{202e}\n\n{}", "x".repeat(5000)), "author": "\u{3164}",
            "description": "One\nTwo\u{202e}".repeat(5000), "depends": needs,
        });
        fs::write(t.path().join("mod.json"), json.to_string()).unwrap();
        let m = Manifest::read(t.path()).unwrap();
        assert!(m.name.starts_with("Nice xx") && m.name.len() == MAX_NAME);
        assert_eq!(m.author, "");
        assert!(m.description.starts_with("One\nTwoOne") && m.description.len() == MAX_DESCRIPTION);
        assert_eq!((m.depends.len(), m.after.len()), (MAX_NEEDS, MAX_NEEDS));
        assert_eq!((m.id.len(), m.depends[7].len()), (MAX_ID, MAX_ID));
    }

    #[test]
    fn refuses_names_that_escape_the_folder() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for bad in ["..", "../x", "a/b", "a\\b", "C:", "", ".", EXTENDER_FOLDER] {
            assert!(set_enabled(&g, 0, bad, true, false).is_err(), "{bad}");
            assert!(remove(&g, 0, bad, true).is_err(), "{bad}");
        }
    }

    #[test]
    fn shows_a_mod_that_hides_behind_the_loaders_name() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        fs::create_dir_all(g.mod_roots[0].join(EXTENDER_FOLDER)).unwrap();
        add(&g.mod_roots[1], "defiladese", "");
        assert_eq!(list(&g).len(), 1);
    }

    #[test]
    fn says_when_the_loader_may_run_what_the_manager_cannot_read() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let one = |entry: &str| list(&g).into_iter().find(|m| m.entry == entry);
        let root = &g.mod_roots[0];
        add(&root.join("download"), "deep", "");
        let m = one("download").unwrap();
        assert!(m.may_load && !m.enabled && m.problem.unwrap().contains("(deep)"));
        add(&root.join("two/more"), "deep", "");
        assert!(one("two").unwrap().may_load);
        add(&root.join("three/more/folders"), "deep", "");
        let m = one("three").unwrap();
        assert!(!m.may_load && m.problem.unwrap().starts_with("Won't load"));
        for skipped in [".git", "dumps", EXTENDER_FOLDER] {
            add(&root.join("fine").join(skipped), "deep", "");
        }
        assert!(!one("fine").unwrap().may_load);
        fs::create_dir_all(root.join("odd")).unwrap();
        fs::write(root.join("odd/mod.json"), "{\"id\": \"odd\", \"n\": 1.}").unwrap();
        assert!(one("odd").unwrap().may_load);
        // In the loader's own folder, but in other capitals.
        add(&g.mod_roots[1].join("defiladese"), "deep", "");
        assert!(one("defiladese").unwrap().may_load);
        // Turning it off is what keeps it from loading.
        set_enabled(&g, 0, "download", true, false).unwrap();
        assert!(!one("download").unwrap().may_load);
    }

    #[test]
    fn reads_json_like_godot_does() {
        for (text, same) in [
            ("{\"a\":\"x\ny\",}", r#"{"a":"x\ny"}"#),
            (
                r#"{"a":[1,2 , ] , "b":",]\",}"}"#,
                r#"{"a":[1,2],"b":",]\",}"}"#,
            ),
        ] {
            let read: Value = serde_json::from_str(&as_godot_reads(text)).unwrap();
            assert_eq!(read, serde_json::from_str::<Value>(same).unwrap());
        }
        for bad in ["{\"a\"", "{,,}", "{\"a\":\"\\"] {
            assert!(serde_json::from_str::<Value>(&as_godot_reads(bad)).is_err());
        }
    }

    #[test]
    fn broken_manifest_is_listed_with_its_problem() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        fs::create_dir_all(g.mod_roots[0].join("odd")).unwrap();
        fs::write(g.mod_roots[0].join("odd/mod.json"), "{").unwrap();
        assert!(list(&g)[0].problem.is_some());
    }

    #[test]
    fn follows_and_clears_the_in_game_switch() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let config = g.loader_config.clone().unwrap();
        add(&g.mod_roots[1], "base", "");
        let text = r#"{"disabled_mods":["base","other"],"mod_settings":{"base":{"x":1.5}}}"#;
        fs::write(&config, text).unwrap();
        let m = &list(&g)[0];
        assert!(m.active_folder && !m.enabled);

        set_enabled(&g, 1, "base", true, true).unwrap();
        assert!(list(&g)[0].enabled);
        let after = read_json(&config).unwrap();
        assert_eq!(after["disabled_mods"], serde_json::json!(["other"]));
        assert_eq!(after["mod_settings"]["base"]["x"], 1.5);
    }

    #[test]
    fn accepts_manifests_the_loader_accepts() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let d = g.mod_roots[0].join("folder_name");
        fs::create_dir_all(&d).unwrap();
        let json = r#"{"version":2,"depends":"nope","requires":["defiladese","x"]}"#;
        fs::write(d.join("mod.json"), json).unwrap();
        let m = &list(&g)[0];
        assert_eq!((m.id.as_str(), m.version.as_str()), ("folder_name", "2"));
        assert_eq!(m.missing, ["x"]);
        assert!(m.enabled);
    }
}
