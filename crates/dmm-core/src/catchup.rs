//! dmm-lobby-mods-not-for-release
//!
//! Closing the running game and coming back to the same lobby, for mods that only a restart can
//! bring in. `lobby/catchup.gd` says which lobby it is, closes the game, and tells after the start
//! whether it got in. Only in development builds, like the rest of `lobby`.
//!
//! The way back is on disk from the moment the game agrees to close until the player is in the
//! lobby or gives it up, so that nothing that happens in between can lose it.

use crate::{
    game::{Game, APP_ID},
    lobby,
    mods::read_json,
    session,
    text::one_line,
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const HERE: &str = "here.json";
const LEAVE: &str = "leave.json";
const LEFT: &str = "left.json";
const BACK: &str = "back.json";
const CAME: &str = "came.json";
const WANTED: &str = "wanted.json";
const OPENED: &str = "opened.json";
/// The helper looks every half second.
const ANSWER_TIME: Duration = Duration::from_secs(6);
/// The guard waits until the game has stayed closed, and then cleans up.
const CLOSE_TIME: Duration = Duration::from_secs(90);
/// In seconds. Steam mostly starts the game within a few.
const SLOW: u64 = 40;
/// Longer than the helper waits before it says that it got no answer.
const SILENT: u64 = 240;
/// A lobby is hardly there any more after this long.
const LONGEST: u64 = 3 * 3600;
/// The upper half of Steam's numbers: what kind of thing they name.
const LOBBY: u64 = 0x0186_0000;
const PERSON: u64 = 0x0110_0001;

/// The lobby the running game is in.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    lobby: u64,
    /// Steam wants somebody who is in it.
    person: u64,
    seat: String,
    /// How many are in it, the player included. 0 if the game didn't say.
    pub people: u64,
    /// The player opened it, or has taken it over.
    pub own: bool,
    /// Its match has begun.
    pub begun: bool,
    /// Somebody who is restarting and means to come back to it, or nothing.
    pub away: String,
}

/// Mods can write to these files, so only real numbers of a lobby and a player count.
fn number(value: &Value, kind: u64) -> Option<u64> {
    let text = value.as_str()?;
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let n: u64 = text.parse().ok().filter(|_| digits)?;
    (n >> 32 == kind).then_some(n)
}

/// The game calls its seats things like `w1`.
fn seat(value: &Value) -> String {
    let text = value.as_str().unwrap_or_default();
    let fine = text.len() <= 16 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if fine { text } else { "" }.into()
}

fn folder(game: &Game) -> Option<PathBuf> {
    lobby::folder(game).filter(|d| lobby::is_ours(d))
}

/// The lobby the running game is in.
pub fn here(game: &Game) -> Option<Place> {
    let said = read_json(&folder(game)?.join(HERE)).ok()?;
    Some(Place {
        lobby: number(&said["lobby"], LOBBY)?,
        person: number(&said["with"], PERSON).or_else(|| number(&said["owner"], PERSON))?,
        seat: seat(&said["seat"]),
        people: said["people"].as_f64().map_or(0, |n| n as u64),
        own: said["own"] == json!(true),
        begun: said["match"] != json!(false),
        away: one_line(said["away"].as_str().unwrap_or_default(), 32),
    })
}

/// Ids of mods that are on here in the version the lobby has, but with other files, as the game
/// says. Mods can write to this, so it is only good for a hint.
pub fn other_files(game: &Game) -> Vec<String> {
    const MOST: usize = 500;
    let said = folder(game).and_then(|d| read_json(&d.join(HERE)).ok());
    let said = said.unwrap_or_default();
    let ids = said["other_files"].as_array().into_iter().flatten();
    let ids = ids.filter_map(|id| id.as_str().filter(|id| id.len() <= 400));
    ids.take(MOST).map(String::from).collect()
}

