//! Named mod lists: which mods are on, and the order they load in. Mods are matched by id, so a
//! preset survives updates and reinstalls.
//!
//! All presets share the mods' settings, except those that were made to keep their own. While
//! one of those is in use, the shared settings are put aside in `shared`, and leaving it puts
//! them back.
//!
//! A preset can also want mods that aren't installed, mostly because it was made from a list
//! someone shared. It keeps those until they are installed or taken out.

use crate::{
    ctx,
    files::{replace, replace_through},
    game::Game,
    is_damaged,
    mods::{self, Mod},
    nexus,
    order::{self, Key},
    settings::{self, Kind, Saved},
    share::{self, Item, List, Shared},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

const SAVE: &str = "Could not save your presets";
const LONGEST_NAME: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    id: String,
    /// Only used to say which mod is gone.
    name: String,
    on: bool,
    /// The version in the shared list this came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wants: Option<String>,
    /// Number of its Nexus Mods page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mod_id: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Preset {
    name: String,
    /// In load order.
    mods: Vec<Entry>,
    /// By mod and setting. None if the preset uses the shared settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    settings: Option<Settings>,
}

type Settings = BTreeMap<String, BTreeMap<String, Kept>>;

/// A setting as a preset keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Kept {
    value: Value,
    /// The mod's own default. Then the mod decides again, also after an update.
    default: bool,
}

/// Never empty: there is always a current preset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Presets {
    current: usize,
    list: Vec<Preset>,
    /// What all other presets use, while the current one has settings of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shared: Option<Saved>,
    /// Settings that `write` still has to put in place, the later ones over the earlier.
    #[serde(skip)]
    pending: Option<[Saved; 2]>,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub name: String,
    pub on: usize,
    pub current: bool,
    pub own_settings: bool,
    /// The installed mods that are on after switching to it.
    pub mods: Vec<Key>,
}

/// What the window shows.
#[derive(Debug, Serialize)]
pub struct View {
    pub list: Vec<Summary>,
    /// The mods no longer match the current preset.
    pub edited: bool,
    /// Mods the current preset turns on that are not installed, in load order.
    pub gone: Vec<Gone>,
    /// Installed mods with another version than the shared list has.
    pub other_versions: Vec<OtherVersion>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Gone {
    pub id: String,
    pub name: String,
    /// Empty if unknown.
    pub version: String,
    pub mod_id: Option<u32>,
    /// Id of the installed mod it loads after, if any.
    pub after: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct OtherVersion {
    pub id: String,
    pub wants: String,
}

/// What a pasted list would do.
#[derive(Debug, Serialize)]
pub struct Preview {
    /// A free name for the new preset.
    pub name: String,
    pub mods: Vec<PreviewMod>,
    /// Mods missing from the text itself.
    pub lost: usize,
    /// And those that the lobby it is from had no room to name.
    pub unnamed: usize,
    /// The preset that was made of the same list before.
    pub same: Option<String>,
    /// Otherwise the one that was made of an earlier list with this name.
    pub earlier: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct PreviewMod {
    pub id: String,
    /// The mod's own name if it is installed, because a list can call it anything.
    pub name: String,
    pub version: String,
    pub mod_id: Option<u32>,
    pub installed: bool,
    /// The installed version, if it is another one.
    pub have: Option<String>,
}

fn snapshot(mods: &[Mod]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for m in mods.iter().filter(|m| m.problem.is_none()) {
        match entries.iter_mut().find(|e| e.id == m.id) {
            Some(e) => e.on |= m.enabled,
            None => entries.push(Entry {
                id: m.id.clone(),
                name: m.name.clone(),
                on: m.enabled,
                wants: None,
                mod_id: m.source.as_ref().map(|s| s.mod_id),
            }),
        }
    }
    entries
}

/// The mods as they are now, plus those a preset still waits for, each in its place.
fn with_gone(saved: &[Entry], mods: &[Mod]) -> Vec<Entry> {
    let mut now = snapshot(mods);
    let mut last = None;
    for e in saved {
        if let Some(i) = now.iter().position(|n| n.id == e.id) {
            now[i].wants = e.wants.clone();
            now[i].mod_id = now[i].mod_id.or(e.mod_id);
            last = Some(i);
        } else if e.on {
            let i = last.map_or(0, |l| l + 1);
            now.insert(i, e.clone());
            last = Some(i);
        }
    }
    now
}

/// The settings of the mods that are on, as they are now. Those of other mods stay as `before`.
fn kept_settings(before: Settings, mods: &[Mod], game: &Game) -> Result<Settings> {
    let mut all = before;
    for (id, list) in settings::registered(game)? {
        if !installed(mods, &id).is_some_and(|m| m.enabled) {
            continue;
        }
        let keep = |(s, saved): (settings::Setting, Option<Value>)| {
            let default = s.default.is_some() && !s.changed;
            let value = saved.or(s.default)?;
            Some((s.key, Kept { value, default }))
        };
        all.insert(id, list.into_iter().filter_map(keep).collect());
    }
    Ok(all)
}

/// 3 and 3.0 are the same, and the game writes either.
fn same_value(a: &Value, b: &Value) -> bool {
    a == b || (a.is_number() && b.is_number() && a.as_f64() == b.as_f64())
}

/// The copy of a mod that counts: the one that is on, if any.
fn installed<'a>(mods: &'a [Mod], id: &str) -> Option<&'a Mod> {
    let copies = mods.iter().filter(|m| m.problem.is_none() && m.id == id);
    copies.min_by_key(|m| !m.enabled)
}

/// Whether an installed mod differs from the version a list has. Unknown ones don't count.
fn differs(m: &Mod, wants: &str) -> bool {
    !wants.is_empty() && !m.version.is_empty() && !share::same_version(&m.version, wants)
}

/// Whether applying the preset would change the load order. A mod can start to need another
/// one after the preset was saved, so comparing with its raw list isn't enough.
fn moved(saved: &[Entry], mods: &[Mod]) -> bool {
    let ids: Vec<&str> = saved.iter().map(|e| e.id.as_str()).collect();
    let shared = |mods: Vec<Mod>| -> Vec<String> {
        let mods = mods.into_iter().map(|m| m.id);
        mods.filter(|id| ids.contains(&id.as_str())).collect()
    };
    let readable = mods.iter().filter(|m| m.problem.is_none());
    let readable: Vec<Mod> = readable.cloned().collect();
    shared(order::with_ids_first(readable.clone(), &ids)) != shared(readable)
}

/// A list kept for later.
#[derive(Debug, PartialEq, Serialize)]
pub struct KeptList {
    /// The preset with it.
    pub name: String,
    /// There wasn't one with the same mods already.
    pub made: bool,
}

impl Presets {
    /// Reads the saved presets. Before there are any, the mods as they are now become one.
    pub fn read(file: &Path, mods: &[Mod]) -> Result<Presets> {
        if !file.exists() {
            return Ok(Presets {
                current: 0,
                list: vec![Preset {
                    name: "Default".into(),
                    mods: snapshot(mods),
                    settings: None,
                }],
                shared: None,
                pending: None,
            });
        }
        let bytes = ctx(fs::read(file), "Could not read your presets")?;
        let saved = serde_json::from_slice::<Presets>(&bytes).ok();
        saved.filter(Presets::is_whole).ok_or_else(|| {
            format!(
                "Your presets file is damaged. Fix or delete {}",
                file.display()
            )
        })
    }

