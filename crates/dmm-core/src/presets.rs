//! Named mod lists: which mods are on, and the order they load in. Mod settings are not
//! part of a preset. Mods are matched by id, so a preset survives updates and reinstalls.
//!
//! A preset can also want mods that aren't installed, mostly because it was made from a list
//! someone shared. It keeps those until they are installed or taken out.

use crate::{
    ctx,
    game::Game,
    is_damaged,
    mods::{self, Mod},
    nexus, order,
    share::{self, Item, List, Shared},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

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
}

/// Never empty: there is always a current preset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Presets {
    current: usize,
    list: Vec<Preset>,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub name: String,
    pub on: usize,
    pub current: bool,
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

impl Presets {
    /// Reads the saved presets. Before there are any, the mods as they are now become one.
    pub fn read(file: &Path, mods: &[Mod]) -> Result<Presets> {
        if !file.exists() {
            return Ok(Presets {
                current: 0,
                list: vec![Preset {
                    name: "Default".into(),
                    mods: snapshot(mods),
                }],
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

    pub fn write(&self, file: &Path) -> Result<()> {
        let json = serde_json::to_value(self).map_err(|e| e.to_string())?;
        if let Some(dir) = file.parent() {
            ctx(fs::create_dir_all(dir), "Could not save your presets")?;
        }
        write_json(file, &json, "Could not save your presets")
    }

    pub fn view(&self, mods: &[Mod]) -> View {
        let summary = |(i, p): (usize, &Preset)| Summary {
            name: p.name.clone(),
            on: p.mods.iter().filter(|e| e.on).count(),
            current: i == self.current,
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

    /// Saves the mods as they are now as a new preset, and makes it the current one.
    pub fn add(&mut self, name: &str, mods: &[Mod]) -> Result<()> {
        let name = self.usable(name, None)?;
        let mods = with_gone(&self.list[self.current].mods, mods);
        self.list.push(Preset { name, mods });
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
        }
    }

    /// Makes a preset of a shared list and switches to it.
    pub fn add_list(&mut self, name: &str, list: List, game: &Game) -> Result<()> {
        let name = self.usable(name, None)?;
        let entry = |i: Item| Entry {
            id: i.id,
            name: i.name,
            on: true,
            wants: Some(i.version),
            mod_id: i.mod_id,
        };
        let preset = Preset {
            name,
            mods: list.items.into_iter().map(entry).collect(),
        };
        preset.apply(game)?;
        self.list.push(preset);
        self.current = self.list.len() - 1;
        Ok(())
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
            self.list[self.current].mods.retain(|e| e.id != id);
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
    pub fn save(&mut self, mods: &[Mod]) {
        let p = &mut self.list[self.current];
        p.mods = with_gone(&p.mods, mods);
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let i = self.find(from)?;
        self.list[i].name = self.usable(to, Some(i))?;
        Ok(())
    }

    /// Turns mods on and off, and orders them, to match a preset.
    pub fn switch(&mut self, name: &str, game: &Game) -> Result<()> {
        let i = self.find(name)?;
        self.list[i].apply(game)?;
        self.current = i;
        Ok(())
    }

    /// Deleting the current preset switches to the first one left.
    pub fn delete(&mut self, name: &str, game: &Game) -> Result<()> {
        let i = self.find(name)?;
        if self.list.len() == 1 {
            return Err("The last preset can't be deleted".into());
        }
        if i == self.current {
            let next = usize::from(i == 0);
            self.list[next].apply(game)?;
            self.current = next;
        }
        self.list.remove(i);
        self.current -= usize::from(self.current > i);
        Ok(())
    }
}

impl Preset {
    fn apply(&self, game: &Game) -> Result<()> {
        let wants = |m: &Mod| self.mods.iter().any(|e| e.on && e.id == m.id);
        let mods = mods::list(game);
        let mods: Vec<&Mod> = mods.iter().filter(|m| m.problem.is_none()).collect();
        // Before anything moves, so that this can't stop halfway.
        let off = mods.iter().filter(|m| m.enabled && !wants(m));
        for m in off.clone() {
            let same = |o: &&&Mod| o.root == m.root && o.entry == m.entry && !o.active_folder;
            if mods.iter().any(|o| same(&o)) {
                return Err(format!(
                    "You have two copies of {}, one on and one off. Remove one of them first.",
                    m.name
                ));
            }
        }
        for m in off {
            mods::set_enabled(game, m.root, &m.entry, m.active_folder, false)?;
        }
        for (i, m) in mods
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.enabled && wants(m))
        {
            // With two copies of a mod, one of them being on is enough.
            let twin = |(j, o): (usize, &&Mod)| o.id == m.id && (o.enabled || j < i);
            if !mods.iter().enumerate().any(twin) {
                mods::set_enabled(game, m.root, &m.entry, m.active_folder, true)?;
            }
        }
        let ids: Vec<&str> = self.mods.iter().map(|e| e.id.as_str()).collect();
        order::set_ids(game, &ids)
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
        p.add(" Realism ", &mods::list(&g)).unwrap();
        assert_eq!(state(&g), "c+ b+ a-");
        p.write(&file).unwrap();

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
    fn copes_with_mods_that_come_and_go() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "a", "");
        add(&g.mod_roots[0], "b", "");
        let mut p = Presets::read(&t.path().join("none"), &mods::list(&g)).unwrap();
        mods::remove(&g, 0, "a", true).unwrap();
        // Kept until the person takes it out, also when saving.
        p.save(&mods::list(&g));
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

        assert!(p.add_list("Default", list(), &g).is_err());
        assert_eq!(state(&g), "a+ b+ extra+");
        p.add_list("Friend", list(), &g).unwrap();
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
        p.write(&file).unwrap();
        let p = Presets::read(&file, &[]).unwrap();
        for (id, want) in [("y", "b+ y+ a+ extra-"), ("x", "x+ b+ y+ a+ extra-")] {
            let before = mods::list(&g);
            add(&g.mod_roots[0], id, "");
            p.place_new(&before, &g).unwrap();
            assert_eq!(state(&g), want);
        }
        let view = p.view(&mods::list(&g));
        assert!(!view.edited && view.gone.is_empty());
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
        p.add_list("Bad", share::read(text).unwrap(), &g).unwrap();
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
        p.add("Other", &mods::list(&g)).unwrap();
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
        p.switch("Default", &g).unwrap();
        assert_eq!(state(&g), "a+ a-");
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
        let mut p = Presets::read(&t.path().join("none"), &[]).unwrap();
        assert!(p.add("  ", &[]).is_err());
        assert!(p.add("default", &[]).is_err());
        assert!(p.add(&"x".repeat(61), &[]).is_err());
        p.rename("Default", "DEFAULT").unwrap();
        assert!(p.rename("Default", "x").is_err());

        let file = t.path().join("bad.json");
        for bad in ["{", r#"{"current":0,"list":[]}"#] {
            fs::write(&file, bad).unwrap();
            assert!(Presets::read(&file, &[]).is_err());
            assert!(Presets::is_damaged(&file));
            crate::set_aside(&file).unwrap();
            assert!(!Presets::is_damaged(&file));
            Presets::read(&file, &[]).unwrap().write(&file).unwrap();
            assert!(!Presets::is_damaged(&file));
        }
        // Both damaged ones are still there.
        for (name, text) in [("bad.damaged.json", "{"), ("bad.damaged-2.json", "[]}")] {
            let kept = fs::read_to_string(t.path().join(name)).unwrap();
            assert!(kept.ends_with(text), "{name}");
        }
    }
}