/// The list of the lobby's mods, once the player has pressed "Get missing mods" in the game. Its
/// number tells it from earlier ones, and the last part whether it was opened already. Mods can write to this, so it is worth no more than a pasted
/// list, and `share::read` has to go over it.
pub fn wanted(game: &Game) -> Option<(u64, String, bool)> {
    /// 500 mods with names of the greatest length take less.
    const MOST: u64 = 400_000;
    let dir = folder(game)?;
    let file = dir.join(WANTED);
    if std::fs::metadata(&file).ok()?.len() > MOST {
        return None;
    }
    let said = read_json(&file).ok()?;
    let number = said["number"].as_f64().filter(|n| *n >= 1.0)? as u64;
    let opened = read_json(&dir.join(OPENED)).unwrap_or_default();
    let opened = opened["number"].as_f64() == Some(number as f64);
    Some((number, said["text"].as_str()?.into(), opened))
}

/// Tells the game that the list is open here, so that it can send the player over.
pub fn opened(game: &Game, number: u64) {
    if let Some(dir) = folder(game) {
        let _ = write_json(&dir.join(OPENED), &json!({"number": number}), "");
    }
}

/// The way back to a lobby.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Back {
    /// As text, like in the helper's files.
    lobby: String,
    person: String,
    seat: String,
    /// The preset made from the host's list.
    pub preset: String,
    /// The one to go back to in the end. Empty if there is nothing to go back to.
    pub was: String,
    /// The lobby's preset and `was` of the restart before this one, if there was one.
    before: Option<(String, String)>,
    /// What the preset has and wasn't there at the last start.
    pub lacked: Vec<String>,
    /// Nobody else was in it, so it closed.
    pub alone: bool,
    pub own: bool,
    build: Option<String>,
    at: u64,
    /// The game has been closed since.
    closed: bool,
    /// When Steam was asked to go there, or 0.
    sent: u64,
    /// The player got in.
    arrived: bool,
    /// They were still in it when the game was last seen.
    still: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// The game is still closing.
    Closing,
    /// It is closed, and nobody has asked Steam yet.
    Left,
    /// It closed again, or never came.
    Again,
    Coming,
    /// Steam hasn't started the game yet.
    Slow,
    /// The game runs, but not in the lobby.
    Missed,
    /// Somebody started the game in another way.
    Elsewhere,
    /// The same, and from Steam, so without mods.
    Vanilla,
    Arrived,
    /// Closed again after the player was in the lobby.
    After,
}

/// What can be seen from outside.
#[derive(Default)]
pub struct Seen {
    pub running: bool,
    /// When that game was started, in seconds, or 0 if that isn't known.
    pub since: u64,
    pub guarded: bool,
    /// Steam was asked and hasn't started the game yet.
    pub waiting: bool,
    /// The helper is there. Without it, nobody says where the player is.
    pub helper: bool,
    pub here: Option<Place>,
    /// What the helper said about getting in: the number of the try, and why not.
    pub came: Option<(u64, String)>,
}

impl Seen {
    pub fn of(game: &Game) -> Seen {
        let came = folder(game).and_then(|d| read_json(&d.join(CAME)).ok());
        let since = session::running_since(game.build);
        Seen {
            running: since.is_some(),
            since: since.unwrap_or_default(),
            guarded: session::guarded(game),
            waiting: session::waiting(game),
            helper: folder(game).is_some(),
            here: here(game),
            came: came.and_then(|c| {
                let why = one_line(c["problem"].as_str()?, 200);
                Some((c["number"].as_f64()? as u64, why)).filter(|(_, why)| !why.is_empty())
            }),
        }
    }

    fn active(&self) -> bool {
        self.running || self.guarded
    }
}

impl Back {
    pub fn new(place: &Place, preset: &str, build: Option<String>, now: u64) -> Back {
        Back {
            lobby: place.lobby.to_string(),
            person: place.person.to_string(),
            seat: place.seat.clone(),
            preset: preset.into(),
            alone: place.people == 1,
            own: place.own,
            build,
            at: now,
            ..Back::default()
        }
    }

    /// The player gave a preset another name.
    pub fn follow(&mut self, from: &str, to: &str) {
        let before = self.before.iter_mut().flat_map(|(lobby, own)| [lobby, own]);
        for name in [&mut self.preset, &mut self.was].into_iter().chain(before) {
            if name == from {
                *name = to.into();
            }
        }
    }

