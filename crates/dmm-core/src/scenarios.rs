//! Works with The Scenario Box, our mod for scenarios and campaigns.
//!
//! The two leave each other small files in `<user data>/scenario_box/manager`: we say that we
//! are here and what the player wants to see, and the mod notes the lobbies it found. The mod's
//! repository has the same rules in `docs/manager.md`. Every mod can write there, and scenarios
//! and lobbies come from strangers, so all of it is cut and cleaned before it is shown.

use crate::{
    ctx,
    game::Game,
    manager::version,
    mods::{self, read_json, Mod},
    order::Key,
    text::{one_line, paragraphs},
    unpack::is_safe_name,
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The mod's id.
pub const BOX: &str = "scenario_box";
/// Where the two leave files for each other, in the user data folder.
pub(crate) const SHARED: &str = "scenario_box/manager";
const RULES: u32 = 1;
const MAX_PACKS: usize = 200;
/// In one pack.
const MAX_SCENARIOS: usize = 50;
const MAX_NEEDS: usize = 30;
const MAX_LOBBIES: usize = 200;
const MAX_TITLE: usize = 80;
const MAX_ABOUT: usize = 400;
const MAX_ID: usize = 64;

/// What the player wants to see in the game. The mod does it at the main menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "lowercase")]
pub enum Wish {
    /// The page with this scenario chosen.
    Scenario { pack: String, scenario: String },
    /// The window with the open lobbies.
    Lobbies,
    /// Nothing. The mod only looks for lobbies once.
    Find,
}

/// A mod that a scenario needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Need {
    pub id: String,
    pub name: String,
    /// The installed copy.
    pub key: Option<Key>,
    pub on: bool,
    /// Its number on Nexus Mods. From a lobby, this is what the host says.
    pub page: Option<u32>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Scenario {
    /// The name of its folder, which is how the mod knows it.
    pub pack: String,
    pub scenario: String,
    pub title: String,
    pub about: String,
    /// What it came with.
    pub group: String,
    /// How long it takes. 0 if it doesn't say.
    pub minutes: u32,
    /// Seats for players.
    pub seats: usize,
    /// Its map isn't chosen yet, so it can't be played.
    pub unfinished: bool,
    /// Every mod that has to be on for it, The Scenario Box first.
    pub needs: Vec<Need>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Lobby {
    pub title: String,
    pub about: String,
    pub minutes: u32,
    pub people: u32,
    pub seats: u32,
    pub versus: bool,
    pub state: String,
    pub locked: bool,
    /// The host's version of Defilade is the player's.
    pub same_game: bool,
    /// The scenario is on this computer already.
    pub have: bool,
    pub needs: Vec<Need>,
}

/// The lobbies there were when the game last looked.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Seen {
    /// Seconds since then.
    pub age: u64,
    pub lobbies: Vec<Lobby>,
}

fn user_data(game: &Game) -> Option<&Path> {
    game.loader_config.as_deref()?.parent()
}

fn shared(game: &Game) -> Option<PathBuf> {
    Some(user_data(game)?.join(SHARED))
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map(|d| d.as_secs()).unwrap_or_default()
}

/// The copy of a mod that counts: the one that is on, or else one that would load.
fn copy_of<'a>(mods: &'a [Mod], id: &str) -> Option<&'a Mod> {
    let same = || mods.iter().filter(|m| m.id == id && m.problem.is_none());
    same().find(|m| m.enabled).or_else(|| same().next())
}

fn need(mods: &[Mod], id: &str, page: Option<u32>) -> Need {
    let m = copy_of(mods, id);
    let own_page = m.and_then(|m| m.source.as_ref()).map(|s| s.mod_id);
    Need {
        id: one_line(id, MAX_ID),
        name: m.map_or_else(|| one_line(id, MAX_ID), |m| m.name.clone()),
        key: m.map(Key::of),
        on: m.is_some_and(|m| m.enabled),
        page: own_page.or(page),
    }
}

