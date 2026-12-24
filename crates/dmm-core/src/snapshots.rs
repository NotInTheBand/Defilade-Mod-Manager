//! Battle snapshots, part of developer mode: a battle saved at a moment worth testing, and the
//! game started straight into it.
//!
//! The game does the saving and loading itself. A small helper mod of ours asks it to, because
//! only a mod can. Snapshots have a folder of their own beside the mods folder, away from the
//! player's saved battles, and the helper keeps such a game from writing to their campaign.

use crate::{
    ctx,
    game::Game,
    leftovers::Helper,
    mods::{self, read_json, sibling, Mod},
    text::{json_from_godot, one_line, without_user_name},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// The helper's folder, and its id. `install` refuses a mod that calls itself this.
pub(crate) const HELPER_FOLDER: &str = "dmm_snapshots";
const HELPER: &str = include_str!("../snapshots/main.gd");
/// Where the snapshots are. The helper knows it by this name too.
pub(crate) const FOLDER: &str = "battle_snapshots";
const REQUEST: &str = "request.json";
const STATE: &str = "state.json";
/// What the game's Performance battles go up to: 500 a side.
const MOST_MEN: u32 = 1000;

/// What the helper can be asked for.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Ask {
    /// Save the battle that is being played, once it has this many living men.
    Take { name: String, men: u32 },
    /// Start a battle with this many men, and save that.
    Make { name: String, men: u32 },
    /// Start a snapshot. With `seconds`, measure for that long before calling it done.
    Load { id: String, seconds: u32 },
    /// Stop waiting for enough men.
    Stop,
    /// Close the game.
    Close,
}

fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl Ask {
    fn json(&self, game: &Game, n: u64, close: bool) -> Result<Value> {
        let named = |what: &str, name: &str, men: u32| {
            let name = one_line(name, 60);
            if name.is_empty() {
                return Err("Give the snapshot a name".to_string());
            }
            Ok(json!({"do": what, "name": name, "men": men}))
        };
        let mut request = match self {
            Ask::Take { name, men } => named("take", name, *men)?,
            Ask::Make { name, men } if (2..=MOST_MEN).contains(men) => named("make", name, *men)?,
            Ask::Make { .. } => return Err(format!("Choose from 2 to {MOST_MEN} men")),
            Ask::Load { id, seconds } => {
                find(game, id)?;
                json!({"do": "load", "id": id, "seconds": seconds})
            }
            Ask::Stop => json!({"do": "stop"}),
            Ask::Close => json!({"do": "close"}),
        };
        request["n"] = n.into();
        request["close"] = close.into();
        request["build"] = game.steam_build().into();
        Ok(request)
    }
}

// ---- The helper ----

fn helper(game: &Game) -> Option<PathBuf> {
    Some(game.mod_roots.first()?.join(HELPER_FOLDER))
}

fn manifest() -> Value {
    json!({
        "id": HELPER_FOLDER,
        "name": "Battle snapshots",
        "version": "1",
        "author": "Defilade Mod Management",
        "description": "Takes and starts battle snapshots for Defilade Mod Management. Turn off developer mode there to remove it.",
        "priority": -999_999,
        "entry": "main.gd",
        (mods::BATTLE_PROCESS): "works",
    })
}

pub(crate) fn as_helper() -> Helper {
    Helper {
        folder: HELPER_FOLDER,
        manifest: manifest(),
        scripts: vec![("main.gd", HELPER)],
        data: |name| [REQUEST, STATE].contains(&name),
    }
}

/// True only for a folder with nothing in it but exactly our files. Anything else stays
/// visible.
pub(crate) fn is_ours(dir: &Path) -> bool {
    looks_like_ours(dir) && fs::read_to_string(dir.join("main.gd")).is_ok_and(|s| s == HELPER)
}

/// Also true for the helper of another version of the app, or a mod that poses as it.
fn looks_like_ours(dir: &Path) -> bool {
    let known = |e: fs::DirEntry| {
        let name = e.file_name().to_string_lossy().into_owned();
        let name = name.strip_suffix(".tmp").unwrap_or(&name);
        ["mod.json", "main.gd", REQUEST, STATE].contains(&name)
    };
    dir.file_name().is_some_and(|n| n == HELPER_FOLDER)
        && fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(known)))
        && read_json(&dir.join("mod.json"))
            .is_ok_and(|m| crate::leftovers::same_manifest(&m, &manifest()))
}