    fn is_whole(&self) -> bool {
        self.current < self.list.len()
    }

    pub fn is_damaged(file: &Path) -> bool {
        is_damaged(file, Presets::is_whole)
    }

    /// Saves the presets, and puts the settings in place that the current one needs. The order
    /// matters: whatever stops this halfway, the shared settings are in one of the two files.
    pub fn write(&mut self, file: &Path, game: &Game) -> Result<()> {
        let Some([shared, own]) = self.pending.take() else {
            return self.save_to(file);
        };
        let put = || settings::put(game, &[&shared, &own]);
        if self.shared.is_none() {
            put()?;
            return self.save_to(file);
        }
        let before = fs::read(file).ok();
        self.save_to(file)?;
        put().inspect_err(|_| {
            let _ = match before {
                Some(bytes) => replace(file, |out| out.write_all(&bytes)),
                None => fs::remove_file(file),
            };
        })
    }

    /// Fails if the presets can't be saved right now, such as on a full disk. Asked before any mod
    /// moves, or the mods of one preset would end up under the name of another.
    pub fn can_save(&self, file: &Path) -> Result<()> {
        match fs::read(file) {
            Ok(bytes) => {
                let tmp = file.with_extension("json.tmp");
                ctx(
                    replace_through(tmp, file, |out| out.write_all(&bytes)),
                    SAVE,
                )
            }
            Err(_) => self.save_to(file),
        }
    }

    fn save_to(&self, file: &Path) -> Result<()> {
        let json = serde_json::to_value(self).map_err(|e| e.to_string())?;
        if let Some(dir) = file.parent() {
            ctx(fs::create_dir_all(dir), SAVE)?;
        }
        write_json(file, &json, SAVE)
    }

    pub fn view(&self, mods: &[Mod]) -> View {
        let summary = |(i, p): (usize, &Preset)| Summary {
            name: p.name.clone(),
            on: p.mods.iter().filter(|e| e.on).count(),
            current: i == self.current,
            own_settings: p.settings.is_some(),
            mods: p.on_after(mods).into_iter().map(Key::of).collect(),
        };
        let saved = &self.list[self.current].mods;
        let now = snapshot(mods);
        let on = |list: &[Entry], id: &str| list.iter().any(|e| e.on && e.id == id);
        let switched = now.iter().any(|e| e.on != on(saved, &e.id));

        let (mut gone, mut after) = (Vec::new(), None);
        let mut other_versions = Vec::new();
        for e in with_gone(saved, mods) {
            let wants = e.wants.unwrap_or_default();
            let Some(m) = installed(mods, &e.id) else {
                gone.push(Gone {
                    id: e.id,
                    name: e.name,
                    version: wants,
                    mod_id: e.mod_id,
                    after: after.clone(),
                });
                continue;
            };
            if differs(m, &wants) {
                other_versions.push(OtherVersion {
                    id: m.id.clone(),
                    wants,
                });
            }
            after = Some(e.id);
        }
        View {
            list: self.list.iter().enumerate().map(summary).collect(),
            edited: switched || moved(saved, mods),
            gone,
            other_versions,
        }
    }

    /// Whether settings differ from what the current preset keeps. Reads no scripts, because the
    /// window asks for this all the time.
    pub fn settings_changed(&self, mods: &[Mod], game: &Game) -> bool {
        let Some(kept) = &self.list[self.current].settings else {
            return false;
        };
        let Ok(config) = settings::config(game) else {
            return false; // Whoever wants to change something hears why.
        };
        let differs = |id: &str, key: &str, k: &Kept| {
            let now = config["mod_settings"][id].get(key);
            now.map_or(!k.default, |v| !same_value(v, &k.value))
        };
        let on = kept
            .iter()
            .filter(|(id, _)| installed(mods, id).is_some_and(|m| m.enabled));
        on.into_iter()
            .any(|(id, all)| all.iter().any(|(key, k)| differs(id, key, k)))
    }

    /// Whether adding a preset like this changes settings, which needs the game to be closed.
    pub fn leaves_own_settings(&self, own_settings: bool) -> bool {
        self.list[self.current].settings.is_some() && !own_settings
    }

    /// Works out the settings for a preset that comes after the current one. `write` puts them
    /// in place.
    fn use_settings(&mut self, next: Option<&Settings>, game: &Game) -> Result<()> {
        if next.is_none() && self.shared.is_none() {
            return Ok(());
        }
        let known = settings::registered(game)?;
        let mut shared = self.shared.clone().unwrap_or_default();
        let mut own = Saved::new();
        for (id, list) in next.map(|_| &known).into_iter().flatten() {
            // A mod that came while a preset with its own settings was in use has none put aside.
            let now = || list.iter().map(|(s, v)| (s.key.clone(), v.clone()));
            shared.entry(id.clone()).or_insert_with(|| now().collect());
        }
        for (id, values) in next.into_iter().flatten() {
            let Some(list) = known.get(id) else { continue };
            for (key, kept) in values {
                // An update can have dropped the setting, or no longer allow the value.
                let Some((s, _)) = list.iter().find(|(s, _)| s.key == *key) else {
                    continue;
                };
                let value = match s.kind {
                    _ if kept.default => None,
                    Kind::InGame => Some(kept.value.clone()),
                    _ => match s.accept(kept.value.clone()) {
                        Ok(v) => Some(v),
                        Err(_) => continue,
                    },
                };
                own.entry(id.clone())
                    .or_default()
                    .insert(key.clone(), value);
            }
        }
        self.shared = next.map(|_| shared.clone());
        self.pending = Some([shared, own]);
        Ok(())
    }

    /// Turns mods on and off, orders them and sets their settings to match a preset.
    fn go_to(&mut self, preset: &Preset, game: &Game) -> Result<()> {
        preset.apply(game)?;
        self.use_settings(preset.settings.as_ref(), game)
    }

    fn find(&self, name: &str) -> Result<usize> {
        let found = self.list.iter().position(|p| p.name == name);
        found.ok_or_else(|| format!("There is no preset called \"{name}\""))
    }