/// These mods and all that they need themselves.
fn with_theirs(mods: &[Mod], first: Vec<String>) -> Vec<Need> {
    let mut ids = first;
    let mut at = 0;
    while at < ids.len() && at < MAX_NEEDS {
        for id in copy_of(mods, &ids[at]).iter().flat_map(|m| &m.after) {
            if !ids.contains(id) && ids.len() < MAX_NEEDS {
                ids.push(id.clone());
            }
        }
        at += 1;
    }
    ids.iter().map(|id| need(mods, id, None)).collect()
}

/// Leaves a note that we are here, so that the mod talks about what we do instead of what we
/// would do. Only for those who have it.
pub fn say_hello(game: &Game, version: &str) {
    let there = mods::list(game).iter().any(|m| m.id == BOX);
    if let Some(dir) = shared(game).filter(|_| there) {
        let note = json!({"rules": RULES, "version": version, "at": now()});
        // Nothing depends on it, so a failure isn't worth a message.
        let _ = fs::create_dir_all(&dir);
        let _ = write_json(&dir.join("manager.json"), &note, "Could not leave a note");
    }
}

/// Asks the mod for something. It does so at the main menu, within ten minutes or never.
pub fn wish(game: &Game, wish: &Wish) -> Result<()> {
    let what = "Could not reach The Scenario Box";
    let mods = mods::list(game);
    if !copy_of(&mods, BOX).is_some_and(|m| m.enabled) {
        return Err("Turn on The Scenario Box first".into());
    }
    let dir = shared(game).ok_or("Start Defilade once, so that its user folder is there")?;
    let mut json = serde_json::to_value(wish).map_err(|e| e.to_string())?;
    json["at"] = json!(now());
    ctx(fs::create_dir_all(&dir), what)?;
    write_json(&dir.join("wish.json"), &json, what)
}

/// The lobbies that the mod found last. None if it never looked.
pub fn lobbies(game: &Game) -> Option<Seen> {
    let json = read_json(&shared(game)?.join("lobbies.json")).ok()?;
    let at = json["at"].as_f64().filter(|at| *at > 0.0)? as u64;
    let mods = mods::list(game);
    let all = json["lobbies"].as_array().into_iter().flatten();
    let lobbies = all.take(MAX_LOBBIES).map(|l| lobby(l, &mods));
    Some(Seen {
        age: now().saturating_sub(at),
        lobbies: lobbies.filter(|l| !l.title.is_empty()).collect(),
    })
}

fn lobby(l: &Value, mods: &[Mod]) -> Lobby {
    let line = |key: &str, most| one_line(l[key].as_str().unwrap_or_default(), most);
    let yes = |key: &str| l[key].as_bool().unwrap_or(false);
    let needs = l["needs"].as_array().into_iter().flatten().take(MAX_NEEDS);
    let needs = needs.filter_map(|n| {
        let id = n["id"].as_str().filter(|id| is_id(id))?;
        let page = number(&n["page"], 9_999_999);
        Some(need(mods, id, Some(page).filter(|p| *p > 0)))
    });
    Lobby {
        title: line("title", MAX_TITLE),
        about: line("about", MAX_ABOUT),
        minutes: number(&l["minutes"], 600),
        people: number(&l["people"], 99),
        seats: number(&l["seats"], 99),
        versus: yes("versus"),
        state: line("state", 20),
        locked: yes("locked"),
        same_game: yes("same_game"),
        have: yes("have"),
        needs: needs.collect(),
    }
}

fn is_id(id: &str) -> bool {
    id.len() <= MAX_ID && is_safe_name(id) && one_line(id, MAX_ID) == id
}

/// Godot writes whole numbers as `3.0`.
fn number(value: &Value, most: u32) -> u32 {
    let n = value.as_f64().unwrap_or_default();
    n.clamp(0.0, f64::from(most)) as u32
}