/// Takes the helper out of the mods folder. The snapshots stay.
pub fn clean(game: &Game) -> Result<()> {
    match helper(game) {
        Some(dir) if is_ours(&dir) => ctx(
            fs::remove_dir_all(dir),
            "Could not remove the snapshot helper",
        ),
        Some(dir) if looks_like_ours(&dir) => mods::retire(&game.mod_roots[0], &dir).map(|_| ()),
        _ => Ok(()),
    }
}

/// Puts the helper in place for the next game, which starts with `ask` if there is one.
/// `close` closes the game when that is done.
pub fn prepare(game: &Game, on: bool, ask: Option<&Ask>, close: bool) -> Result<()> {
    // First, because it can turn out to be impossible.
    let request = ask.map(|a| a.json(game, 1, close)).transpose()?;
    let what = "Could not set up battle snapshots";
    let dir = helper(game).ok_or("No mod folder found")?;
    clean(game)?;
    if !on {
        return Ok(());
    }
    if dir.exists() {
        // Not ours at all, so it is kept.
        mods::retire(&game.mod_roots[0], &dir)?;
    }
    ctx(fs::create_dir_all(&dir), what)?;
    // Without a mod.json the folder does nothing yet.
    ctx(fs::write(dir.join("main.gd"), HELPER), what)?;
    write_json(&dir.join("mod.json"), &manifest(), what)?;
    let request = request.unwrap_or_else(|| json!({"n": 0, "build": game.steam_build()}));
    write_json(&dir.join(REQUEST), &request, what)?;
    // It can be switched off in the F9 menu like any mod, but here it was just asked for.
    mods::switch_on_in_game(game, HELPER_FOLDER)
}

/// Asks the helper in the running game. Returns the number that `State` then has.
pub fn request(game: &Game, ask: &Ask, close: bool) -> Result<u64> {
    let dir = helper(game).filter(|d| is_ours(d));
    let dir = dir.ok_or("The game that is running was started without developer mode")?;
    let file = dir.join(REQUEST);
    let last = read_json(&file).ok().and_then(|r| r["n"].as_u64());
    let n = last.unwrap_or(0) + 1;
    let request = ask.json(game, n, close)?;
    write_json(&file, &request, "Could not reach the snapshot helper")?;
    Ok(n)
}

/// What the helper says it is doing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Number of the request this is about.
    pub n: u64,
    /// `waiting` for men, `menu`, `making`, `saving`, `loading`, `running`, `done` or `failed`.
    pub stage: String,
    /// Why it failed.
    pub text: String,
    /// The snapshot that was taken or started.
    pub id: String,
    pub in_battle: bool,
    /// Living men and vehicles right now.
    pub men: u32,
    pub vehicles: u32,
    /// How many men it waits for.
    pub want: u32,
    /// The campaign isn't saved in this game.
    pub testing: bool,
    /// Soldiers, squads and vehicles with a mod's script, when a snapshot was taken. The game
    /// can leave those out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modded: Option<u32>,
    /// The rest is about a snapshot that was started. These were in the battle when it was
    /// saved, but didn't come back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing_men: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing_vehicles: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing_squads: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_seconds: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub men_first: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicles_first: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub men_last: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicles_last: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames_a_second: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticks_a_second: Option<f64>,
    /// 1 if the battle keeps up with the clock.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
}

impl State {
    pub fn ended(&self) -> bool {
        ["done", "failed"].contains(&self.stage.as_str())
    }
}

/// None if no helper is there or it hasn't said anything yet.
pub fn state(game: &Game) -> Option<State> {
    let dir = helper(game).filter(|d| is_ours(d))?;
    let mut state: State =
        serde_json::from_str(&json_from_godot(&fs::read(dir.join(STATE)).ok()?)).ok()?;
    // Any mod can write to that file.
    state.stage = one_line(&state.stage, 20);
    state.text = without_user_name(&one_line(&state.text, 500));
    state.id = if is_id(&state.id) {
        state.id
    } else {
        "".into()
    };
    Some(state)
}

// ---- The snapshots ----

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct ModThen {
    id: String,
    version: String,
}