    /// Checks a new name. `own` is the preset being renamed, which may keep its name.
    fn usable(&self, name: &str, own: Option<usize>) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the preset a name".into());
        }
        if name.chars().count() > LONGEST_NAME {
            return Err(format!(
                "Use at most {LONGEST_NAME} characters for the name"
            ));
        }
        let same = |(i, p): (usize, &Preset)| {
            Some(i) != own && p.name.to_lowercase() == name.to_lowercase()
        };
        if self.list.iter().enumerate().any(same) {
            return Err(format!("There is already a preset called \"{name}\""));
        }
        Ok(name.into())
    }

    /// Saves the mods as they are now as a new preset, and makes it the current one. With
    /// `own_settings` it also keeps their settings.
    pub fn add(&mut self, name: &str, own_settings: bool, game: &Game) -> Result<()> {
        let name = self.usable(name, None)?;
        let now = mods::list(game);
        let current = &self.list[self.current];
        let mods = with_gone(&current.mods, &now);
        let settings = if own_settings {
            let before = current.settings.clone().unwrap_or_default();
            Some(kept_settings(before, &now, game)?)
        } else {
            None
        };
        self.use_settings(settings.as_ref(), game)?;
        self.list.push(Preset {
            name,
            mods,
            settings,
        });
        self.current = self.list.len() - 1;
        Ok(())
    }

    /// The current mods as text for other people.
    pub fn share(&self, mods: &[Mod], extender: Option<&str>) -> Shared {
        let p = &self.list[self.current];
        let items = with_gone(&p.mods, mods).into_iter().filter(|e| e.on);
        let items = items.map(|e| Item {
            version: match installed(mods, &e.id) {
                Some(m) => m.version.clone(),
                None => e.wants.unwrap_or_default(),
            },
            id: e.id,
            name: e.name,
            mod_id: e.mod_id,
        });
        share::write(&p.name, &items.collect::<Vec<_>>(), extender)
    }

    pub fn preview(&self, list: List, mods: &[Mod]) -> Preview {
        let short: String = list.name.chars().take(LONGEST_NAME - 6).collect();
        let names = (1..).map(|n| match n {
            1 => short.trim().to_string(),
            n => format!("{} ({n})", short.trim()),
        });
        let name = names.into_iter().find(|n| self.usable(n, None).is_ok());
        let this = Preset::of(String::new(), list.clone());
        let same = self.same_list(&this).map(|p| p.name.clone());
        let is_earlier = |p: &&Preset| {
            let named = p.name.to_lowercase() == short.trim().to_lowercase();
            named && p.settings.is_none() && p.mods.iter().all(|e| e.wants.is_some())
        };
        let earlier = self.list.iter().find(is_earlier);
        let earlier = earlier.filter(|_| same.is_none()).map(|p| p.name.clone());
        let show = |i: Item| {
            let m = installed(mods, &i.id);
            PreviewMod {
                installed: m.is_some(),
                have: m
                    .filter(|m| differs(m, &i.version))
                    .map(|m| m.version.clone()),
                name: m.map_or(i.name, |m| m.name.clone()),
                id: i.id,
                version: i.version,
                mod_id: i.mod_id,
            }
        };
        Preview {
            name: name.unwrap_or_default(),
            mods: list.items.into_iter().map(show).collect(),
            lost: list.lost,
            unnamed: list.unnamed,
            same,
            earlier,
        }
    }

    /// With the same mods in the same versions as this one, which comes from a list.
    fn same_list(&self, preset: &Preset) -> Option<&Preset> {
        let ids = |p: &Preset| -> Vec<_> {
            let on = p.mods.iter().filter(|e| e.on);
            on.map(|e| (e.id.clone(), e.wants.clone())).collect()
        };
        self.list.iter().find(|p| ids(p) == ids(preset))
    }

    /// Makes a preset of a shared list and switches to it. `instead` is one whose place it takes.
    pub fn add_list(
        &mut self,
        name: &str,
        list: List,
        instead: Option<&str>,
        game: &Game,
    ) -> Result<()> {
        let old = instead.and_then(|old| self.find(old).ok());
        let preset = Preset::of(self.usable(name, old)?, list);
        self.go_to(&preset, game)?;
        if let Some(i) = old {
            self.list.remove(i);
        }
        self.list.push(preset);
        self.current = self.list.len() - 1;
        Ok(())
    }

    /// Makes a preset of a shared list for later, without switching to it, because the game is
    /// running. If there is one with the same mods from the same list, that one stays. `instead`
    /// is a preset kept earlier in the same game, which this list replaces: a lobby's host can
    /// change their mods several times.
    pub fn keep_list(&mut self, name: &str, list: List, instead: Option<&str>) -> Result<KeptList> {
        let mut preset = Preset::of(String::new(), list);
        if let Some(same) = self.same_list(&preset) {
            return Ok(KeptList {
                name: same.name.clone(),
                made: false,
            });
        }
        let old = instead.and_then(|old| self.find(old).ok());
        let old = old.filter(|i| *i != self.current);
        let name = self.usable(name, old)?;
        if let Some(i) = old {
            self.list.remove(i);
            self.current -= usize::from(self.current > i);
        }
        preset.name.clone_from(&name);
        self.list.push(preset);
        Ok(KeptList { name, made: true })
    }

    /// Takes another preset as the current one if exactly its mods are on, such as after loading
    /// them into the running game. Otherwise the next Save would put them into the one before.
    /// Not if one of the two has settings of its own, which can't be switched during a game.
    ///
    /// Its load order counts from then on. The running game keeps the one it has until
    /// `live::arrange`.
    pub fn adopt(&mut self, name: &str, game: &Game) -> Result<bool> {
        let mods = &mods::list(game);
        let to = self.find(name)?;
        let on = |id: &str| self.list[to].mods.iter().any(|e| e.on && e.id == id);
        let same = snapshot(mods).iter().all(|e| e.on == on(&e.id));
        let settings = [to, self.current].map(|i| self.list[i].settings.is_some());
        if same && settings == [false, false] && self.current != to {
            let ids: Vec<&str> = self.list[to].mods.iter().map(|e| e.id.as_str()).collect();
            order::set_ids(game, &ids)?;
            self.current = to;
        }
        Ok(self.current == to)
    }

    /// Gives mods the current preset was waiting for their place, now that they are installed.
    /// `before` is what was there until then. Leaves an order that was changed by hand alone.
    pub fn place_new(&self, before: &[Mod], game: &Game) -> Result<()> {
        let saved = &self.list[self.current].mods;
        let now = mods::list(game);
        let new =
            |e: &Entry| installed(before, &e.id).is_none() && installed(&now, &e.id).is_some();
        if moved(saved, before) || !saved.iter().any(new) {
            return Ok(());
        }
        let ids: Vec<&str> = saved.iter().map(|e| e.id.as_str()).collect();
        order::set_ids(game, &ids)
    }

    /// Takes a mod that isn't installed out of the current preset.
    pub fn forget(&mut self, id: &str, mods: &[Mod]) {
        if installed(mods, id).is_none() {
            let p = &mut self.list[self.current];
            p.mods.retain(|e| e.id != id);
            if let Some(settings) = &mut p.settings {
                settings.remove(id);
            }
        }
    }

    /// After removing a mod: the current preset stops using it, and others remember its page.
    pub fn removed(&mut self, m: &Mod, mods: &[Mod]) {
        self.forget(&m.id, mods);
        for e in self.list.iter_mut().flat_map(|p| &mut p.mods) {
            if e.id == m.id {
                e.mod_id = m.source.as_ref().map(|s| s.mod_id).or(e.mod_id);
            }
        }
    }

    /// The Nexus Mods page of a mod the current preset waits for.
    pub fn page_of(&self, id: &str) -> Option<String> {
        let mut mods = self.list[self.current].mods.iter();
        mods.find(|e| e.id == id)?.mod_id.map(nexus::page)
    }

    /// Updates the current preset to the mods as they are now.
    pub fn save(&mut self, game: &Game) -> Result<()> {
        let mods = mods::list(game);
        let p = &mut self.list[self.current];
        if let Some(before) = &p.settings {
            p.settings = Some(kept_settings(before.clone(), &mods, game)?);
        }
        p.mods = with_gone(&p.mods, &mods);
        Ok(())
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let i = self.find(from)?;
        self.list[i].name = self.usable(to, Some(i))?;
        Ok(())
    }

    /// Turns mods on and off, and orders them, to match a preset.
    pub fn switch(&mut self, name: &str, game: &Game) -> Result<()> {
        let i = self.find(name)?;
        self.go_to(&self.list[i].clone(), game)?;
        self.current = i;
        Ok(())
    }

    /// What a preset turns on, in load order. Nothing if there is no such preset.
    pub fn items(&self, name: &str) -> Option<Vec<Item>> {
        let on = self.list[self.find(name).ok()?]
            .mods
            .iter()
            .filter(|e| e.on);
        let item = |e: &Entry| Item {
            id: e.id.clone(),
            name: e.name.clone(),
            version: e.wants.clone().unwrap_or_default(),
            mod_id: e.mod_id,
        };
        Some(on.map(item).collect())
    }

    /// Switches to another preset for a while. Changes that weren't saved become a preset of
    /// their own first, unless they only led towards the other one, such as mods from its list
    /// that were loaded into the game. Returns the preset to come back to, or nothing if this
    /// one was in use already. Then changes the player made to it since stay, and of `lacked`,
    /// what wasn't installed the last time, whatever has arrived is turned on.
    #[cfg(feature = "lobby-mods")]
    pub fn step_aside(
        &mut self,
        name: &str,
        lacked: &[String],
        game: &Game,
    ) -> Result<Option<String>> {
        let to = self.find(name)?;
        let mods = mods::list(game);
        let current = &self.list[self.current];
        let on = |list: &[Entry], id: &str| list.iter().any(|e| e.on && e.id == id);
        let same = to == self.current;
        let new: Vec<&Mod> = mods
            .iter()
            .filter(|m| same && !m.enabled && m.problem.is_none() && lacked.contains(&m.id))
            .collect();
        let own = snapshot(&mods).into_iter().any(|e| {
            let there = !same && e.on == on(&self.list[to].mods, &e.id);
            let arrived = new.iter().any(|m| m.id == e.id);
            e.on != on(&current.mods, &e.id) && !there && !arrived
        });
        // Whatever has just arrived is still out of its place.
        let moved = new.is_empty() && moved(&current.mods, &mods);
        let changed = own || moved || self.settings_changed(&mods, game);
        if same && changed {
            for m in new {
                mods::set_enabled(game, m.root, &m.entry, m.active_folder, true)?;
            }
            return Ok(None);
        }
        if to != self.current && changed {
            let short: String = current.name.chars().take(LONGEST_NAME - 16).collect();
            let mut names = (1..).map(|n| match n {
                1 => format!("{} (unsaved)", short.trim()),
                n => format!("{} (unsaved {n})", short.trim()),
            });
            let free = names.find(|n| self.usable(n, None).is_ok());
            let own_settings = current.settings.is_some();
            self.add(&free.unwrap_or_default(), own_settings, game)?;
        }
        let was = (to != self.current).then(|| self.list[self.current].name.clone());
        self.switch(name, game)?;
        Ok(was)
    }

    /// Deleting the current preset switches to the first one left.
    pub fn delete(&mut self, name: &str, game: &Game) -> Result<()> {
        let i = self.find(name)?;
        if self.list.len() == 1 {
            return Err("The last preset can't be deleted".into());
        }
        if i == self.current {
            let next = usize::from(i == 0);
            self.go_to(&self.list[next].clone(), game)?;
            self.current = next;
        }
        self.list.remove(i);
        self.current -= usize::from(self.current > i);
        Ok(())
    }
}

