//! `defilade-mod-manager snapshot …` does from a script what the window does with battle
//! snapshots, for automatic tests and AI assistants. It answers with one JSON object and
//! needs developer mode to be on.

use crate::{config_dir_without_app, read_settings_in, start_game, DEVELOPER};
use dmm_core::{
    developer::{self, Config, Entry, Position},
    game::Game,
    mods, session,
    snapshots::{self, Ask, State},
    Result,
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const NAME: &str = "snapshot";
const HELP: &str = "snapshot list
snapshot take <name> [--men N]        save the battle being played, once N men are alive
snapshot make <name> --men N          start a battle with N men and save it
snapshot start <name or id> [--seconds N]
                                      start one, and measure for N seconds
snapshot state | stop | close | delete <name or id>
--close closes the game afterwards. --wait N gives up after N seconds (900).";
/// Problems from the log that go in an answer.
const MOST_LINES: usize = 200;

#[derive(Debug, PartialEq)]
struct Command {
    what: String,
    name: String,
    men: u32,
    seconds: u32,
    wait: u64,
    close: bool,
}

fn parse(args: &[String]) -> Result<Command> {
    let mut words = Vec::new();
    let mut c = Command {
        what: String::new(),
        name: String::new(),
        men: 0,
        seconds: 0,
        wait: 900,
        close: false,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut number = || {
            let n = args.next().and_then(|n| n.parse::<u32>().ok());
            n.ok_or_else(|| format!("{arg} needs a number"))
        };
        match arg.as_str() {
            "--men" => c.men = number()?,
            "--seconds" => c.seconds = number()?,
            "--wait" => c.wait = number()?.into(),
            "--close" => c.close = true,
            a if a.starts_with("--") => return Err(format!("Unknown option {a}\n{HELP}")),
            _ => words.push(arg.clone()),
        }
    }
    let named = match words.first().map(String::as_str) {
        Some("take" | "make" | "start" | "delete") => 2,
        Some("list" | "state" | "stop" | "close") => 1,
        _ => return Err(HELP.into()),
    };
    // A name with spaces and no quotes would otherwise be cut off without a word.
    if words.len() != named {
        return Err(HELP.into());
    }
    let mut words = words.into_iter();
    c.what = words.next().unwrap_or_default();
    c.name = words.next().unwrap_or_default();
    Ok(c)
}

/// Prints the answer and returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let (answer, code) = match parse(args).and_then(|c| answer(&c)) {
        Ok(mut answer) => {
            answer["ok"] = true.into();
            (answer, 0)
        }
        Err(e) => (json!({"ok": false, "error": e}), 1),
    };
    // Whoever asked may have gone.
    let _ = std::io::Write::write_all(&mut std::io::stdout(), format!("{answer:#}\n").as_bytes());
    code
}

fn answer(c: &Command) -> Result<Value> {
    let dir = config_dir_without_app()?;
    let game = read_settings_in(&dir).game_dir.and_then(|d| Game::at(&d));
    let game = game.or_else(Game::detect);
    let game = game.ok_or("Choose the Defilade folder in Defilade Mod Management first")?;
    if !Config::read(&dir.join(DEVELOPER)).on {
        return Err(
            "Turn on developer mode in Defilade Mod Management first, under Options".into(),
        );
    }
    let (name, men) = (c.name.clone(), c.men);
    let ask = match c.what.as_str() {
        "list" => return Ok(json!({"snapshots": snapshots::list(&game, &mods::list(&game))})),
        "state" => {
            let running = session::game_running(game.build);
            return Ok(json!({"running": running, "state": snapshots::state(&game)}));
        }
        "delete" => {
            snapshots::delete(&game, &c.name)?;
            return Ok(json!({}));
        }
        "take" => Ask::Take { name, men },
        "make" => Ask::Make { name, men },
        "start" => Ask::Load {
            id: snapshots::find(&game, &name)?.id,
            seconds: c.seconds,
        },
        "stop" => Ask::Stop,
        _ => Ask::Close,
    };
    let running = session::game_running(game.build);
    let mut heard = Position::new();
    let n = if running {
        // Only what is logged from here on is about this request.
        read_log(&game, &mut heard);
        snapshots::request(&game, &ask, c.close)?
    } else if matches!(ask, Ask::Make { .. } | Ask::Load { .. }) {
        start_game(&dir, &game, None, Some(&ask), c.close, None)?;
        1
    } else {
        return Err("Defilade isn't running".into());
    };
    let state = wait(&game, n, Duration::from_secs(c.wait))?;
    if c.close || ask == Ask::Close {
        wait_for_end(&game);
    }
    let mut problems = read_log(&game, &mut heard);
    problems.retain(|e| e.level != "info");
    let left_out = problems.len().saturating_sub(MOST_LINES);
    problems.truncate(MOST_LINES);
    if state.stage == "failed" {
        return Err(state.text);
    }
    Ok(json!({"state": state, "problems": problems, "problems_left_out": left_out}))
}

fn read_log(game: &Game, position: &mut Position) -> Vec<Entry> {
    let mut all = Vec::new();
    loop {
        let log = developer::log(game, position);
        *position = log.position;
        all.extend(log.entries);
        if !log.more {
            return all;
        }
    }
}

/// Until the helper has done what was asked.
fn wait(game: &Game, n: u64, longest: Duration) -> Result<State> {
    let begun = Instant::now();
    loop {
        // Before reading, because the helper's last word can come just as the game closes.
        let gone = !session::active(game);
        let state = snapshots::state(game).filter(|s| s.n == n);
        match state {
            Some(state) if state.ended() => return Ok(state),
            _ if gone => return Err("Defilade closed before that was done".into()),
            _ if begun.elapsed() > longest => {
                return Err("It took too long. Defilade is still open".into())
            }
            _ => std::thread::sleep(Duration::from_millis(500)),
        }
    }
}

/// So that the next command can start the game again.
fn wait_for_end(game: &Game) {
    let begun = Instant::now();
    while session::active(game) && begun.elapsed() < Duration::from_secs(90) {
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Result<Command> {
        parse(&line.split(' ').map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn reads_commands() {
        let c = parsed("start fight --seconds 30 --close").unwrap();
        assert_eq!((c.what.as_str(), c.name.as_str()), ("start", "fight"));
        assert_eq!((c.seconds, c.wait, c.close), (30, 900, true));
        assert_eq!(parsed("take --men 300 fight").unwrap().men, 300);
        for wrong in [
            "",
            "take",
            "take a b",
            "list x",
            "start a --seconds",
            "take a --mem 3",
        ] {
            assert!(parsed(wrong).is_err(), "{wrong}");
        }
    }
}
