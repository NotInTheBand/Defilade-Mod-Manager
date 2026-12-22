//! Named mod lists: which mods are on, and the order they load in. Mod settings are not
//! part of a preset. Mods are matched by id, so a preset survives updates and reinstalls.

use crate::{
    ctx,
    game::Game,
    mods::{self, Mod},
    order, write_json, Result,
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
    /// Names of mods the current preset turns on that are not installed.
    pub gone: Vec<String>,
}

fn snapshot(name: String, mods: &[Mod]) -> Preset {
    let mut entries: Vec<Entry> = Vec::new();
    for m in mods.iter().filter(|m| m.problem.is_none()) {
        match entries.iter_mut().find(|e| e.id == m.id) {
            Some(e) => e.on |= m.enabled,
            None => entries.push(Entry {
                id: m.id.clone(),
                name: m.name.clone(),
                on: m.enabled,
            }),
        }
    }
    Preset {
        name,
        mods: entries,
    }
}

impl Presets {
    /// Reads the saved presets. Before there are any, the mods as they are now become one.
    pub fn read(file: &Path, mods: &[Mod]) -> Result<Presets> {
        if !file.exists() {
            return Ok(Presets {
                current: 0,
                list: vec![snapshot("Default".into(), mods)],
            });
        }
        let bytes = ctx(fs::read(file), "Could not read your presets")?;
        let saved = serde_json::from_slice::<Presets>(&bytes).ok();
        saved.filter(|p| p.current < p.list.len()).ok_or_else(|| {
            format!(
                "Your presets file is damaged. Fix or delete {}",
                file.display()
            )
        })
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
        let now = snapshot(String::new(), mods).mods;
        let installed = |id: &str| now.iter().any(|e| e.id == id);
        let on = |list: &[Entry], id: &str| list.iter().any(|e| e.on && e.id == id);
        let gone = saved.iter().filter(|e| e.on && !installed(&e.id));
        let gone: Vec<String> = gone.map(|e| e.name.clone()).collect();
        let switched = now.iter().any(|e| e.on != on(saved, &e.id));

        // Compare with what applying it would give, not with its raw list: a mod can start
        // to need another one after the preset was saved.
        let ids: Vec<&str> = saved.iter().map(|e| e.id.as_str()).collect();
        let shared = |mods: Vec<Mod>| -> Vec<String> {
            let mods = mods.into_iter().map(|m| m.id);
            mods.filter(|id| ids.contains(&id.as_str())).collect()
        };
        let readable: Vec<Mod> = mods
            .iter()
            .filter(|m| m.problem.is_none())
            .cloned()
            .collect();
        let moved = shared(order::with_ids_first(readable.clone(), &ids)) != shared(readable);
        View {
            list: self.list.iter().enumerate().map(summary).collect(),
            edited: switched || moved || !gone.is_empty(),
            gone,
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
        self.list.push(snapshot(name, mods));
        self.current = self.list.len() - 1;
        Ok(())
    }

    /// Updates the current preset to the mods as they are now.
    pub fn save(&mut self, mods: &[Mod]) {
        let p = &mut self.list[self.current];
        *p = snapshot(std::mem::take(&mut p.name), mods);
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
        for m in mods.iter().filter(|m| m.enabled && !wants(m)) {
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
        let view = p.view(&mods::list(&g));
        assert!(view.edited);
        assert_eq!(view.gone, ["a"]);
        p.switch("Default", &g).unwrap();
        p.save(&mods::list(&g));
        assert!(!p.view(&mods::list(&g)).edited);

        // A new mod only counts as a change once it is on. Switching turns it off.
        add(&g.mod_roots[0], "new", "");
        assert!(p.view(&mods::list(&g)).edited);
        p.switch("Default", &g).unwrap();
        assert_eq!(state(&g), "b+ new-");
        assert!(!p.view(&mods::list(&g)).edited);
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
        }
    }
}
