//! Settings changed to end a clash, so each change can be undone.
//!
//! The values themselves are in DefiladeSE's settings file, under the mod's id, so they
//! survive an update of the mod. This only remembers what was there before.

use crate::{ctx, game::Game, order::Key, settings, write_json, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub mod_id: String,
    pub mod_name: String,
    pub setting: String,
    pub label: String,
    /// Nothing if the mod was still using its own default.
    before: Option<Value>,
    pub after: Value,
    /// What the person saw before, which is the default if nothing was saved.
    pub shown: Value,
}

fn read(file: &Path) -> Result<Vec<Choice>> {
    if !file.exists() {
        return Ok(vec![]);
    }
    let bytes = ctx(fs::read(file), "Could not read your clash choices")?;
    serde_json::from_slice(&bytes).map_err(|_| {
        format!(
            "Your clash choices file is damaged. Fix or delete {}",
            file.display()
        )
    })
}

pub fn is_damaged(file: &Path) -> bool {
    crate::is_damaged(file, |_: &Vec<Choice>| true)
}

fn write(file: &Path, list: &[Choice]) -> Result<()> {
    let what = "Could not save your choice";
    if let Some(dir) = file.parent() {
        ctx(fs::create_dir_all(dir), what)?;
    }
    write_json(file, &json!(list), what)
}

/// The choices that still hold. One that was changed elsewhere since then doesn't.
pub fn list(game: &Game, file: &Path) -> Result<Vec<Choice>> {
    let mut list = read(file)?;
    list.retain(|c| {
        let now = settings::saved(game, &c.mod_id, &c.setting);
        now.is_ok_and(|v| v.as_ref() == Some(&c.after))
    });
    Ok(list)
}

pub(crate) fn set(game: &Game, file: &Path, key: &Key, setting: &str, to: Value) -> Result<()> {
    let (id, name) = settings::owner(game, key)?;
    let known = settings::list(game, key)?;
    let known = known.into_iter().find(|s| s.key == setting);
    let known = known.ok_or("That setting is no longer there")?;
    let mut all = list(game, file)?;
    let before = settings::saved(game, &id, setting)?;
    let same = |c: &Choice| c.mod_id == id && c.setting == setting;
    let old = all.iter().position(same).map(|i| all.remove(i));
    let (first, shown) = match old {
        Some(c) => (c.before, c.shown),
        None => (before.clone(), known.value),
    };
    if shown != to {
        all.push(Choice {
            mod_id: id.clone(),
            mod_name: name,
            setting: setting.into(),
            label: known.label,
            before: first,
            after: to.clone(),
            shown,
        });
    }
    settings::set(game, key, setting, to)?;
    write(file, &all).or_else(|e| {
        settings::restore(game, &id, setting, before)?;
        Err(e)
    })
}

/// Works without the mod being there, because only its saved value changes.
pub fn undo(game: &Game, file: &Path, mod_id: &str, setting: &str) -> Result<()> {
    let mut all = list(game, file)?;
    let same = |c: &Choice| c.mod_id == mod_id && c.setting == setting;
    let i = all.iter().position(same);
    let i = i.ok_or("That was already changed back, or changed again in the game")?;
    let c = all.remove(i);
    settings::restore(game, mod_id, setting, c.before)?;
    write(file, &all)
}