    /// The second restart in one evening. The player's own preset is still the one from before
    /// the first.
    pub fn after(mut self, last: Option<&Back>) -> Back {
        self.before = last.and_then(|b| match b.was.is_empty() {
            true => b.before.clone(),
            false => Some((b.preset.clone(), b.was.clone())),
        });
        self
    }

    /// `name` is the preset that was in use until now. Nothing if it is the lobby's already.
    pub fn came_from(&mut self, name: Option<String>) {
        if !self.was.is_empty() {
            return;
        }
        let own = self.before.take().filter(|(lobby, _)| {
            name.as_ref().is_none_or(|n| {
                let rest = n.strip_prefix(lobby.as_str());
                rest.is_some_and(|r| r.is_empty() || r.starts_with(" (unsaved"))
            })
        });
        self.was = own.map(|(_, own)| own).or(name).unwrap_or_default();
    }

    /// They never switched to this preset, so the mods are still those of the restart before.
    fn give_up_preset(&mut self) -> bool {
        let before = self.before.take().filter(|_| self.was.is_empty());
        before
            .map(|(lobby, own)| (self.preset, self.was) = (lobby, own))
            .is_some()
    }

    /// Nothing if there is none, or if the file isn't ours any more.
    pub fn read(file: &Path) -> Option<Back> {
        let back: Back = serde_json::from_value(read_json(file).ok()?).ok()?;
        back.place()?;
        Some(back)
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        write_json(file, &json!(self), "Could not note down the lobby")
    }

    fn place(&self) -> Option<(u64, u64)> {
        let lobby = number(&json!(self.lobby), LOBBY)?;
        Some((lobby, number(&json!(self.person), PERSON)?))
    }

    /// Steam starts the game with this, and the game then joins the lobby by itself. If the game
    /// runs already, it hears of it like of an accepted invitation.
    pub fn link(&self) -> Result<String> {
        let (lobby, person) = self.place().ok_or("There is no lobby to go back to")?;
        Ok(format!("steam://joinlobby/{APP_ID}/{lobby}/{person}"))
    }

    /// Where the player stands now. `None` once there is nothing left to say.
    pub fn look(&mut self, seen: &Seen, now: u64) -> Option<Step> {
        let there = |b: &Back| {
            let here = seen.here.as_ref();
            here.map(|p| p.lobby.to_string() == b.lobby)
        };
        if !seen.active() {
            self.closed = true;
            // The time also counts if the clock was changed.
            if now.abs_diff(self.at) > LONGEST {
                self.give_up_preset();
                if self.was.is_empty() {
                    return None;
                }
                // The lobby is gone by now, but the player's own preset isn't.
                self.gone();
            }
            return Some(match self {
                b if b.arrived => Step::After,
                b if b.sent > 0 => Step::Again,
                _ => Step::Left,
            });
        }
        // Nobody looked between the end of the game that they left with and the start of this one.
        self.closed |= seen.running && seen.since > self.at;
        if !self.closed {
            return Some(Step::Closing);
        }
        let there = there(self);
        if there == Some(false) {
            self.give_up_preset();
        }
        match there {
            Some(true) => {
                (self.arrived, self.still) = (true, true);
                self.at = now;
                return Some(Step::Arrived);
            }
            // They have found another one. Their own preset is still worth a word afterwards.
            Some(false) if self.was.is_empty() => return None,
            Some(false) => {
                self.gone();
                return Some(Step::Arrived);
            }
            None if self.arrived => {
                self.still = false;
                return Some(Step::Arrived);
            }
            None => {}
        }
        if seen.running && !seen.guarded {
            return Some(Step::Vanilla);
        }
        // The player may have switched mods in lobbies off meanwhile.
        if seen.running && !seen.helper && self.sent > 0 {
            self.gone();
            return Some(Step::Arrived);
        }
        if self.sent == 0 {
            return Some(Step::Elsewhere);
        }
        let since = now.abs_diff(self.sent);
        let said = seen.came.as_ref().is_some_and(|(n, _)| *n == self.sent);
        Some(match seen.running {
            true if said || since > SILENT => Step::Missed,
            // It was there and has closed again, before anybody got to see it.
            false if !seen.waiting => Step::Closing,
            false if since > SLOW => Step::Slow,
            _ => Step::Coming,
        })
    }

