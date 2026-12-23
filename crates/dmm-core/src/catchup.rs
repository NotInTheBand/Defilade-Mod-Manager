//! dmm-lobby-mods-not-for-release
//!
//! Closing the running game and coming back to the same lobby, for mods that only a restart can
//! bring in. `lobby/catchup.gd` says which lobby it is and closes the game. Only in development
//! builds, like the rest of `lobby`.

use crate::{
    game::{Game, APP_ID},
    lobby,
    mods::read_json,
    session,
    text::one_line,
    write_json, Result,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const HERE: &str = "here.json";
const LEAVE: &str = "leave.json";
const LEFT: &str = "left.json";
/// The helper looks every half second.
const ANSWER_TIME: Duration = Duration::from_secs(6);
/// The guard waits until the game has stayed closed, and then cleans up.
const CLOSE_TIME: Duration = Duration::from_secs(90);
/// The upper half of Steam's numbers: what kind of thing they name.
const LOBBY: u64 = 0x0186_0000;
const PERSON: u64 = 0x0110_0001;

/// A lobby to come back to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    lobby: u64,
    owner: u64,
}

/// Mods can write to this, so only real numbers of a lobby and a player count.
fn number(value: &Value, kind: u64) -> Option<u64> {
    let text = value.as_str()?;
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let n: u64 = text.parse().ok().filter(|_| digits)?;
    (n >> 32 == kind).then_some(n)
}

fn folder(game: &Game) -> Option<PathBuf> {
    lobby::folder(game).filter(|d| lobby::is_ours(d))
}

/// The lobby the running game is in, unless its match has begun.
pub fn here(game: &Game) -> Option<Place> {
    let said = read_json(&folder(game)?.join(HERE)).ok()?;
    if said["match"] != json!(false) {
        return None;
    }
    Some(Place {
        lobby: number(&said["lobby"], LOBBY)?,
        owner: number(&said["owner"], PERSON)?,
    })
}

impl Place {
    /// Steam starts the game with this, and the game then joins the lobby by itself.
    pub fn link(&self) -> String {
        format!("steam://joinlobby/{APP_ID}/{}/{}", self.lobby, self.owner)
    }
}

/// Asks the game to close itself, and returns once everything is as before Play.
pub fn leave(game: &Game) -> Result<Place> {
    let place = here(game).ok_or("Defilade isn't in a lobby that is still open")?;
    ask(game, ANSWER_TIME)?;
    let begun = Instant::now();
    while session::active(game) {
        if begun.elapsed() > CLOSE_TIME {
            return Err("Defilade is still closing. Wait until it is gone, then try again.".into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(place)
}

fn ask(game: &Game, patience: Duration) -> Result<()> {
    let what = "Could not reach Defilade";
    let dir = folder(game).ok_or(what)?;
    let request = dir.join(LEAVE);
    let last = read_json(&request).unwrap_or_default();
    let number = last["number"].as_u64().unwrap_or(0) + 1;
    write_json(&request, &json!({"number": number}), what)?;
    let begun = Instant::now();
    while begun.elapsed() < patience {
        let said = read_json(&dir.join(LEFT)).unwrap_or_default();
        if said["number"].as_f64() == Some(number as f64) {
            return match said["problem"].as_str() {
                Some("") => Ok(()),
                problem => Err(one_line(problem.unwrap_or(what), 300)),
            };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // It may not close later, when nobody expects it any more.
    let _ = write_json(&request, &json!({"number": number, "off": true}), what);
    Err("Defilade didn't answer. It may be loading, so try again in a moment.".into())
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
            let said = json!({"lobby": lobby, "owner": owner, "match": begun});
            fs::write(&file, said.to_string()).unwrap();
            here(&g)
        };
        assert_eq!(
            say(lobby, owner, false).unwrap().link(),
            format!("steam://joinlobby/5246700/{lobby}/{owner}")
        );
        assert_eq!(say(lobby, owner, true), None);
        for bad in ["", "7", "+109775241234567890", "1/../../run/1", owner] {
            assert_eq!(say(bad, owner, false), None, "{bad}");
        }
        assert_eq!(say(lobby, lobby, false), None);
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