impl Preset {
    fn of(name: String, list: List) -> Preset {
        let entry = |i: Item| Entry {
            id: i.id,
            name: i.name,
            on: true,
            wants: Some(i.version),
            mod_id: i.mod_id,
        };
        Preset {
            name,
            mods: list.items.into_iter().map(entry).collect(),
            settings: None,
        }
    }

    fn wants(&self, m: &Mod) -> bool {
        self.mods.iter().any(|e| e.on && e.id == m.id)
    }

    /// The copies that stay on or get turned on. With two of a mod, one of them being on is
    /// enough.
    fn on_after<'a>(&self, mods: &'a [Mod]) -> Vec<&'a Mod> {
        let mods: Vec<&Mod> = mods.iter().filter(|m| m.problem.is_none()).collect();
        let stays = |i: usize, m: &Mod| {
            let twin = |(j, o): (usize, &&Mod)| o.id == m.id && (o.enabled || j < i);
            m.enabled || !mods.iter().enumerate().any(twin)
        };
        let on = mods.iter().enumerate();
        let on = on.filter(|(i, m)| self.wants(m) && stays(*i, m));
        on.map(|(_, m)| *m).collect()
    }

    fn apply(&self, game: &Game) -> Result<()> {
        let all = mods::list(game);
        let mods: Vec<&Mod> = all.iter().filter(|m| m.problem.is_none()).collect();
        // Before anything moves, so that this can't stop halfway.
        let off = mods.iter().filter(|m| m.enabled && !self.wants(m));
        for m in off.clone() {
            let same = |o: &&&Mod| o.root == m.root && o.entry == m.entry && !o.active_folder;
            if mods.iter().any(|o| same(&o)) {
                return Err(format!(
                    "You have two copies of {}, one on and one off. Remove one of them first.",
                    m.name
                ));
            }
        }
        let on = self.on_after(&all).into_iter().filter(|m| !m.enabled);
        let mut done = Vec::new();
        let mut all = off.copied().chain(on);
        let changed = all.try_for_each(|m| {
            mods::set_enabled(game, m.root, &m.entry, m.active_folder, !m.enabled)?;
            done.push(m);
            Ok(())
        });
        let ids: Vec<&str> = self.mods.iter().map(|e| e.id.as_str()).collect();
        let changed = changed.and_then(|()| order::set_ids(game, &ids));
        changed.map_err(|e: String| {
            // Something else can hold on to a mod's folder. Half of a preset under the name of
            // another would be saved over that one.
            let back = done
                .iter()
                .rev()
                .try_for_each(|m| mods::set_enabled(game, m.root, &m.entry, !m.enabled, m.enabled));
            match back {
                Ok(()) => format!("{}. Your mods are as they were.", e.trim_end_matches('.')),
                Err(_) => e,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{add, game};
    use crate::order::Key;

    fn state(g: &Game) -> String {
        let mods = mods::list(g);
        let show = |m: &Mod| format!("{}{}", m.id, if m.enabled { "+" } else { "-" });
        mods.iter().map(show).collect::<Vec<_>>().join(" ")
    }

    #[cfg(feature = "lobby-mods")]
    #[test]
    fn stepping_aside_loses_nothing() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b", "c"] {
            add(&g.mod_roots[0], id, "");
        }
        let set = |id: &str, on: bool| {
            let all = mods::list(&g);
            let m = all.iter().find(|m| m.id == id).unwrap();
            mods::set_enabled(&g, m.root, &m.entry, m.active_folder, on).unwrap();
        };
        set("b", false);
        set("c", false);
        let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
        let item = |id: &str| Item {
            id: id.into(),
            name: id.into(),
            version: String::new(),
            mod_id: None,
        };
        let list = List {
            name: "Ann".into(),
            items: vec![item("b")],
            lost: 0,
            unnamed: 0,
        };
        p.keep_list("Ann", list, None).unwrap();
        // Loaded for the lobby, and taken out for it.
        set("b", true);
        set("a", false);
        assert_eq!(
            p.step_aside("Ann", &[], &g).unwrap().as_deref(),
            Some("Default")
        );
        assert_eq!(p.list.len(), 2);
        // A second try.
        assert_eq!(p.step_aside("Ann", &[], &g).unwrap(), None);
        p.switch("Default", &g).unwrap();
        assert_eq!(state(&g), "a+ b- c-");
        // The player's own change.
        set("c", true);
        let was = p.step_aside("Ann", &[], &g).unwrap().unwrap();
        assert_eq!(was, "Default (unsaved)");
        assert_eq!(state(&g), "b+ a- c-");
        p.switch(&was, &g).unwrap();
        assert_eq!(state(&g), "a+ b- c+");
        assert_eq!(p.items("Ann").unwrap()[0].id, "b");
        assert!(p.items("nobody").is_none());
    }

    #[cfg(feature = "lobby-mods")]
    #[test]
    fn what_the_player_changed_for_the_lobby_stays() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "a", "");
        add(&g.mod_roots[0], "b", "");
        let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
        let item = |id: &str| Item {
            id: id.into(),
            name: id.into(),
            version: String::new(),
            mod_id: None,
        };
        let list = List {
            name: "Ann".into(),
            items: vec![item("c"), item("a"), item("b")],
            lost: 0,
            unnamed: 0,
        };
        p.keep_list("Ann", list, None).unwrap();
        let lacked = ["c".to_string()];
        p.step_aside("Ann", &[], &g).unwrap();
        assert_eq!(state(&g), "a+ b+");
        // Got it since. New mods start turned off.
        add(&g.mod_roots[0], "c", "");
        let set = |id: &str, on: bool| {
            let all = mods::list(&g);
            let m = all.iter().find(|m| m.id == id).unwrap();
            mods::set_enabled(&g, m.root, &m.entry, m.active_folder, on).unwrap();
        };
        set("c", false);
        assert_eq!(p.step_aside("Ann", &lacked, &g).unwrap(), None);
        assert_eq!(state(&g), "c+ a+ b+");
        // "Turn off a", the host says.
        set("a", false);
        set("c", false);
        assert_eq!(p.step_aside("Ann", &lacked, &g).unwrap(), None);
        assert!(mods::list(&g).iter().all(|m| m.enabled == (m.id != "a")));
        assert_eq!(p.step_aside("Ann", &[], &g).unwrap(), None);
        assert!(mods::list(&g).iter().all(|m| m.enabled == (m.id != "a")));
    }

    #[test]
    fn the_next_list_of_a_friend_can_take_the_place_of_the_last() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b"] {
            add(&g.mod_roots[0], id, "");
        }
        let now = mods::list(&g);
        let mut p = Presets::read(&t.path().join("none"), &now).unwrap();
        let list = |id: &str| {
            let text = format!("Defilade mod list \"Lobby of Ann\": 1 mod\n1. X | 1 | {id} | #7");
            share::read(&text).unwrap()
        };
        p.add_list("Lobby of Ann", list("a"), None, &g).unwrap();
        assert_eq!(state(&g), "a+ b-");
        let said = |p: &Presets, id: &str| {
            let shown = p.preview(list(id), &now);
            (shown.same, shown.earlier)
        };
        let ann = || Some("Lobby of Ann".to_string());
        assert_eq!(said(&p, "a"), (ann(), None));
        assert_eq!(said(&p, "b"), (None, ann()));
        let instead = ann();
        p.add_list("Lobby of Ann", list("b"), instead.as_deref(), &g)
            .unwrap();
        assert_eq!(
            (state(&g).as_str(), p.current, p.list.len()),
            ("b+ a-", 1, 2)
        );
        // What somebody has changed since isn't only a list any more.
        mods::set_enabled(&g, 0, "a", false, true).unwrap();
        p.save(&g).unwrap();
        assert_eq!(said(&p, "a"), (None, None));
    }

    #[test]
    fn takes_the_preset_whose_mods_are_on() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b"] {
            add(&g.mod_roots[0], id, "");
        }
        let off = || {
            let m = mods::list(&g).remove(0);
            mods::set_enabled(&g, m.root, &m.entry, m.active_folder, false).unwrap();
        };
        let mut p = Presets::read(&t.path().join("p.json"), &mods::list(&g)).unwrap();
        p.add("Other", false, &g).unwrap();
        off();
        p.save(&g).unwrap();
        p.switch("Default", &g).unwrap();
        assert!(!p.adopt("Other", &g).unwrap());
        off();
        assert!(p.adopt("Other", &g).unwrap());
        assert!(!p.view(&mods::list(&g)).edited);
        p.switch("Default", &g).unwrap();
        assert!(mods::list(&g).iter().all(|m| m.enabled));
        p.add("Own", true, &g).unwrap();
        assert!(!p.adopt("Default", &g).unwrap());
    }

    #[test]
    fn switches_what_is_on_and_the_order() {
        let t = tempfile::tempdir().unwrap();
        let (g, file) = (game(t.path()), t.path().join("app/presets.json"));
        for id in ["a", "b", "c"] {
            add(&g.mod_roots[0], id, "");
        }
        let mut p = Presets::read(&file, &mods::list(&g)).unwrap();
        assert!(!p.view(&mods::list(&g)).edited);

        mods::set_enabled(&g, 0, "a", true, false).unwrap();
        assert!(p.view(&mods::list(&g)).edited);
        let mut keys: Vec<Key> = mods::list(&g).iter().map(Key::of).collect();
        keys.reverse();
        order::set(&g, &keys).unwrap();
        p.add(" Realism ", false, &g).unwrap();
        assert_eq!(state(&g), "c+ b+ a-");
        p.write(&file, &g).unwrap();

        let mut p = Presets::read(&file, &[]).unwrap();
        let view = p.view(&mods::list(&g));
        assert!(!view.edited && view.list[1].current);
        assert_eq!(
            (view.list[1].name.as_str(), view.list[1].on),
            ("Realism", 2)
        );
        for (name, want) in [("Default", "a+ b+ c+"), ("Realism", "c+ b+ a-")] {
            p.switch(name, &g).unwrap();
            assert_eq!(state(&g), want);
            assert!(!p.view(&mods::list(&g)).edited);
        }
        p.delete("Realism", &g).unwrap();
        assert_eq!(state(&g), "a+ b+ c+");
        assert!(p.delete("Default", &g).is_err());
    }

    #[test]
    fn keeps_settings_apart() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b"] {
            add(&g.mod_roots[0], id, "");
            fs::write(
                g.mod_roots[0].join(id).join("main.gd"),
                "func _init():\n\tapi.register_setting(\"size\", {\"type\": \"int\", \"default\": 1, \"max\": 9})\n",
            )
            .unwrap();
        }
        let config = g.loader_config.clone().unwrap();
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(
            &config,
            r#"{"x":1,"mod_settings":{"a":{"size":2,"score":5}}}"#,
        )
        .unwrap();
        let values = || settings::config(&g).unwrap()["mod_settings"].clone();
        let set = |id: &str, n: i64| {
            let m = mods::list(&g).into_iter().find(|m| m.id == id).unwrap();
            settings::set(&g, &Key::of(&m), "size", n.into()).unwrap();
        };
        let changed = |p: &Presets| p.settings_changed(&mods::list(&g), &g);

        let file = t.path().join("app/presets.json");
        let mut p = Presets::read(&file, &mods::list(&g)).unwrap();
        p.add("Hard", true, &g).unwrap();
        p.write(&file, &g).unwrap();
        assert!(!changed(&p));
        set("a", 7);
        set("b", 8);
        assert!(changed(&p));
        p.save(&g).unwrap();
        assert!(!changed(&p));
        // Nothing the mod notes for itself goes back.
        let note = |n: i64| {
            let mut c = settings::config(&g).unwrap();
            c["mod_settings"]["a"]["score"] = n.into();
            fs::write(&config, c.to_string()).unwrap();
        };
        note(6);
        p.write(&file, &g).unwrap();
        let mut p = Presets::read(&file, &[]).unwrap();

        p.switch("Default", &g).unwrap();
        p.write(&file, &g).unwrap();
        assert_eq!(
            values(),
            serde_json::json!({"a": {"size": 2, "score": 6}, "b": {}})
        );
        assert!(p.shared.is_none());
        set("b", 3);
        assert!(!changed(&p));
        p.switch("Hard", &g).unwrap();
        p.write(&file, &g).unwrap();
        assert_eq!(
            (&values()["a"]["size"], &values()["b"]["size"]),
            (&7.into(), &8.into())
        );
        assert!(!changed(&p));

        // From one with its own settings to another, and by undoing.
        set("a", 1);
        p.add("Easy", true, &g).unwrap();
        p.write(&file, &g).unwrap();
        p.switch("Hard", &g).unwrap();
        p.write(&file, &g).unwrap();
        assert_eq!(values()["a"]["size"], 7);
        set("a", 4);
        p.switch("Hard", &g).unwrap();
        p.write(&file, &g).unwrap();
        assert_eq!(values()["a"]["size"], 7);
        p.switch("Easy", &g).unwrap();
        p.write(&file, &g).unwrap();
        // The default is left to the mod.
        assert_eq!(values()["a"].get("size"), None);
        assert!(!changed(&p));
        p.delete("Easy", &g).unwrap();
        p.write(&file, &g).unwrap();
        assert_eq!(
            (&values()["a"]["size"], &values()["b"]["size"]),
            (&2.into(), &3.into())
        );

        // An update no longer allows the value.
        let main = g.mod_roots[0].join("a/main.gd");
        let text = fs::read_to_string(&main).unwrap();
        fs::write(&main, text.replace('9', "5")).unwrap();
        p.switch("Hard", &g).unwrap();
        p.write(&file, &g).unwrap();
        assert_eq!(
            (&values()["a"]["size"], &values()["b"]["size"]),
            (&2.into(), &8.into())
        );
        assert!(p.leaves_own_settings(false) && !p.leaves_own_settings(true));
        p.add("Shared", false, &g).unwrap();
        p.write(&file, &g).unwrap();
        assert_eq!(values()["b"]["size"], 3);
        assert_eq!(settings::config(&g).unwrap()["x"], 1);
    }

    #[test]
    fn copes_with_mods_that_come_and_go() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "a", "");
        add(&g.mod_roots[0], "b", "");
        let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
        mods::remove(&g, 0, "a", true).unwrap();
        // Kept until the person takes it out, also when saving.
        p.save(&g).unwrap();
        let view = p.view(&mods::list(&g));
        assert!(!view.edited);
        assert_eq!((view.gone.len(), view.gone[0].id.as_str()), (1, "a"));
        p.forget("b", &mods::list(&g));
        p.forget("a", &mods::list(&g));
        let view = p.view(&mods::list(&g));
        assert!(!view.edited && view.gone.is_empty() && view.list[0].on == 1);

        // A new mod only counts as a change once it is on. Switching turns it off.
        add(&g.mod_roots[0], "new", "");
        assert!(p.view(&mods::list(&g)).edited);
        p.switch("Default", &g).unwrap();
        assert_eq!(state(&g), "b+ new-");
        assert!(!p.view(&mods::list(&g)).edited);
    }

    fn gone(p: &Presets, g: &Game) -> Vec<(String, Option<String>)> {
        let gone = p.view(&mods::list(g)).gone.into_iter();
        gone.map(|m| (m.id, m.after)).collect()
    }

    #[test]
    fn a_shared_list_becomes_a_preset() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let version = |id: &str, version: &str| {
            let json = format!(r#"{{"id":"{id}","name":"{id}","version":"{version}"}}"#);
            fs::write(g.mod_roots[0].join(id).join("mod.json"), json).unwrap();
        };
        for id in ["a", "b", "extra"] {
            add(&g.mod_roots[0], id, "");
        }
        version("a", "1.0");
        version("b", "2.0");
        let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
        let text = "Defilade mod list \"Default\": 5 mods\n1. X | 3 | x | #7\n2. B | v2.0 | b | #8\n3. Y | 1 | y | no link\n4. A | 1.1 | a | #9";
        let list = || share::read(text).unwrap();

        let shown = p.preview(list(), &mods::list(&g));
        assert_eq!((shown.name.as_str(), shown.lost), ("Default (2)", 1));
        let have = |m: &PreviewMod| (m.installed, m.have.clone());
        let have: Vec<_> = shown.mods.iter().map(have).collect();
        let a = Some("1.0".to_string());
        assert_eq!(
            have,
            [(false, None), (true, None), (false, None), (true, a)]
        );

        assert!(p.add_list("Default", list(), None, &g).is_err());
        assert_eq!(
            (shown.same, shown.earlier),
            (None, None),
            "that one isn't from a list"
        );
        assert_eq!(state(&g), "a+ b+ extra+");
        // For later, while the game runs: nothing is switched, and it is there only once.
        let before = p.current;
        let kept = |name: &str, made| KeptList {
            name: name.into(),
            made,
        };
        assert_eq!(p.keep_list("Later", list(), None), Ok(kept("Later", true)));
        assert_eq!(p.keep_list("Again", list(), None), Ok(kept("Later", false)));
        assert_eq!(
            (p.current, p.list.pop().unwrap().name.as_str()),
            (before, "Later")
        );
        assert!(p.keep_list("Default", list(), None).is_err());
        p.add_list("Friend", list(), None, &g).unwrap();
        assert_eq!(state(&g), "b+ a+ extra-");
        let view = p.view(&mods::list(&g));
        assert!(!view.edited);
        assert_eq!((view.list[1].on, view.other_versions.len()), (4, 1));
        assert_eq!(view.other_versions[0].wants, "1.1");
        let ghosts = [("x".into(), None), ("y".into(), Some("b".into()))];
        assert_eq!(gone(&p, &g), ghosts);
        assert_eq!(
            p.page_of("x").as_deref(),
            Some("https://www.nexusmods.com/defilade/mods/7")
        );
        assert_eq!(p.page_of("y"), None);

        // Passing it on keeps what is still missing.
        let again = share::read(&p.share(&mods::list(&g), None).text).unwrap();
        let ids: Vec<_> = again.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["x", "b", "y", "a"]);
        assert_eq!(
            (again.items[0].mod_id, again.items[3].version.as_str()),
            (Some(7), "1.0")
        );

        // It survives being written, and a mod that arrives takes its place.
        let file = t.path().join("presets.json");
        p.write(&file, &g).unwrap();
        let mut p = Presets::read(&file, &[]).unwrap();
        for (id, want) in [("y", "b+ y+ a+ extra-"), ("x", "x+ b+ y+ a+ extra-")] {
            let before = mods::list(&g);
            add(&g.mod_roots[0], id, "");
            p.place_new(&before, &g).unwrap();
            assert_eq!(state(&g), want);
        }
        let view = p.view(&mods::list(&g));
        assert!(!view.edited && view.gone.is_empty());
        let kept = p.keep_list("For later", list(), None).unwrap().name;
        let wanted = &p.items(&kept).unwrap()[1];
        assert_eq!((wanted.id.as_str(), wanted.version.as_str()), ("b", "v2.0"));
        assert!(p.items("Nobody's").is_none());
    }

    /// Lists of friends come and go, and mods are switched in between, in any order.
    #[test]
    fn no_order_of_lists_changes_a_preset_of_the_player() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b", "c", "d"] {
            add(&g.mod_roots[0], id, "");
        }
        let file = t.path().join("presets.json");
        let ids = |p: &Preset| -> Vec<(String, bool)> {
            p.mods.iter().map(|m| (m.id.clone(), m.on)).collect()
        };
        let mut seed = 5u32;
        let mut pick = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % n
        };
        let mut p = Presets::read(&file, &mods::list(&g)).unwrap();
        let mut mine = ids(&p.list[0]);
        let mut kept = None;
        for step in 0..400 {
            let on: Vec<&str> = ["a", "b", "c", "d", "x"]
                .into_iter()
                .filter(|_| pick(2) == 0)
                .collect();
            let lines: Vec<String> = (on.iter().enumerate())
                .map(|(i, id)| format!("{}. {id} | 1 | {id} | #7", i + 1))
                .collect();
            let list = share::read(&lines.join("\n"));
            let any = p.list[pick(p.list.len())].name.clone();
            let now = mods::list(&g);
            match pick(7) {
                0 | 1 if list.is_ok() => {
                    let list = list.unwrap();
                    let name = p.preview(list.clone(), &now).name;
                    kept = p
                        .keep_list(&name, list, kept.as_deref())
                        .ok()
                        .map(|k| k.name);
                }
                2 if list.is_ok() => {
                    let shown = p.preview(list.clone().unwrap(), &now);
                    let instead = shown.earlier.filter(|_| pick(2) == 0);
                    let _ = p.add_list(&shown.name, list.unwrap(), instead.as_deref(), &g);
                }
                3 => p.switch(&any, &g).unwrap(),
                4 if any != "Default" => p.delete(&any, &g).unwrap(),
                5 => {
                    let m = &now[pick(now.len())];
                    mods::set_enabled(&g, m.root, &m.entry, m.active_folder, !m.enabled).unwrap();
                }
                6 if any != "Default" => {
                    let _ = p.rename(&any, &format!("Mine {}", pick(5)));
                }
                _ => {
                    p.save(&g).unwrap();
                    if p.list[p.current].name == "Default" {
                        mine = ids(&p.list[p.current]);
                    }
                }
            }
            p.write(&file, &g).unwrap();
            p = Presets::read(&file, &mods::list(&g)).unwrap();
            let own = p.list.iter().find(|p| p.name == "Default").unwrap();
            assert_eq!(ids(own), mine, "step {step}");
            let mut names: Vec<_> = p.list.iter().map(|p| p.name.to_lowercase()).collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), p.list.len(), "step {step}");
            assert!(p.current < p.list.len());
            assert_eq!(mods::list(&g).len(), 4, "step {step}");
        }
    }

    /// A match with another player's list, and afterwards everything is as the player had it.
    #[test]
    fn a_visit_to_another_players_list_leaves_nothing_behind() {
        let mut seed = 7_u32;
        let mut dice = |sides: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % sides
        };
        for _ in 0..40 {
            let t = tempfile::tempdir().unwrap();
            let g = game(t.path());
            let ids = ["a", "b", "c", "d", "e"];
            for id in ids {
                add(&g.mod_roots[dice(2) as usize], id, "");
                if dice(2) == 0 {
                    let m = mods::list(&g).into_iter().find(|m| m.id == id).unwrap();
                    let json = format!(r#"{{"id":"{id}","priority":{}}}"#, dice(9) * 25);
                    fs::write(mods::path_of(&g, &m).join("mod.json"), json).unwrap();
                }
            }
            let mut keys: Vec<Key> = mods::list(&g).iter().map(Key::of).collect();
            for i in 0..keys.len() {
                keys.swap(i, dice(5) as usize);
            }
            order::set(&g, &keys).unwrap();
            for m in mods::list(&g) {
                if dice(3) == 0 {
                    mods::set_enabled(&g, m.root, &m.entry, true, false).unwrap();
                }
            }
            let config = g.loader_config.clone().unwrap();
            fs::create_dir_all(config.parent().unwrap()).unwrap();
            fs::write(
                &config,
                r#"{"disabled_mods":[],"mod_settings":{"a":{"size":2}}}"#,
            )
            .unwrap();
            let all = || (state(&g), fs::read_to_string(&config).unwrap());
            let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
            let before = all();

            let mut text = String::from("Defilade mod list \"Host\": mods\n");
            for n in 1..=dice(6) {
                let id = ["a", "b", "c", "d", "e", "x"][dice(6) as usize];
                if !text.contains(&format!("| {id} |")) {
                    text += &format!("{n}. M | 1 | {id} | #7\n");
                }
            }
            if let Ok(list) = share::read(&text) {
                p.keep_list("Host", list, None).unwrap();
                p.switch("Host", &g).unwrap();
                p.switch("Default", &g).unwrap();
            }
            assert_eq!(all(), before, "{text}");
            assert!(!p.view(&mods::list(&g)).edited);
        }
    }

    #[test]
    fn a_newer_list_of_the_same_lobby_replaces_the_one_before() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let mut p = Presets::read(&t.path().join("none"), &[]).unwrap();
        let list = |id: &str| share::read(&format!("1. X | 1 | {id} | #1")).unwrap();
        let names =
            |p: &Presets| -> Vec<String> { p.list.iter().map(|p| p.name.clone()).collect() };
        p.keep_list("Lobby of Ann", list("a"), None).unwrap();
        p.keep_list("Lobby of Ann", list("b"), Some("Lobby of Ann"))
            .unwrap();
        assert_eq!(names(&p), ["Default", "Lobby of Ann"]);
        assert_eq!(p.list[1].mods[0].id, "b");
        // Never the one in use, and never at the price of a name that is taken.
        assert!(p.keep_list("Default", list("c"), Some("Default")).is_err());
        p.switch("Lobby of Ann", &g).unwrap();
        p.keep_list("Again", list("c"), Some("Lobby of Ann"))
            .unwrap();
        assert_eq!(names(&p), ["Default", "Lobby of Ann", "Again"]);
        assert_eq!(p.current, 1);
        p.keep_list("Last", list("d"), Some("gone")).unwrap();
        assert_eq!(p.list.len(), 4);
    }

    #[test]
    fn names_in_a_list_never_reach_the_disk() {
        let t = tempfile::tempdir().unwrap();
        let g = game(&t.path().join("game"));
        add(&g.mod_roots[0], "a", "");
        let outside = t.path().join("x");
        add(t.path(), "x", "");
        let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
        let text = "1. X | 1 | ../../x | #1\n2. Y | 1 | C:\\Windows | #1\n3. A | 1 | a | #1";
        p.add_list("Bad", share::read(text).unwrap(), None, &g)
            .unwrap();
        assert!(outside.join("mod.json").is_file());
        assert_eq!(state(&g), "a+");
        assert_eq!(gone(&p, &g).len(), 2);
    }

    #[test]
    fn removing_a_mod_takes_it_out_of_the_current_preset_only() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "a", "");
        add(&g.mod_roots[0], "b", "");
        let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
        p.add("Other", false, &g).unwrap();
        let m = mods::list(&g).remove(0);
        mods::remove(&g, 0, "a", true).unwrap();
        p.removed(&m, &mods::list(&g));
        assert!(gone(&p, &g).is_empty() && !p.view(&mods::list(&g)).edited);
        p.switch("Default", &g).unwrap();
        assert_eq!(gone(&p, &g).len(), 1);
    }

    #[test]
    fn turns_on_one_of_two_copies() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "a", "");
        add(&g.mod_roots[1], "a", "");
        let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
        for root in [0, 1] {
            mods::set_enabled(&g, root, "a", true, false).unwrap();
        }
        // The window asks about exactly the copy that gets turned on.
        let on = |p: &Presets| {
            let mods = p.view(&mods::list(&g)).list.remove(0).mods;
            mods.iter()
                .map(|k| (k.root, k.active_folder))
                .collect::<Vec<_>>()
        };
        assert_eq!(on(&p), [(0, false)]);
        p.switch("Default", &g).unwrap();
        assert_eq!(state(&g), "a+ a-");
        assert_eq!(on(&p), [(0, true)]);
        assert!(!p.view(&mods::list(&g)).edited);
    }

    #[test]
    fn a_second_copy_stops_a_switch_before_it_starts() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b", "c"] {
            add(&g.mod_roots[0], id, "");
        }
        let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
        p.list.push(Preset {
            name: "Nothing".into(),
            mods: vec![],
            settings: None,
        });
        // Someone unpacks a new version by hand while the old one is off.
        add(&t.path().join("mods_disabled"), "b", "");
        assert!(p.switch("Nothing", &g).unwrap_err().contains("two copies"));
        assert_eq!(state(&g), "a+ b+ b- c+");
        mods::remove(&g, 0, "b", false).unwrap();
        p.switch("Nothing", &g).unwrap();
        assert_eq!(state(&g), "a- b- c-");
    }

    #[test]
    fn checks_names_and_damaged_files() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let mut p = Presets::read(&t.path().join("none"), &[]).unwrap();
        assert!(p.add("  ", false, &g).is_err());
        assert!(p.add("default", false, &g).is_err());
        assert!(p.add(&"x".repeat(61), false, &g).is_err());
        p.rename("Default", "DEFAULT").unwrap();
        assert!(p.rename("Default", "x").is_err());

        let file = t.path().join("bad.json");
        for bad in ["{", r#"{"current":0,"list":[]}"#] {
            fs::write(&file, bad).unwrap();
            assert!(Presets::read(&file, &[]).is_err());
            assert!(Presets::is_damaged(&file));
            crate::set_aside(&file).unwrap();
            assert!(!Presets::is_damaged(&file));
            Presets::read(&file, &[]).unwrap().write(&file, &g).unwrap();
            assert!(!Presets::is_damaged(&file));
        }
        // Both damaged ones are still there.
        for (name, text) in [("bad.damaged.json", "{"), ("bad.damaged-2.json", "[]}")] {
            let kept = fs::read_to_string(t.path().join(name)).unwrap();
            assert!(kept.ends_with(text), "{name}");
        }
    }

    #[test]
    fn half_a_switch_is_undone() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        for id in ["a", "b", "c"] {
            add(&g.mod_roots[0], id, "");
        }
        let mut p = Presets::read(&t.path().join("presets.json"), &mods::list(&g)).unwrap();
        p.add("Two", false, &g).unwrap();
        mods::set_enabled(&g, 0, "a", true, false).unwrap();
        p.save(&g).unwrap();
        p.switch("Default", &g).unwrap();
        mods::set_enabled(&g, 0, "b", true, false).unwrap();
        mods::set_enabled(&g, 0, "c", true, false).unwrap();
        // Two turns off a and turns on b and c, but something is where c has to go.
        let before = state(&g);
        fs::create_dir_all(g.mod_roots[0].join("c/x")).unwrap();
        let problem = p.switch("Two", &g).unwrap_err();
        assert!(
            problem.ends_with("Your mods are as they were."),
            "{problem}"
        );
        fs::remove_dir_all(g.mod_roots[0].join("c")).unwrap();
        assert_eq!(state(&g), before);
        p.switch("Two", &g).unwrap();
        assert_eq!(state(&g), "a- b+ c+");
    }

    #[test]
    fn a_failed_save_does_not_cost_the_shared_settings() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "a", "");
        let script = "func _init():\n\tapi.register_setting(\"size\", {\"type\": \"int\", \"default\": 1})\n";
        fs::write(g.mod_roots[0].join("a/main.gd"), script).unwrap();
        let config = g.loader_config.clone().unwrap();
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        let set = |n: i64| {
            let key = Key::of(&mods::list(&g)[0]);
            settings::set(&g, &key, "size", n.into()).unwrap();
        };
        let size = || settings::config(&g).unwrap()["mod_settings"]["a"]["size"].clone();
        let file = t.path().join("presets.json");
        let read = || Presets::read(&file, &mods::list(&g)).unwrap();

        set(2);
        let mut p = read();
        p.add("Hard", true, &g).unwrap();
        p.write(&file, &g).unwrap();
        set(7);
        p.save(&g).unwrap();
        p.write(&file, &g).unwrap();
        p.switch("Default", &g).unwrap();
        p.write(&file, &g).unwrap();
        assert_eq!(size(), 2);

        // Something is in the way, so the presets can't be saved.
        let block = crate::files::tests::block(&t.path().join("presets.json.tmp"));
        let mut p = read();
        assert!(p.can_save(&file).is_err());
        p.switch("Hard", &g).unwrap();
        assert!(p.write(&file, &g).is_err());
        assert_eq!(size(), 2);
        block.iter().for_each(|b| fs::remove_dir(b).unwrap());

        // The settings can't be saved, so the presets stay as they were.
        let before = fs::read(&file).unwrap();
        crate::files::tests::block(&config.with_extension("json.tmp"));
        let mut p = read();
        p.switch("Hard", &g).unwrap();
        assert!(p.write(&file, &g).is_err());
        assert_eq!((size(), fs::read(&file).unwrap()), (2.into(), before));
    }
}