    /// Steam is asked now. The helper is told, so that it can say whether the game got in.
    pub fn send(&mut self, game: &Game, now: u64) {
        // A number of its own for each try, also within one second.
        self.sent = now.max(self.sent + 1);
        // Nobody may have looked between the end of the last game and this start.
        self.closed = true;
        // They may have been in it before, with a game that has closed since.
        (self.arrived, self.still) = (false, false);
        if let Some(dir) = folder(game) {
            let wish = json!({"number": self.sent, "lobby": self.lobby, "seat": self.seat});
            let _ = write_json(&dir.join(BACK), &wish, "");
        }
    }

    /// Whether Steam was asked to go there and the player hasn't got in yet.
    pub fn sent(&self) -> bool {
        self.sent > 0 && !self.arrived
    }

    /// Whether the game that the player left the lobby with is known to be gone.
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// There is no lobby any more. The game was started all the same.
    pub fn gone(&mut self) {
        (self.arrived, self.still) = (true, false);
    }

    /// What is left once the player gives the lobby up. While they play, their own preset can't
    /// come back yet, so that is offered after the game.
    pub fn forget(mut self, playing: bool) -> Option<Back> {
        // Nobody has offered it yet.
        let unsaid = self.give_up_preset();
        let later = unsaid || playing && self.open() && !self.was.is_empty();
        self.gone();
        later.then_some(self)
    }

    /// Whether the lobby may still be there.
    pub fn open(&self) -> bool {
        !self.alone && (!self.arrived || self.still)
    }

    /// Steam has updated the game since, so the others may have another version.
    pub fn updated(&self, game: &Game) -> bool {
        let now = game.steam_build();
        self.build.is_some() && now.is_some() && now != self.build
    }
}