/// Every scenario here, also those in mods that are off. Nothing if the mod isn't installed.
pub fn list(game: &Game) -> Vec<Scenario> {
    let mods = mods::list(game);
    let Some(own) = copy_of(&mods, BOX) else {
        return vec![];
    };
    let mut out = vec![];
    if let Some(user) = user_data(game) {
        let made = user.join("scenario_box/mine");
        for dir in folders(&made) {
            out.extend(pack(&dir, "Made by you", &mods, None));
        }
    }
    let added = added(game, &mods);
    for dir in &added {
        out.extend(pack(dir, "Added in the game", &mods, None));
    }
    let twice = |m: &Mod| added.iter().any(|dir| dir.ends_with(&m.id));
    for m in mods.iter().filter(|m| m.id != BOX && m.problem.is_none()) {
        if twice(m) {
            continue;
        }
        // Only one copy of a mod can be on.
        if copy_of(&mods, &m.id).is_some_and(|c| Key::of(c) == Key::of(m)) {
            out.extend(pack(&mods::path_of(game, m), &m.name, &mods, Some(m)));
        }
    }
    for dir in folders(&mods::path_of(game, own).join("examples")) {
        out.extend(pack(&dir, "The Scenario Box", &mods, None));
    }
    out
}

/// What the player added in the game, on the mod's Scenarios page. If the same one is among the
/// mods too, only the newer copy counts, and this one if both are the same, as in the game.
fn added(game: &Game, mods: &[Mod]) -> Vec<PathBuf> {
    let Some(user) = user_data(game) else {
        return vec![];
    };
    let counts = |dir: &PathBuf| {
        let Some(id) = dir.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        let Some(other) = copy_of(mods, id).filter(|m| m.problem.is_none()) else {
            return true;
        };
        let own = mods::Manifest::read(dir).unwrap_or_default().version;
        match (version(&other.version), version(&own)) {
            (Some(other), Some(own)) => other <= own,
            _ => true,
        }
    };
    let all = folders(&user.join("scenario_box/added"));
    all.into_iter().filter(counts).collect()
}

fn folders(dir: &Path) -> Vec<PathBuf> {
    let all = fs::read_dir(dir).into_iter().flatten().flatten();
    // Not through links, which could lead anywhere.
    let all = all.filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
    let mut all: Vec<PathBuf> = all.map(|e| e.path()).take(MAX_PACKS).collect();
    all.sort();
    all
}

fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// `owner` is the mod that the pack is.
fn pack(dir: &Path, group: &str, mods: &[Mod], owner: Option<&Mod>) -> Vec<Scenario> {
    let file = dir.join("pack.json");
    let Some(folder) = dir.file_name().and_then(|n| n.to_str()) else {
        return vec![];
    };
    if !is_file(&file) {
        return vec![];
    }
    let Ok(about) = read_json(&file) else {
        return vec![];
    };
    let mut ids = vec![BOX.to_string()];
    match owner {
        Some(m) => ids.push(m.id.clone()),
        None => {
            let manifest = mods::Manifest::read(dir).unwrap_or_default();
            ids.extend(manifest.depends.into_iter().filter(|d| d != BOX));
        }
    }
    let needs = with_theirs(mods, ids);
    let words = words(dir, &about);
    let names = about["scenarios"].as_array().into_iter().flatten();
    let names = names.filter_map(|n| n.as_str()).filter(|n| is_id(n));
    let read = |name: &str| {
        let path = dir.join("scenarios").join(format!("{name}.json"));
        let s = is_file(&path).then(|| read_json(&path).ok()).flatten()?;
        let text = |key: &str| match s[key].as_str().unwrap_or_default() {
            t if t.starts_with('@') => words[&t[1..]].as_str().unwrap_or(t).to_string(),
            t => t.to_string(),
        };
        let title = one_line(&text("title"), MAX_TITLE);
        let code = s["map"]["code"].as_str().unwrap_or_default();
        Some(Scenario {
            pack: folder.into(),
            scenario: name.into(),
            title: if title.is_empty() { name.into() } else { title },
            about: paragraphs(&text("about"), MAX_ABOUT),
            group: group.into(),
            minutes: number(&s["minutes"], 600),
            seats: s["seats"].as_object().map_or(0, |s| s.len()),
            unfinished: code.starts_with("NOT-CHOSEN"),
            needs: needs.clone(),
        })
    };
    names.take(MAX_SCENARIOS).filter_map(read).collect()
}