/// As the helper writes it.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Info {
    name: String,
    men: u32,
    vehicles: u32,
    modded: u32,
    made: u64,
    battle_time: f64,
    /// The folder of the game's own save, inside ours.
    folder: String,
    build: Option<String>,
    mods: Vec<ModThen>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub id: String,
    pub name: String,
    pub men: u32,
    pub vehicles: u32,
    /// Soldiers, squads and vehicles with a mod's script, which the game can leave out.
    pub modded: u32,
    /// In seconds since 1970.
    pub made: u64,
    /// How long the battle had been going, in seconds.
    pub battle_time: f64,
    pub size: u64,
    /// Taken with another version of Defilade, so it may not load.
    pub other_game: bool,
    /// Other mods, or other versions of them, are on now.
    pub other_mods: bool,
}

fn folder(game: &Game) -> Option<PathBuf> {
    game.mod_roots.first().map(|r| sibling(r, FOLDER))
}

/// The folder of the game's own save. A mod could have changed what we wrote down, so it
/// has to be inside ours.
fn save_folder(root: &Path, info: &Info) -> Option<PathBuf> {
    let path = Path::new(&info.folder);
    let mut parts = path.components();
    let inside = parts.all(|p| matches!(p, Component::Normal(_))) && !info.folder.contains(':');
    if !inside || info.folder.is_empty() {
        return None;
    }
    // Also not through a link on the way there.
    let real = root.canonicalize().ok()?.join(path);
    let dir = root.join(path);
    (real.is_dir() && dir.canonicalize().is_ok_and(|d| d == real)).then_some(dir)
}

/// The game wrote it, so a mod's version can have control characters in it.
fn read_info(file: &Path) -> Result<Info> {
    let what = "Could not read the snapshot";
    let bytes = ctx(fs::read(file), what)?;
    serde_json::from_str(&json_from_godot(&bytes)).map_err(|e| format!("{what}: {e}"))
}

fn size(dir: &Path) -> u64 {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    let files = files.filter_map(|e| e.metadata().ok());
    files.filter(|m| m.is_file()).map(|m| m.len()).sum()
}

/// Newest first. `mods` are the ones installed now.
pub fn list(game: &Game, mods: &[Mod]) -> Vec<Snapshot> {
    let Some(root) = folder(game) else {
        return vec![];
    };
    let mut now: Vec<_> = mods.iter().filter(|m| m.enabled).collect();
    now.sort_by_key(|m| &m.id);
    let build = game.steam_build();
    let files = fs::read_dir(&root).into_iter().flatten().flatten();
    let snapshot = |e: fs::DirEntry| {
        let id = e.file_name().to_str()?.strip_suffix(".json")?.to_string();
        let mut info = read_info(&e.path()).ok()?;
        let save = save_folder(&root, &info).filter(|_| is_id(&id))?;
        info.mods.sort_by(|a, b| a.id.cmp(&b.id));
        let same =
            |(then, now): (&ModThen, &&Mod)| then.id == now.id && then.version == now.version;
        Some(Snapshot {
            id,
            name: one_line(&info.name, 60),
            men: info.men,
            vehicles: info.vehicles,
            modded: info.modded,
            made: info.made,
            battle_time: info.battle_time,
            size: size(&save),
            other_game: info.build.is_some() && build.is_some() && info.build != build,
            other_mods: info.mods.len() != now.len() || !info.mods.iter().zip(&now).all(same),
        })
    };
    let mut found: Vec<_> = files.filter_map(snapshot).collect();
    found.sort_by(|a, b| (b.made, &b.id).cmp(&(a.made, &a.id)));
    found
}

/// By id, or else the newest one with that name.
pub fn find(game: &Game, wanted: &str) -> Result<Snapshot> {
    let all = list(game, &[]);
    let by_id = all.iter().find(|s| s.id == wanted);
    let found = by_id.or_else(|| all.iter().find(|s| s.name == wanted));
    let found = found.cloned();
    found.ok_or_else(|| format!("There is no snapshot \"{}\"", one_line(wanted, 60)))
}