/// Asks the game to close itself, and returns once everything is as before Play. `keep` gets the
/// lobby as soon as the game has agreed.
pub fn leave(game: &Game, keep: impl FnOnce(&Place) -> Result<()>) -> Result<()> {
    let place = here(game).ok_or("Defilade isn't in a lobby any more")?;
    if place.begun {
        return Err("The match has begun, so Defilade stays open.".into());
    }
    ask(game, ANSWER_TIME).map_err(|e| match session::game_running(game.build) {
        true => e,
        false => "Defilade closed by itself.".into(),
    })?;
    keep(&place)?;
    let begun = Instant::now();
    while session::active(game) {
        if begun.elapsed() > CLOSE_TIME {
            return Err("Defilade is still closing. If it doesn't, press Stop game. You can go back to the lobby afterwards.".into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

fn ask(game: &Game, patience: Duration) -> Result<()> {
    let what = "Could not reach Defilade";
    let dir = folder(game).ok_or(what)?;
    let request = dir.join(LEAVE);
    let last = read_json(&request).unwrap_or_default();
    let number = last["number"].as_f64().unwrap_or(0.0) as u64 + 1;
    write_json(&request, &json!({"number": number}), what)?;
    let answer = || {
        let said = read_json(&dir.join(LEFT)).unwrap_or_default();
        (said["number"].as_f64() == Some(number as f64)).then(|| match said["problem"].as_str() {
            Some("") => Ok(()),
            problem => Err(one_line(problem.unwrap_or(what), 300)),
        })
    };
    let begun = Instant::now();
    while begun.elapsed() < patience {
        if let Some(said) = answer() {
            return said;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // It may not close later, when nobody expects it any more.
    let _ = write_json(&request, &json!({"number": number, "off": true}), what);
    // Unless it read the wish just before that.
    std::thread::sleep(patience.min(Duration::from_millis(700)));
    answer().unwrap_or(Err(
        "Defilade didn't answer. It may be loading, so try again in a moment.".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mods::tests::game, share};
    use std::fs;

    #[test]
    fn only_a_real_open_lobby_counts() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let lobby = "109775241234567890";
        let owner = "76561198000000001";
        assert_eq!(here(&g), None);
        lobby::prepare(&g).unwrap();
        let file = folder(&g).unwrap().join(HERE);
        let say = |lobby: &str, owner: &str, begun: bool| {
            let said = json!({"lobby": lobby, "owner": owner, "match": begun,
                "people": 2.0, "own": true, "seat": "w1; rm"});
            fs::write(&file, said.to_string()).unwrap();
            here(&g)
        };
        let place = say(lobby, owner, false).unwrap();
        assert_eq!((place.people, place.own, &*place.seat), (2, true, ""));
        assert_eq!(
            Back::new(&place, "", None, 1).link().unwrap(),
            format!("steam://joinlobby/5246700/{lobby}/{owner}")
        );
        assert!(say(lobby, owner, true).unwrap().begun);
        assert!(leave(&g, |_| Ok(())).is_err());
        for bad in ["", "7", "+109775241234567890", "1/../../run/1", owner] {
            assert_eq!(say(bad, owner, false), None, "{bad}");
        }
        assert_eq!(say(lobby, lobby, false), None);
        assert!(other_files(&g).is_empty());
        fs::write(&file, r#"{"other_files": ["a", 5, "b"]}"#).unwrap();
        assert_eq!(other_files(&g), ["a", "b"]);
    }

    #[test]
    fn the_game_can_say_no_or_nothing() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        lobby::prepare(&g).unwrap();
        let dir = folder(&g).unwrap();
        let soon = Duration::from_millis(60);
        assert!(ask(&g, soon).unwrap_err().contains("didn't answer"));
        assert_eq!(read_json(&dir.join(LEAVE)).unwrap()["off"], true);
        // Godot writes numbers with a decimal point.
        fs::write(dir.join(LEFT), r#"{"number": 2.0, "problem": "Not now."}"#).unwrap();
        assert_eq!(ask(&g, soon).unwrap_err(), "Not now.");
        fs::write(dir.join(LEFT), r#"{"number": 3.0, "problem": ""}"#).unwrap();
        ask(&g, soon).unwrap();
    }

    #[test]
    fn a_wished_list_is_seen_once() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        assert_eq!(wanted(&g), None);
        lobby::prepare(&g).unwrap();
        let file = folder(&g).unwrap().join(WANTED);
        // As Godot writes it, with milliseconds.
        fs::write(&file, r#"{"number":1790000000123.0,"text":"a list"}"#).unwrap();
        let number = 1_790_000_000_123;
        assert_eq!(wanted(&g), Some((number, "a list".into(), false)));
        opened(&g, number);
        assert_eq!(wanted(&g), Some((number, "a list".into(), true)));
        assert!(lobby::is_ours(&folder(&g).unwrap()));
        for bad in [
            r#"{"number":-5,"text":"a"}"#,
            r#"{"number":5}"#,
            "no",
            &"x".repeat(500_000),
        ] {
            fs::write(&file, bad).unwrap();
            assert_eq!(wanted(&g), None);
        }
    }

    const NUMBER: u64 = 109775241234567890;

    fn place(lobby: u64) -> Place {
        Place {
            lobby,
            person: 76561198000000001,
            seat: "w2".into(),
            people: 3,
            own: false,
            begun: false,
            away: String::new(),
        }
    }

    fn seen(running: bool, guarded: bool, lobby: Option<u64>) -> Seen {
        Seen {
            running,
            since: 0,
            guarded,
            waiting: guarded && !running,
            helper: true,
            here: lobby.map(place),
            came: None,
        }
    }

    #[test]
    fn a_renamed_preset_is_still_the_one_to_go_back_with() {
        let mut b = Back::new(&place(NUMBER), "Lobby of Ann", None, 1000);
        b.was = "Everyday".into();
        b.follow("Lobby of Ann", "Fridays");
        b.follow("Something else", "Other");
        assert_eq!((b.preset.as_str(), b.was.as_str()), ("Fridays", "Everyday"));
        b.follow("Everyday", "Alone");
        assert_eq!((b.preset.as_str(), b.was.as_str()), ("Fridays", "Alone"));
    }

    #[test]
    fn the_way_back_is_there_until_the_player_is() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let file = t.path().join("lobby-back.json");
        let mut b = Back::new(&place(NUMBER), "Lobby of Ann", None, 1000);
        // The file of the game that is closing still names the lobby.
        let closing = seen(true, true, Some(NUMBER));
        assert_eq!(b.look(&closing, 1001), Some(Step::Closing));
        assert_eq!(
            b.look(&seen(false, true, Some(NUMBER)), 1002),
            Some(Step::Closing)
        );
        b.write(&file).unwrap();
        // The manager was closed meanwhile.
        let mut b = Back::read(&file).unwrap();
        let closed = seen(false, false, None);
        assert_eq!(b.look(&closed, 1100), Some(Step::Left));
        assert!(b.open());

        b.send(&g, 1200);
        let starting = seen(false, true, None);
        assert_eq!(b.look(&starting, 1201), Some(Step::Coming));
        assert_eq!(b.look(&starting, 1250), Some(Step::Slow));
        let crashed = Seen {
            waiting: false,
            ..seen(false, true, None)
        };
        assert_eq!(b.look(&crashed, 1250), Some(Step::Closing));
        assert_eq!(b.look(&closed, 1501), Some(Step::Again));

        b.send(&g, 1600);
        let mut menu = seen(true, true, None);
        assert_eq!(b.look(&menu, 1650), Some(Step::Coming));
        menu.came = Some((1200, "An older try.".into()));
        assert_eq!(b.look(&menu, 1650), Some(Step::Coming));
        menu.came = Some((1600, "It is full.".into()));
        assert_eq!(b.look(&menu, 1650), Some(Step::Missed));
        // Another try from the running game.
        b.send(&g, 1600);
        assert_eq!(b.look(&menu, 1650), Some(Step::Coming));
        let there = seen(true, true, Some(NUMBER));
        assert_eq!(b.look(&there, 1660), Some(Step::Arrived));

        // It crashed there, or was closed.
        assert_eq!(b.look(&closed, 9000), Some(Step::After));
        assert!(b.open());
        // The second time it can go wrong as well.
        let mut second = b.clone();
        second.send(&g, 9001);
        menu.came = None;
        assert_eq!(second.look(&menu, 9002), Some(Step::Coming));
        menu.came = Some((9001, "It is full.".into()));
        assert_eq!(second.look(&menu, 9003), Some(Step::Missed));
        // They left the lobby and then closed the game.
        b.look(&there, 9010);
        b.look(&seen(true, true, None), 9020);
        assert_eq!(b.look(&closed, 9030), Some(Step::After));
        assert!(!b.open());
        // The next morning.
        b.was = "Mine".into();
        b.still = true;
        assert_eq!(b.look(&closed, 90_000), Some(Step::After));
        assert!(!b.open());
        b.was.clear();
        assert_eq!(b.look(&closed, 90_000), None);
    }

    #[test]
    fn giving_up_the_lobby_keeps_the_way_to_the_own_preset() {
        let back = Back {
            was: "Mine".into(),
            closed: true,
            sent: 1010,
            ..Back::new(&place(NUMBER), "Lobby of Ann", None, 1000)
        };
        assert_eq!(back.clone().forget(false), None);
        let mut b = back.forget(true).unwrap();
        let menu = seen(true, true, None);
        assert_eq!(b.look(&menu, 1020), Some(Step::Arrived));
        assert_eq!(b.look(&seen(false, false, None), 1030), Some(Step::After));
        assert!(!b.open());
        assert_eq!(b.forget(false), None);
    }

    #[test]
    fn a_new_game_is_not_the_one_that_was_closing() {
        let mut b = Back::new(&place(NUMBER), "Ann", None, 1000);
        let mut game = seen(true, true, None);
        game.since = 400;
        assert_eq!(b.look(&game, 1001), Some(Step::Closing));
        game.since = 1005;
        assert_eq!(b.look(&game, 1010), Some(Step::Elsewhere));
    }

    #[test]
    fn the_own_preset_is_the_one_from_before_the_first_restart() {
        let new = |preset: &str| Back::new(&place(NUMBER), preset, None, 1000);
        let mut first = new("Ann").after(None);
        first.came_from(Some("Mine".into()));
        assert_eq!(first.was, "Mine");
        for now in [Some("Ann"), Some("Ann (unsaved)"), None] {
            // Asked twice, because the first time the game didn't close.
            let second = new("Ann 2").after(Some(&first));
            let mut second = new("Ann 2").after(Some(&second));
            second.came_from(now.map(String::from));
            assert_eq!(second.was, "Mine");
        }
        // The host's newer list led to nothing.
        let second = new("Ann 2").after(Some(&first));
        let mut left = second.forget(false).unwrap();
        assert_eq!((left.preset.as_str(), left.was.as_str()), ("Ann", "Mine"));
        assert_eq!(left.look(&Seen::default(), 1010), Some(Step::After));
        assert!(!left.open());
        assert_eq!(left.forget(false), None);
        // They changed over to another one in between.
        let mut second = new("Ann 2").after(Some(&first));
        second.came_from(Some("Night".into()));
        assert_eq!(second.was, "Night");
    }

    #[test]
    fn says_nothing_that_nobody_can_know() {
        let mut b = Back {
            was: "Mine".into(),
            sent: 1010,
            closed: true,
            ..Back::new(&place(NUMBER), "", None, 1000)
        };
        let blind = Seen {
            helper: false,
            ..seen(true, true, None)
        };
        // Started from Steam after a crash. The way back stays.
        let vanilla = Seen {
            guarded: false,
            helper: false,
            ..seen(true, false, None)
        };
        assert_eq!(b.look(&vanilla, 1015), Some(Step::Vanilla));
        assert!(b.open());
        assert_eq!(b.look(&blind, 1020), Some(Step::Arrived));
        assert!(!b.open());
        assert_eq!(b.look(&seen(false, false, None), 1030), Some(Step::After));
    }

    #[test]
    fn other_ways_to_start_the_game_count_too() {
        let new = || Back {
            closed: true,
            ..Back::new(&place(NUMBER), "", None, 1000)
        };
        let menu = seen(true, true, None);
        assert_eq!(new().look(&menu, 1010), Some(Step::Elsewhere));
        // A friend's invitation led to the same lobby, or to another.
        let there = seen(true, false, Some(NUMBER));
        assert_eq!(new().look(&there, 1010), Some(Step::Arrived));
        let other = seen(true, true, Some(NUMBER + 1));
        assert_eq!(new().look(&other, 1010), None);
        let mut b = new();
        b.was = "Mine".into();
        assert_eq!(b.look(&other, 1010), Some(Step::Arrived));
        assert_eq!(b.look(&other, 1015), Some(Step::Arrived));
        assert_eq!(b.look(&seen(false, false, None), 1020), Some(Step::After));
        assert!(!b.open());
        // Without the helper, nobody says anything.
        let mut b = new();
        b.sent = 1100;
        assert_eq!(b.look(&menu, 1101), Some(Step::Coming));
        assert_eq!(b.look(&menu, 1100 + SILENT + 1), Some(Step::Missed));
    }

    #[test]
    fn a_restart_in_one_go_is_no_game_that_still_closes() {
        let t = tempfile::tempdir().unwrap();
        let mut b = Back::new(&place(NUMBER), "", None, 1000);
        b.send(&game(t.path()), 1010);
        let running = seen(true, true, None);
        assert_eq!(b.look(&running, 1015), Some(Step::Coming));
        let there = seen(true, true, Some(NUMBER));
        assert_eq!(b.look(&there, 1020), Some(Step::Arrived));
    }

    #[test]
    fn a_strange_file_is_no_way_back() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("lobby-back.json");
        assert_eq!(Back::read(&file), None);
        for text in [
            "",
            "[]",
            "{}",
            r#"{"lobby": "1/../../run/1", "person": "2"}"#,
        ] {
            fs::write(&file, text).unwrap();
            assert_eq!(Back::read(&file), None, "{text}");
        }
    }

    /// `dev/catchup/run.sh` checks that the game puts exactly this in the clipboard.
    #[test]
    fn reads_the_list_the_game_copies() {
        let text = include_str!("../../../dev/catchup/list-example.txt");
        let list = share::read(text).unwrap();
        assert_eq!((list.name.as_str(), list.lost), ("Lobby of Ann 'x'", 0));
        assert_eq!(
            share::write(&list.name, &list.items, None).text,
            text.trim_end()
        );
        let pages: Vec<_> = list.items.iter().map(|i| i.mod_id).collect();
        assert_eq!(pages, [Some(41), None, None]);
    }
}