/// What a pack says in English, or in the first language it has.
fn words(dir: &Path, pack: &Value) -> Value {
    let languages = pack["languages"].as_array().into_iter().flatten();
    let languages = languages.filter_map(|l| l.as_str()).filter(|l| is_id(l));
    let files = ["en"].into_iter().chain(languages.take(5));
    let files = files.map(|l| dir.join("text").join(format!("{l}.json")));
    let mut read = files
        .filter(|f| is_file(f))
        .filter_map(|f| read_json(&f).ok());
    read.next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};

    fn put(path: &Path, json: &Value) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, json.to_string()).unwrap();
    }

    fn scenario(dir: &Path, name: &str, json: &Value) {
        put(
            &dir.join("pack.json"),
            &json!({"scenarios": [name, "gone", "../../x", 5]}),
        );
        put(&dir.join(format!("scenarios/{name}.json")), json);
    }

    #[test]
    fn lists_scenarios_with_what_they_need() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        let night = t.path().join("mods_disabled/night");
        add(
            &t.path().join("mods_disabled"),
            "night",
            "\"scenario_box\",\"winter\",\"roads\"",
        );
        scenario(
            &night,
            "bridge",
            &json!({"title": "@b.title", "about": "Two\nlines", "minutes": 20.0, "seats": {"a": {}, "b": {}}}),
        );
        put(
            &night.join("text/en.json"),
            &json!({"b.title": "Night\u{202e} Bridge"}),
        );
        assert!(list(&g).is_empty(), "nothing without The Scenario Box");

        add(root, BOX, "");
        add(root, "winter", "\"helper\"");
        scenario(
            &root.join("scenario_box/examples/ambush"),
            "ambush",
            &json!({"map": {"code": "NOT-CHOSEN-1"}}),
        );
        scenario(
            &t.path().join("user/scenario_box/mine/own"),
            "one",
            &json!({"title": "Mine"}),
        );
        let all = list(&g);
        let titles: Vec<_> = all.iter().map(|s| (&*s.title, &*s.group)).collect();
        let expected = [
            ("Mine", "Made by you"),
            ("Night Bridge", "night"),
            ("ambush", "The Scenario Box"),
        ];
        assert_eq!(titles, expected);
        let bridge = &all[1];
        assert_eq!(
            (bridge.minutes, bridge.seats, bridge.unfinished),
            (20, 2, false)
        );
        assert_eq!((&*bridge.pack, &*bridge.scenario), ("night", "bridge"));
        let needs: Vec<_> = bridge
            .needs
            .iter()
            .map(|n| (&*n.id, n.key.is_some(), n.on))
            .collect();
        let expected = [
            (BOX, true, true),
            ("night", true, false),
            ("winter", true, true),
            ("roads", false, false),
            ("helper", false, false),
        ];
        assert_eq!(needs, expected);
        assert!(all[2].unfinished);
        assert_eq!(all[2].needs.len(), 1);
    }

    #[test]
    fn lists_what_was_added_in_the_game_once() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        add(root, BOX, "");
        // Its version among the mods, the one added in the game, and which counts.
        let cases = [
            ("a", "1.10", "1.9", "a"),
            ("b", "1.9", "1.10", "Added in the game"),
            ("c", "1.0", "1.0", "Added in the game"),
            ("d", "", "1.0", "Added in the game"),
        ];
        for (id, among_mods, in_game, _) in cases {
            let added = t.path().join("user/scenario_box/added").join(id);
            for (dir, version) in [(root.join(id), among_mods), (added, in_game)] {
                scenario(&dir, "one", &json!({"title": id}));
                let about = json!({"id": id, "name": id, "version": version});
                put(&dir.join("mod.json"), &about);
            }
        }
        let mut all = list(&g);
        all.sort_by(|a, b| a.pack.cmp(&b.pack));
        let got: Vec<_> = all.iter().map(|s| (&*s.pack, &*s.group)).collect();
        let expected: Vec<_> = cases.iter().map(|c| (c.0, c.3)).collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn odd_packs_do_no_harm() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let root = &g.mod_roots[0];
        add(root, BOX, "");
        // These need each other.
        add(root, "a", "\"b\"");
        add(root, "b", "\"a\"");
        for (i, odd) in [
            json!({}),
            json!({"scenarios": 5}),
            json!({"scenarios": [["x"]]}),
        ]
        .iter()
        .enumerate()
        {
            let id = format!("odd{i}");
            add(root, &id, "\"a\"");
            put(&root.join(id).join("pack.json"), odd);
        }
        assert!(list(&g).is_empty());
        let odd = json!({"title": ["x"], "about": 5, "minutes": -1e300, "seats": [], "map": "x"});
        scenario(&root.join("odd0"), "x", &odd);
        let all = list(&g);
        assert_eq!((&*all[0].title, all[0].minutes, all[0].seats), ("x", 0, 0));
        assert_eq!(all[0].needs.len(), 4);
    }

    #[test]
    fn asks_and_says_hello_only_with_the_mod() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = t.path().join("user/scenario_box/manager");
        say_hello(&g, "0.6.1");
        assert!(wish(&g, &Wish::Find).is_err() && !dir.exists());
        add(&g.mod_roots[0], BOX, "");
        say_hello(&g, "0.6.1");
        assert_eq!(
            read_json(&dir.join("manager.json")).unwrap()["version"],
            "0.6.1"
        );
        let night = Wish::Scenario {
            pack: "night".into(),
            scenario: "bridge".into(),
        };
        wish(&g, &night).unwrap();
        let mut written = read_json(&dir.join("wish.json")).unwrap();
        assert!(now() - written["at"].take().as_u64().unwrap() < 5);
        let expected =
            json!({"what": "scenario", "pack": "night", "scenario": "bridge", "at": null});
        assert_eq!(written, expected);
    }

    #[test]
    fn reads_lobbies_as_a_strangers_text() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "winter", "");
        assert_eq!(lobbies(&g), None);
        let file = t.path().join("user/scenario_box/manager/lobbies.json");
        put(
            &file,
            &json!({"at": now() - 60, "lobbies": [
            {"title": "The \u{202e}last\ntruck", "people": 2.0, "seats": 1e99, "state": "open", "have": true, "needs": [
                {"id": "winter", "page": 57.0}, {"id": "roads", "page": -5}, {"id": "../x", "page": 1}, {"id": "maps", "page": "7/../.."}, 5]},
            {"title": ""}, "x", {"title": "t".repeat(5000), "about": "a".repeat(5000), "versus": "yes"}]}),
        );
        let seen = lobbies(&g).unwrap();
        assert!((60..70).contains(&seen.age));
        assert_eq!(seen.lobbies.len(), 2);
        let first = &seen.lobbies[0];
        assert_eq!(
            (&*first.title, first.people, first.seats),
            ("The last truck", 2, 99)
        );
        assert!(first.have && !first.locked && !first.same_game);
        let needs: Vec<_> = first.needs.iter().map(|n| (&*n.id, n.on, n.page)).collect();
        let expected = [
            ("winter", true, Some(57)),
            ("roads", false, None),
            ("maps", false, None),
        ];
        assert_eq!(needs, expected);
        assert!(
            seen.lobbies[1].title.len() == MAX_TITLE && seen.lobbies[1].about.len() == MAX_ABOUT
        );
        for bad in [
            json!({"at": "x"}),
            json!({"at": -5}),
            json!({"lobbies": []}),
        ] {
            put(&file, &bad);
            assert_eq!(lobbies(&g), None);
        }
    }
}
