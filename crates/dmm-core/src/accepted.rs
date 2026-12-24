//! Looks after the list of what the player accepted for each mod while mods run. A mod can
//! write to that file, so that its next version isn't asked about.
//!
//! The manager doesn't write the list while the game runs. What the player accepts then, it tells
//! the guard, which writes it down itself. So any other change came from something else, and the
//! list is put back.

use crate::{check::Trusted, files};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Far more than anyone's list. Nothing larger is kept in memory.
const MAX_SIZE: u64 = 4 * 1024 * 1024;

pub(crate) struct Accepted {
    file: PathBuf,
    /// From when the game last wasn't running, so before any mod ran. The inner one is
    /// nothing if there was no file. The outer one is if it couldn't be read, or if the game
    /// was already running.
    before: Option<Option<Vec<u8>>>,
    running: bool,
    pub changed: Changed,
}

/// What something else wrote into the list.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Changed {
    pub changed: bool,
    /// It couldn't be put back.
    pub left: bool,
    /// Ids of mods for which it said that more was accepted.
    pub mods: Vec<String>,
}

fn read(file: &Path) -> io::Result<Option<Vec<u8>>> {
    let opened = match fs::File::open(file) {
        Ok(opened) => opened,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    opened.take(MAX_SIZE).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

/// Nothing if it can't be read to its end, because that could never be put back.
fn whole(file: &Path) -> Option<Option<Vec<u8>>> {
    let bytes = read(file).ok()?;
    let all = bytes.as_ref().is_none_or(|b| (b.len() as u64) < MAX_SIZE);
    all.then_some(bytes)
}

impl Accepted {
    /// `running` if the game is already open, so that nothing from before is known.
    pub fn new(file: &Path, running: bool) -> Accepted {
        Accepted {
            file: file.into(),
            before: whole(file).filter(|_| !running),
            running: false,
            changed: Changed::default(),
        }
    }

    /// Called again and again with whether the game runs. The player can still accept
    /// something until it does, and again once it has closed.
    pub fn look(&mut self, running: bool) {
        if running {
            self.running = true;
            return;
        }
        // Tries again at the next look if this fails.
        if self.running && self.put_back().is_err() {
            return;
        }
        self.running = false;
        self.before = whole(&self.file);
    }

    /// The player accepted more while the game runs. The window told us, so it is no change of
    /// something else.
    pub fn add(&mut self, more: Trusted) {
        if self.running {
            // Only to note what was changed. The list is written below either way.
            let _ = self.put_back();
        }
        let known = match self.running {
            true => self.before.clone(),
            false => None,
        };
        // Nothing is known from before if the game was already open when this began.
        let known = known.or_else(|| whole(&self.file)).unwrap_or_default();
        let mut all = Trusted::parse(known.as_deref().unwrap_or_default());
        all.extend(more);
        let Ok(bytes) = serde_json::to_vec_pretty(&all) else {
            return;
        };
        // If this fails, it is tried again when the game has closed.
        let _ = files::replace(&self.file, |f| f.write_all(&bytes));
        self.before = Some(Some(bytes));
    }

    fn put_back(&mut self) -> io::Result<()> {
        let Some(before) = &self.before else {
            return Ok(());
        };
        let now = read(&self.file);
        if now.as_ref().is_ok_and(|now| now == before) {
            return Ok(());
        }
        let list = |bytes: Option<&[u8]>| Trusted::parse(bytes.unwrap_or_default());
        let now = now.ok().flatten();
        let more = list(now.as_deref()).more_than(&list(before.as_deref()));
        self.changed.mods.extend(more);
        self.changed.mods.sort();
        self.changed.mods.dedup();
        self.changed.changed = true;
        self.changed.left = true;
        match before {
            Some(before) => files::replace(&self.file, |f| f.write_all(before))?,
            None => fs::remove_file(&self.file)?,
        }
        self.changed.left = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = r#"{"maps": ["internet"]}"#;
    const FORGED: &str = r#"{"maps": ["internet"], "bad": ["internet"]}"#;

    #[test]
    fn puts_back_only_what_changed_while_the_game_ran() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("trusted.json");
        let mut a = Accepted::new(&file, false);
        // The player accepts something after pressing Play, before the game is there.
        fs::write(&file, OWN).unwrap();
        a.look(false);
        a.look(true);
        fs::write(&file, FORGED).unwrap();
        a.look(true);
        a.look(false);
        assert_eq!(fs::read_to_string(&file).unwrap(), OWN);
        assert!(a.changed.changed);
        assert_eq!(a.changed.mods, ["bad"]);
        // And again after it has closed.
        fs::write(&file, FORGED).unwrap();
        a.look(false);
        assert_eq!(fs::read_to_string(&file).unwrap(), FORGED);
        // The game can come back by itself.
        a.look(true);
        fs::write(&file, "broken").unwrap();
        a.look(false);
        assert_eq!(fs::read_to_string(&file).unwrap(), FORGED);
        assert_eq!(a.changed.mods, ["bad"]);
    }

    #[test]
    fn writes_down_what_the_player_accepts_during_a_game() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("trusted.json");
        let mut a = Accepted::new(&file, false);
        a.look(true);
        a.add(Trusted::parse(br#"{"new": ["internet"]}"#));
        let has = |id: &str| fs::read_to_string(&file).unwrap().contains(id);
        assert!(has("new") && !a.changed.changed);
        fs::write(&file, FORGED).unwrap();
        a.add(Trusted::parse(OWN.as_bytes()));
        assert!(has("new") && has("maps") && !has("bad"));
        assert_eq!(a.changed.mods, ["bad", "maps"]);
        fs::write(&file, FORGED).unwrap();
        a.look(false);
        assert!(has("new") && has("maps") && !has("bad") && !a.changed.left);
    }

    #[test]
    fn a_list_that_was_not_there_goes_away_again() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("trusted.json");
        let mut a = Accepted::new(&file, false);
        a.look(true);
        fs::write(&file, FORGED).unwrap();
        a.look(false);
        assert!(!file.exists());
        assert_eq!(a.changed.mods, ["bad", "maps"]);
    }

    #[test]
    fn tells_when_it_could_not_put_the_list_back() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("trusted.json");
        fs::write(&file, OWN).unwrap();
        let mut a = Accepted::new(&file, false);
        a.look(true);
        fs::remove_file(&file).unwrap();
        fs::create_dir_all(file.join("in the way")).unwrap();
        a.look(false);
        assert!(a.changed.changed && a.changed.left);
        // It isn't in the way any more at the next look.
        fs::remove_dir_all(&file).unwrap();
        a.look(false);
        assert_eq!(fs::read_to_string(&file).unwrap(), OWN);
        assert!(a.changed.changed && !a.changed.left);
    }

    #[test]
    fn says_nothing_about_a_game_it_came_too_late_for() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("trusted.json");
        fs::write(&file, OWN).unwrap();
        let mut a = Accepted::new(&file, true);
        a.look(true);
        fs::write(&file, FORGED).unwrap();
        a.look(false);
        assert_eq!(fs::read_to_string(&file).unwrap(), FORGED);
        assert_eq!(a.changed, Changed::default());
    }
}