pub fn delete(game: &Game, id: &str) -> Result<()> {
    let what = "Could not delete the snapshot";
    let id = find(game, id)?.id;
    let root = folder(game).ok_or("No mod folder found")?;
    let file = root.join(format!("{id}.json"));
    let info = read_info(&file)?;
    // The folder of a save is named after it, so this can't be made to delete another.
    if let Some(save) = save_folder(&root, &info).filter(|d| d.ends_with(&id)) {
        ctx(fs::remove_dir_all(save), what)?;
    }
    ctx(fs::remove_file(file), what)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};

    fn snapshot(g: &Game, id: &str, info: Value) -> PathBuf {
        let root = folder(g).unwrap();
        let save = root.join("game").join(id);
        fs::create_dir_all(&save).unwrap();
        fs::write(save.join("g1.dsav"), "12345").unwrap();
        fs::write(root.join(format!("{id}.json")), info.to_string()).unwrap();
        save
    }

    #[test]
    fn the_helper_comes_with_a_request_and_goes() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = helper(&g).unwrap();
        let take = Ask::Take {
            name: " Big\nfight ".into(),
            men: 300,
        };
        assert!(request(&g, &take, false).is_err());
        prepare(&g, true, Some(&take), true).unwrap();
        assert!(mods::list(&g).is_empty());
        let asked = || read_json(&dir.join(REQUEST)).unwrap();
        assert_eq!(
            (&asked()["n"], &asked()["name"]),
            (&json!(1), &json!("Big fight"))
        );
        assert_eq!(asked()["close"], true);
        assert_eq!(request(&g, &Ask::Stop, false).unwrap(), 2);
        assert_eq!(asked()["do"], "stop");

        fs::write(
            dir.join(STATE),
            r#"{"n":2,"stage":"done","id":"../x","men":4,"new":1}"#,
        )
        .unwrap();
        let state = state(&g).unwrap();
        assert!(state.ended() && state.men == 4 && state.id.is_empty());

        // A start without a request forgets the old one.
        prepare(&g, true, None, false).unwrap();
        assert!(asked()["n"] == 0 && super::state(&g).is_none());
        prepare(&g, false, None, false).unwrap();
        assert!(!dir.exists());

        // Someone else's mod with this name is neither hidden nor deleted.
        add(&g.mod_roots[0], HELPER_FOLDER, "");
        prepare(&g, false, None, false).unwrap();
        assert!(dir.exists() && mods::list(&g).len() == 1);
    }

    #[test]
    fn refuses_what_cannot_work_before_changing_anything() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for ask in [
            Ask::Take {
                name: " ".into(),
                men: 1,
            },
            Ask::Make {
                name: "a".into(),
                men: 5000,
            },
            Ask::Load {
                id: "0f".into(),
                seconds: 0,
            },
        ] {
            assert!(prepare(&g, true, Some(&ask), false).is_err());
            assert!(!helper(&g).unwrap().exists());
        }
    }

    #[test]
    fn lists_finds_and_deletes() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "one", "");
        let mods = mods::list(&g);
        let version = &mods[0].version;
        let same = json!([{"id": "one", "version": version}]);
        let a = snapshot(
            &g,
            "0a",
            json!({"name": "Fight", "men": 90, "made": 5, "folder": "game/0a", "mods": same}),
        );
        let b = snapshot(
            &g,
            "0b",
            json!({"name": "Fight", "made": 9, "folder": "game/0b"}),
        );
        let all = list(&g, &mods);
        assert_eq!(
            all.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["0b", "0a"]
        );
        assert!(all[0].other_mods && !all[1].other_mods);
        assert_eq!((all[1].men, all[1].size), (90, 5));
        assert_eq!(find(&g, "Fight").unwrap().id, "0b");
        // As the game writes a mod's version with a control character in it.
        let file = folder(&g).unwrap().join("0b.json");
        let text = fs::read_to_string(&file).unwrap();
        fs::write(&file, text.replace("Fight", "Fi\u{1}ght")).unwrap();
        assert_eq!(list(&g, &mods).len(), 2);
        delete(&g, "0b").unwrap();
        assert!(!b.exists() && a.exists());
        assert_eq!(find(&g, "Fight").unwrap().id, "0a");
    }

    #[test]
    fn a_changed_list_leads_nowhere_else() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let keep = snapshot(&g, "0a", json!({"name": "A", "folder": "game/0a"}));
        for folder in ["../mods", "/", "", "C:x", "game/../../mods"] {
            snapshot(&g, "0b", json!({"name": "B", "folder": folder}));
            assert_eq!(list(&g, &[]).len(), 1, "{folder}");
        }
        // Another one's save isn't deleted along with it.
        snapshot(&g, "0b", json!({"name": "B", "folder": "game/0a"}));
        delete(&g, "0b").unwrap();
        assert!(keep.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_between_leads_nowhere_else_either() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        let mine = t.path().join("home/0b");
        fs::create_dir_all(&mine).unwrap();
        snapshot(&g, "0b", json!({"name": "B", "folder": "link/0b"}));
        std::os::unix::fs::symlink(t.path().join("home"), folder(&g).unwrap().join("link"))
            .unwrap();
        assert!(delete(&g, "0b").is_err());
        assert!(mine.exists());
    }
}
