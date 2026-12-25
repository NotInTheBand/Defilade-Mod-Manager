//! What went wrong in the last game with mods, and whether Defilade has changed since.
//!
//! When a modded game closes, `session::guard` calls `record`, which reads DefiladeSE's logs
//! and the game's own log and saves what it found. It has to be done then: the game empties
//! or replaces its logs at every start, also when it runs without mods. A crash that no log
//! mentions still shows in how the game's processes ended.
//!
//! The released game doesn't log errors in running scripts, so this explains mods that
//! didn't load and games that crashed, not a mod that misbehaves in the middle of a battle.

use crate::{
    accepted,
    altered::{self, Change},
    beside, ctx,
    exits::Exit,
    extender, files,
    game::Game,
    later,
    mods::{self, Mod},
    newest::{self, Lineup, Newest},
    text::{one_line, without_user_name},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// In the DefiladeSE folder.
const RECORD: &str = "dmm-last-game.json";
const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_LINES: usize = 300;
const MAX_LINE: usize = 500;
/// The loader starts well within this. In a shorter game its logs may not exist yet.
const LOADER_TIME: u64 = 120;
/// More than this at once is no accident, and moving the rest out can wait for another round.
const MAX_NEW: usize = 100;
/// How many lines the window shows for one problem.
const MAX_FOUND: usize = 20;
/// A game this long without trouble counts as one that went well. A shorter one says little,
/// because loading alone can take minutes and many mods only act in a battle.
const GOOD_TIME: u64 = 600;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub title: String,
    pub advice: String,
    /// Worth showing without being asked. The rest is only in the report.
    pub serious: bool,
    /// Folder name of the mod it is about.
    pub entry: Option<String>,
    /// New files beside the game, which `take_out_files` can move away.
    #[serde(default)]
    pub files: Vec<String>,
    /// Changes to mods, which `put_mods_back` can undo.
    #[serde(default)]
    pub altered: Vec<Change>,
    /// `put_mods_back` can undo at least some of it.
    #[serde(default)]
    pub can_put_back: bool,
    /// What was found, a line for each.
    #[serde(default)]
    pub found: Vec<String>,
    line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    ended: u64,
    /// Steam's number for the version of the game that ran.
    build: Option<String>,
    problems: Vec<Problem>,
    text: String,
    /// The person has hidden the problems.
    #[serde(default)]
    hidden: bool,
    /// The person ended it with this app's Stop button.
    #[serde(default)]
    stopped: bool,
    #[serde(default)]
    crashed: bool,
    /// Something was changed that mods have no business with.
    #[serde(default)]
    meddled: bool,
    #[serde(default)]
    played: Lineup,
    /// The mods in the last game that went well, if there was one.
    #[serde(default)]
    good: Option<Lineup>,
}

/// The last game with mods, for the window.
#[derive(Debug, Serialize)]
pub struct LastGame {
    pub ended: u64,
    /// Without those about mods that were turned off, removed or updated since.
    pub problems: Vec<Problem>,
    /// To send to a mod's author.
    pub text: String,
    pub hidden: bool,
    pub stopped: bool,
    /// After a crash, a stop or a change like those, the mods that are new or changed since the last game that
    /// went well, and those that need them. Empty if there was no such game.
    pub newest: Vec<Newest>,
    /// Steam has updated Defilade since.
    pub game_updated: bool,
}

pub(crate) fn seconds(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0, |d: Duration| d.as_secs())
}

pub fn now() -> u64 {
    seconds(SystemTime::now())
}

/// The start of a file, or nothing if it can't be read. Logs can hold any bytes.
fn read_start(path: &Path) -> String {
    let mut bytes = Vec::new();
    let _ = fs::File::open(path).map(|f| f.take(MAX_FILE).read_to_end(&mut bytes));
    String::from_utf8_lossy(&bytes).into_owned()
}

fn record_file(game: &Game) -> Option<PathBuf> {
    extender::folder(game).map(|d| d.join(RECORD))
}

fn read_record(game: &Game) -> Option<Record> {
    serde_json::from_str(&read_start(&record_file(game)?)).ok()
}

fn write_record(game: &Game, record: &Record) -> Result<()> {
    let what = "Could not save the report of the last game";
    let path = record_file(game).ok_or("DefiladeSE isn't installed")?;
    let json = serde_json::to_value(record).map_err(|e| e.to_string())?;
    ctx(files::make_way(&path), what)?;
    write_json(&path, &json, what)
}

/// The last game with mods, if there was one since DefiladeSE was installed.
pub fn last(game: &Game, mods: &[Mod]) -> Option<LastGame> {
    let record = read_record(game)?;
    let build = game.steam_build();
    let newest = match &record.good {
        Some(good) if record.crashed || record.stopped || record.meddled => {
            let changed = newest::changed(&record.played, good);
            newest::still_there(game, mods, &record.played, &changed)
        }
        _ => vec![],
    };
    Some(LastGame {
        newest,
        stopped: record.stopped,
        game_updated: build.is_some() && record.build.is_some() && build != record.build,
        problems: record
            .problems
            .into_iter()
            .filter(|p| still_applies(p, game, mods, record.ended))
            .collect(),
        ended: record.ended,
        // Also a report that an older version of this app wrote.
        text: without_user_name(&record.text),
        hidden: record.hidden,
    })
}

fn still_applies(problem: &Problem, game: &Game, mods: &[Mod], ended: u64) -> bool {
    if !problem.files.is_empty() {
        return problem.files.iter().any(|f| beside::is_there(game, f));
    }
    if !problem.altered.is_empty() {
        return problem.altered.iter().any(|c| c.is_there(game));
    }
    let Some(entry) = &problem.entry else {
        return true;
    };
    mods.iter()
        .filter(|m| m.entry == *entry && (m.enabled || m.active_folder && m.problem.is_some()))
        .any(|m| {
            // Copying on Windows keeps the old change time, but not the time of creation.
            let file = fs::metadata(mods::path_of(game, m).join("mod.json"));
            let times = file.map(|f| [f.modified().ok(), f.created().ok()]);
            let newest = times.ok().and_then(|t| t.into_iter().flatten().max());
            newest.is_none_or(|t| seconds(t) <= ended)
        })
}

/// Stops showing the problems of the last game.
pub fn hide_problems(game: &Game) -> Result<()> {
    let mut record = read_record(game).ok_or("There is no report any more")?;
    record.hidden = true;
    write_record(game, &record)
}

/// Moves the new files that the last game left beside Defilade to `mods_removed`.
pub fn take_out_files(game: &Game) -> Result<()> {
    let record = read_record(game).ok_or("There is no report any more")?;
    let files: Vec<_> = record.problems.into_iter().flat_map(|p| p.files).collect();
    beside::take_out(game, &files)
}

/// Undoes what the last game changed in mods. Returns how many files there was no copy of.
pub fn put_mods_back(game: &Game) -> Result<usize> {
    let record = read_record(game).ok_or("There is no report any more")?;
    let changes: Vec<_> = record
        .problems
        .into_iter()
        .flat_map(|p| p.altered)
        .collect();
    altered::put_back(game, &changes)
}

/// Stops saying that the game was updated, until the next update.
pub fn hide_update(game: &Game) -> Result<()> {
    let mut record = read_record(game).ok_or("There is no report any more")?;
    record.build = game.steam_build();
    write_record(game, &record)
}

/// What the guard saw of a game.
#[derive(Default)]
pub(crate) struct Seen {
    /// When its first process started, in seconds.
    pub started: u64,
    /// The version Steam had then.
    pub build: Option<String>,
    /// How its processes ended, as far as we know.
    pub exits: Vec<Exit>,
    /// The mods it started with.
    pub played: Lineup,
    /// The person ended it with the Stop button.
    pub stopped: bool,
    /// Files of the game that had to be put back.
    pub changed: Vec<String>,
    /// What else is different beside the game.
    pub beside: beside::Changes,
    /// What is different in the mods.
    pub altered: altered::Changes,
    /// Folder names of mods that the player loaded meanwhile. Mods can write to that list.
    pub loaded: Vec<String>,
    /// What was set to run later.
    pub later: later::Changes,
    /// What was done to the list of accepted warnings.
    pub accepted: accepted::Changed,
}

/// Saves what the logs say about a game that has just closed.
pub(crate) fn record(game: &Game, seen: Seen) -> Result<()> {
    let Seen {
        started,
        build,
        exits,
        mut played,
        stopped,
        changed,
        beside,
        altered,
        loaded,
        later,
        accepted,
    } = seen;
    let ended = now();
    let length = ended.saturating_sub(started);
    let mods = mods::list(game);
    let late = mods.iter().filter(|m| loaded.contains(&m.entry));
    let late: Vec<_> = late.cloned().collect();
    // These can have crashed it like any other.
    played.extend(newest::lineup(game, &late));
    let logs = Logs::read(game, started);
    let mut problems = logs.problems(&mods, length, &exits);
    let mut meddling = tampering(&changed, beside);
    meddling.extend(meddled_with(&mods, altered, later.lines, &accepted));
    let meddled = !meddling.is_empty();
    problems.splice(0..0, meddling);
    problems.extend(not_looked_at(later.unread));
    let crashed = logs.crash(&exits).is_some();
    let good = read_record(game).and_then(|r| r.good);
    let mut changes = String::new();
    if let (Some(good), true) = (&good, crashed || stopped || meddled) {
        let changed = newest::changed(&played, good);
        if !changed.is_empty() {
            let changed: Vec<_> = changed.into_iter().collect();
            changes = format!(
                "New or changed since the last game that went well: {}.\n",
                changed.join(", ")
            );
        }
    }
    let mut notes = String::new();
    if stopped {
        notes.push_str("Ended with the manager's Stop button.\n");
    }
    let loaded: Vec<_> = late.iter().map(|m| m.name.as_str()).collect();
    if !loaded.is_empty() {
        notes.push_str(&format!(
            "Loaded while you played: {}.\n",
            loaded.join(", ")
        ));
    }
    notes.push_str(&changes);
    let text = write_up(
        game,
        &mods,
        &logs,
        &problems,
        build.as_deref(),
        length,
        &exits,
        &notes,
    );
    let went_well = !stopped
        && length >= GOOD_TIME
        && logs.runtime.contains(STARTED)
        && !problems.iter().any(|p| p.serious);
    let record = Record {
        ended,
        build,
        problems,
        text,
        hidden: false,
        stopped,
        crashed,
        meddled,
        good: match went_well {
            true => Some(played.clone()),
            false => good,
        },
        played,
    };
    write_record(game, &record)
}

/// Files of the game that aren't as they were before it started.
fn tampering(changed: &[String], beside: beside::Changes) -> Vec<Problem> {
    let mut found = vec![];
    let mut add = |title: &str, advice: &str, names: &[String], files: Vec<String>| {
        if !names.is_empty() {
            found.push(Problem {
                title: title.into(),
                advice: advice.into(),
                serious: true,
                entry: None,
                files,
                altered: vec![],
                can_put_back: false,
                found: vec![],
                line: shorten(&names.join(", ")),
            });
        }
    };
    add("Something changed files that Defilade starts with", "They were put back as they were before you played. Mods have no good reason to do this, so be careful with any you added lately.", changed, vec![]);
    let new = &beside.new;
    add("New program files turned up in Defilade's folder while you played", "They can run every time Defilade starts, also without mods. If you didn't add them yourself, move them out and be careful with mods you added lately.", new, new.iter().take(MAX_NEW).cloned().collect());
    add("Something changed Defilade's program files while you played", "The manager has no copy of these. Close Defilade, open its Properties in Steam, then Installed Files, and choose Verify integrity of game files.", &beside.different, vec![]);
    found
}

/// Where a person sees and switches off what starts by itself.
const STARTUP: &str = if cfg!(windows) {
    "Windows lists most of it in Settings under Apps, Startup, and scheduled tasks in Task Scheduler."
} else if cfg!(target_os = "macos") {
    "macOS lists it in System Settings under General, Login Items & Extensions."
} else {
    "Look at those files, or at your desktop's settings for autostart."
};

/// Changes to mods, to what the person accepted, and what was set to run later. All of it would
/// outlast the game.
fn meddled_with(
    mods: &[Mod],
    altered: altered::Changes,
    later: Vec<String>,
    accepted: &accepted::Changed,
) -> Vec<Problem> {
    let mut found = vec![];
    let mut add = |title: &str, advice: String, changes: Vec<Change>, lines: Vec<String>| {
        // People post the report, so it leaves out what the programs on this computer are
        // started with.
        let short = lines.iter().map(|l| match changes.is_empty() {
            true => l.split(": ").next().unwrap_or(l),
            false => l,
        });
        let line = shorten(&short.collect::<Vec<_>>().join("; "));
        found.push(Problem {
            title: title.into(),
            advice,
            serious: true,
            entry: None,
            files: vec![],
            can_put_back: altered::can_put_back(&changes),
            altered: changes,
            line,
            found: lines.into_iter().take(MAX_FOUND).collect(),
        });
    };
    let name = |entry: &String| {
        let known = mods.iter().find(|m| m.entry == *entry);
        known.map_or_else(|| one_line(entry, 100), |m| m.name.clone())
    };
    let mut lines = vec![];
    for (what, entries) in [
        ("Changed", &altered.different),
        ("Added or moved", &altered.new),
        ("Gone", &altered.gone),
    ] {
        if !entries.is_empty() {
            let names: Vec<_> = entries.iter().map(name).collect();
            lines.push(format!("{what}: {}", names.join(", ")));
        }
    }
    if !lines.is_empty() {
        let undo = match altered::can_put_back(&altered.all) {
            true => "If it wasn't you, put them back as they were before you played. What is there now is kept in mods_removed.",
            false => "If it wasn't you, add their downloads again.",
        };
        add("Mods were changed while you played", format!("A mod can write itself into another one, and then stays when you remove it. {undo} Be careful with mods you added lately."), altered.all, lines);
    }
    if accepted.changed {
        let known = |id: &String| {
            let found = mods.iter().find(|m| m.id == *id);
            found.map_or_else(|| one_line(id, 100), |m| m.name.clone())
        };
        let names: Vec<_> = accepted.mods.iter().take(MAX_FOUND).map(known).collect();
        let lines = match names.is_empty() {
            true => vec![],
            false => vec![format!("Accepted without you: {}", names.join(", "))],
        };
        let state = match accepted.left {
            true => "The manager couldn't put it back, so look at the warnings of your mods again.",
            false => "It was put back as it was before you played.",
        };
        add("Something changed which mod warnings you accepted", format!("That can keep the manager from asking you about a mod. {state} Mods have no good reason to do this, so be careful with those named here and any you added lately."), vec![], lines);
    }
    if !later.is_empty() {
        add("Something was set to start by itself while you played", format!("It may be another program on your computer, such as one that updated itself. If you don't know it, switch it off, and be careful with mods you added lately. {STARTUP}"), vec![], later);
    }
    found
}

/// Silence would look as if nothing had been found there.
fn not_looked_at(places: Vec<String>) -> Option<Problem> {
    (!places.is_empty()).then(|| Problem {
        title: "The manager couldn't check everything that starts by itself".into(),
        advice: "It couldn't read these places, or not in time before the game started. So it can't tell if something was added there while you played.".into(),
        serious: false,
        entry: None,
        files: vec![],
        altered: vec![],
        can_put_back: false,
        line: shorten(&places.join("; ")),
        found: places,
    })
}

/// What DefiladeSE logs once its scripts run.
const STARTED: &str = "Initialized v";
/// How DefiladeSE starts these messages.
const RELOAD: &str = "[INFO] [DefiladeSE] Hot-reloading all mods...";
/// What our helper `live/main.gd` logs before it loads a mod into the running game.
const LATE: &str = "] [INFO] [dmm_live] Starting mod: ";
/// The game's own words in the log of a solo battle's own process, and there about its window.
const OWN_BATTLE: &str = "[solosplit] the battle's process";
const OTHER_MAP: &str = "[net] fingerprint mismatch";
const NEEDS: &str = "Missing or inactive dependency: ";
const NO_PACK: &str = "Pack not found: ";
const BAD_PACK: &str = "Failed to mount resource pack: ";

/// Only what was written during the game. Empty where there was nothing.
#[derive(Default)]
struct Logs {
    /// DefiladeSE's scripts, which load the mods.
    runtime: String,
    /// The same from the process of a solo battle, since DefiladeSE 1.3.0. Only the last battle's.
    battle: String,
    /// DefiladeSE's library, which starts those scripts.
    native: String,
    /// The game itself. It runs battles in processes of their own, each with a log.
    game: Vec<String>,
}

impl Logs {
    fn read(game: &Game, started: u64) -> Logs {
        let fresh = |path: &Path| {
            // Only real files, because reading something else, such as a pipe, may never end.
            let file = fs::metadata(path).ok().filter(|m| m.is_file());
            let changed = file.and_then(|m| m.modified().ok());
            changed.is_some_and(|t| seconds(t) >= started)
        };
        let user_data = game.loader_config.as_ref().and_then(|c| c.parent());
        // It writes to the second place if it can't write to the first.
        let places = [extender::folder(game), user_data.map(PathBuf::from)];
        let own = |name: &str| {
            let mut files = places.iter().flatten().map(|d| d.join(name));
            files.find(|f| fresh(f)).map(|f| read_start(&f))
        };
        let logs = user_data.and_then(|d| fs::read_dir(d.join("logs")).ok());
        Logs {
            runtime: own("defiladese_runtime.log").unwrap_or_default(),
            battle: own("defiladese_battle.log").unwrap_or_default(),
            native: own("defiladese_native.log").unwrap_or_default(),
            game: logs
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "log") && fresh(p))
                .take(20)
                .map(|p| read_start(&p))
                .collect(),
        }
    }

    fn problems(&self, mods: &[Mod], length: u64, exits: &[Exit]) -> Vec<Problem> {
        let mut found = Found::default();
        self.loader(&mut found, length);
        let reloaded = self.reloaded();
        let starts = self.starts();
        let lines = self.runtime.lines().map(|l| (l, self.place(l)));
        // The battle may have been before a reload or a new start that put things right.
        for (line, at) in lines.chain(self.battle.lines().map(|l| (l, 0))) {
            // [12:34:56] [ERROR] [source] message
            let Some((source, message)) = line
                .split_once("] [ERROR] [")
                .and_then(|(_, rest)| rest.split_once("] "))
            else {
                continue;
            };
            let message = message.trim();
            // A reload starts every mod again and reports again what is still wrong. The same goes
            // for a single mod that the player loaded or updated in the running game.
            let from_loader = source == extender::EXTENDER_FOLDER;
            if from_loader || is_about_loading(message) {
                let id = match from_loader {
                    true => message.split_once(" in: ").map(|(_, p)| id_of(mods, p)),
                    false => Some(source.to_string()),
                };
                let started = id.and_then(|id| starts.get(id.as_str()).copied());
                if at < reloaded.max(started.unwrap_or(0)) {
                    continue;
                }
            }
            if source == extender::EXTENDER_FOLDER {
                self.loader_line(&mut found, mods, message, line);
            } else {
                mod_line(&mut found, mods, source, message, line);
            }
        }
        if let Some(line) = self.split_failed() {
            found.add(None, true, "A solo battle couldn't run in two processes", "The map wasn't the same in both. A mod is the likely cause, but the game doesn't say which. Such a battle may not start properly, or runs less smoothly than you'd expect. Under Options, let solo battles run in one process while you use these mods.", line);
        }
        if let Some((title, advice, line)) = self.crash(exits) {
            found.add(None, true, title, advice, line);
        }
        found.0
    }

    /// What to say about a crash, and the line that shows it.
    fn crash(&self, exits: &[Exit]) -> Option<(&'static str, &'static str, &str)> {
        let mut lines = self.game.iter().flat_map(|l| l.lines());
        let lost =
            |l: &&str| l.contains("VK_ERROR_DEVICE_LOST") || l.contains("Vulkan device was lost");
        if let Some(line) = lines.clone().find(lost) {
            Some(("The graphics card stopped answering", "This can also happen without mods. Update the graphics driver, and try once with your mods off.", line))
        } else if let Some(line) = lines.find(|l| l.contains("Program crashed")) {
            Some(("Defilade crashed", "This can also happen without mods. If it keeps happening, turn half of your mods off to find out if one of them causes it.", line))
        } else if exits.iter().any(|e| e.crashed) {
            Some(("Defilade crashed", "It may have happened while the game was closing, so you might not have noticed. This can also happen without mods. If it keeps happening, turn half of your mods off to find out if one of them causes it.", ""))
        } else {
            None
        }
    }

    /// The line that says that the window and the process of a solo battle had different maps. A
    /// host's log can say the same about a player who joins, which is another matter.
    fn split_failed(&self) -> Option<&str> {
        let own = self.game.iter().filter(|l| l.contains(OWN_BATTLE));
        own.flat_map(|l| l.lines()).find(|l| l.contains(OTHER_MAP))
    }

    /// Where a line of the log begins.
    fn place(&self, line: &str) -> usize {
        line.as_ptr() as usize - self.runtime.as_ptr() as usize
    }

    /// Where each mod was last loaded into the running game, by id.
    fn starts(&self) -> HashMap<&str, usize> {
        let lines = self.runtime.lines();
        lines
            .filter_map(|l| Some((l.split_once(LATE)?.1, self.place(l))))
            .collect()
    }

    /// Where DefiladeSE last loaded all mods again during the game, or the start.
    fn reloaded(&self) -> usize {
        self.runtime.rfind(RELOAD).unwrap_or(0)
    }

    /// Whether DefiladeSE itself started.
    fn loader(&self, found: &mut Found, length: u64) {
        if self.runtime.contains(STARTED) || self.native.contains("SUCCESS: Mounted") {
            return;
        }
        let again = "No mod could load. Add DefiladeSE's download again, then try once more.";
        let last = self.native.lines().last().unwrap_or_default();
        if self.native.is_empty() && self.runtime.is_empty() {
            if length >= LOADER_TIME {
                found.add(None, true, "Defilade ran without DefiladeSE", again, "");
            }
        } else if !self.native.contains("shutdown_func") {
            // Otherwise the person closed the game before it got that far.
            found.add(None, true, "DefiladeSE didn't finish starting", again, last);
        }
    }

    fn loader_line(&self, found: &mut Found, mods: &[Mod], message: &str, line: &str) {
        let again = "Add its download again.";
        if message.starts_with("Failed to compile DefiladeAPI") {
            found.add(
                None,
                true,
                "DefiladeSE is damaged, so no mod could load",
                "Add DefiladeSE's download again.",
                line,
            );
        } else if let Some(path) = message.strip_prefix("Invalid JSON in: ") {
            let (entry, name) = owner(mods, path);
            // The window already says so if we can't read it either.
            let known = mods.iter().any(|m| m.entry == entry && m.problem.is_some());
            let title = format!("{name} didn't load, because its mod.json is damaged");
            found.add(Some(entry), !known, &title, again, line);
        } else if let Some((_, path)) = message
            .strip_prefix("Compile error (")
            .and_then(|m| m.split_once(" in: "))
        {
            let (entry, name) = owner(mods, path);
            if entry == extender::EXTENDER_FOLDER {
                return; // Reported by the message above.
            }
            let started = self.starts().get(id_of(mods, path).as_str()).copied();
            let since = self.reloaded().max(started.unwrap_or(0));
            let what = match self.runtime[since..].contains(&format!("Loaded mod: {name} v")) {
                true => format!("Part of {name} didn't load"),
                false => format!("{name} didn't load"),
            };
            let title = format!("{what}, because of a mistake in its script");
            found.add(Some(entry), true, &title, "It may not fit this version of Defilade. Look for a newer version of the mod, and turn it off until then.", line);
        }
    }
}

fn is_about_loading(message: &str) -> bool {
    [NEEDS, NO_PACK, BAD_PACK]
        .iter()
        .any(|p| message.starts_with(p))
}

/// Problems that a mod's own log lines tell of.
fn mod_line(found: &mut Found, mods: &[Mod], id: &str, message: &str, line: &str) {
    let active = |id: &str| mods.iter().find(|m| m.id == id && m.active_folder);
    let known = active(id);
    let entry = known.map_or(id, |m| &m.entry).to_string();
    let name = known.map_or(id, |m| &m.name);
    if let Some(needs) = message.strip_prefix(NEEDS) {
        // If it is off or not installed, the window already says so.
        let other = active(needs).filter(|m| m.enabled);
        let title = format!(
            "{name} didn't load, because {} didn't",
            other.map_or(needs, |m| &m.name)
        );
        found.add(
            Some(entry),
            other.is_some(),
            &title,
            "It needs that mod.",
            line,
        );
    } else if let Some(path) = message
        .strip_prefix(NO_PACK)
        .or(message.strip_prefix(BAD_PACK))
    {
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let title = format!("{name} is missing {file}, or it is damaged");
        found.add(Some(entry), true, &title, "Add its download again.", line);
    } else {
        // Mods also use this for small things, so it isn't pushed at the person.
        let title = format!("{name} reported a problem");
        found.add(Some(entry), false, &title, message, line);
    }
}

/// The folder and name of the mod a file belongs to. The path is as the game saw it, which
/// differs from ours under Proton.
fn owner(mods: &[Mod], path: &str) -> (String, String) {
    let path = path.replace('\\', "/");
    let folders: Vec<&str> = path
        .split("/mods/")
        .skip(1)
        .filter_map(|p| p.split('/').next())
        .collect();
    let known = folders.iter().find_map(|f| {
        let m = mods.iter().find(|m| m.active_folder && m.entry == **f)?;
        Some((m.entry.clone(), m.name.clone()))
    });
    known.unwrap_or_else(|| {
        let folder = folders.last().copied().unwrap_or("A mod").to_string();
        (folder.clone(), folder)
    })
}

fn id_of(mods: &[Mod], path: &str) -> String {
    let (entry, _) = owner(mods, path);
    let known = mods.iter().find(|m| m.active_folder && m.entry == entry);
    known.map_or(entry, |m| m.id.clone())
}

#[derive(Default)]
struct Found(Vec<Problem>);

impl Found {
    /// Each title once: a mod can log the same thing every frame.
    fn add(&mut self, entry: Option<String>, serious: bool, title: &str, advice: &str, line: &str) {
        if self.0.len() < 50 && !self.0.iter().any(|p| p.title == title) {
            self.0.push(Problem {
                title: title.into(),
                advice: shorten(advice),
                serious,
                entry,
                files: vec![],
                altered: vec![],
                can_put_back: false,
                found: vec![],
                line: shorten(line.trim()),
            });
        }
    }
}

fn shorten(line: &str) -> String {
    match line.char_indices().nth(MAX_LINE) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn write_up(
    game: &Game,
    mods: &[Mod],
    logs: &Logs,
    problems: &[Problem],
    build: Option<&str>,
    length: u64,
    exits: &[Exit],
    notes: &str,
) -> String {
    let mut out = String::new();
    // Writing to a String can't fail.
    let _ = writeln!(
        out,
        "Played for {} min on {}. Defilade build {}, DefiladeSE {}, Defilade Mod Management {}.",
        length / 60,
        std::env::consts::OS,
        build.unwrap_or("unknown"),
        extender::version(game).as_deref().unwrap_or("unknown"),
        env!("CARGO_PKG_VERSION"),
    );
    let mut codes: Vec<&str> = exits.iter().take(20).map(|e| e.code.as_str()).collect();
    if codes.is_empty() {
        codes.push("unknown");
    }
    let _ = writeln!(out, "Exit codes: {}.", codes.join("; "));
    out.push_str(notes);
    out.push_str("\nProblems found:\n");
    if problems.is_empty() {
        out.push_str("None.\n");
    }
    for p in problems {
        let _ = writeln!(out, "- {}", p.title);
        if !p.line.is_empty() {
            let _ = writeln!(out, "  {}", p.line);
        }
    }
    out.push_str("\nMods that were on, in load order:\n");
    let mut seen = HashSet::new();
    for m in mods.iter().filter(|m| m.enabled && seen.insert(&m.id)) {
        let version = if m.version.is_empty() {
            "unknown version"
        } else {
            &m.version
        };
        let _ = writeln!(out, "- {}, {version} ({})", m.name, m.id);
    }
    out.push_str("\nDefiladeSE's log:\n");
    let log = match logs.runtime.is_empty() {
        true => &logs.native,
        false => &logs.runtime,
    };
    for line in log.lines().take(MAX_LINES) {
        let _ = writeln!(out, "{}", shorten(line));
    }
    if !logs.battle.is_empty() {
        out.push_str("\nDefiladeSE's log of the last battle's own process:\n");
        for line in logs.battle.lines().take(MAX_LINES) {
            let _ = writeln!(out, "{}", shorten(line));
        }
    }
    let more = log.lines().count().saturating_sub(MAX_LINES);
    if more > 0 {
        let _ = writeln!(out, "({more} more lines)");
    }
    without_user_name(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extender::EXTENDER_FOLDER;
    use crate::mods::tests::{add, game};

    const START: &str = "[21:44:26] [INFO] [DefiladeSE] Initialized v1.1.3 on Godot 4.7.1\n";

    /// A game with DefiladeSE and mods, whose last run left this log.
    fn played(dir: &Path, log: &str) -> Game {
        let g = game(&dir.join("steamapps/common/Defilade"));
        let se = g.mod_roots[0].join(EXTENDER_FOLDER);
        fs::create_dir_all(&se).unwrap();
        fs::create_dir_all(g.dir.join("user/logs")).unwrap();
        for id in ["sight", "drone", "maps"] {
            add(&g.mod_roots[0], id, "");
        }
        fs::write(se.join("defiladese_runtime.log"), log).unwrap();
        g
    }

    fn record_with(g: &Game, started: u64, build: Option<String>, exits: &[Exit]) -> Result<()> {
        let seen = Seen {
            started,
            build,
            exits: exits.to_vec(),
            ..Seen::default()
        };
        record(g, seen)
    }

    fn report(g: &Game) -> LastGame {
        last(g, &mods::list(g)).unwrap()
    }

    fn titles(g: &Game, serious: bool) -> Vec<String> {
        let found = report(g).problems.into_iter();
        let found = found.filter(|p| p.serious == serious);
        found.map(|p| p.title).collect()
    }

    #[test]
    fn explains_why_mods_did_not_load() {
        let t = tempfile::tempdir().unwrap();
        let log = format!(
            "{START}\
             [21:44:27] [ERROR] [DefiladeSE] Compile error (43) in: Z:\\home\\ann\\mods\\x\\Defilade\\mods\\sight\\main.gd\n\
             [21:44:27] [ERROR] [drone] Missing or inactive dependency: sight\n\
             [21:44:27] [ERROR] [drone] Missing or inactive dependency: not_there\n\
             [21:44:27] [ERROR] [maps] Pack not found: C:/Users/Ann Lee/mods/maps/maps.pck\n\
             [21:44:27] [ERROR] [maps] no terrain\n\
             [21:44:27] [ERROR] [maps] no terrain\n\
             [21:44:27] [ERROR] [DefiladeSE] Invalid JSON in: C:/g/mods/gone/mod.json\n"
        );
        let g = played(t.path(), &log);
        record_with(&g, now() - 60, None, &[]).unwrap();
        // The one about `gone` isn't shown, because that mod isn't there any more.
        assert_eq!(
            titles(&g, true),
            [
                "sight didn't load, because of a mistake in its script",
                "drone didn't load, because sight didn't",
                "maps is missing maps.pck, or it is damaged",
            ]
        );
        assert_eq!(
            titles(&g, false),
            [
                "drone didn't load, because not_there didn't",
                "maps reported a problem"
            ]
        );
        let text = report(&g).text;
        assert!(text.contains("gone didn't load, because its mod.json is damaged"));
        assert!(text.contains("C:/Users/…/mods/maps/maps.pck"));
        assert!(!text.contains("Ann") && !text.contains("ann\\"), "{text}");
    }

    #[test]
    fn says_when_a_solo_battle_could_not_run_in_two_processes() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        let log = g.dir.join("user/logs/godot.log");
        let other = "WARNING: [net] fingerprint mismatch from 12345: boxes\n";
        // Somebody who joined a lobby.
        fs::write(&log, other).unwrap();
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert!(titles(&g, true).is_empty());

        let own = "[solosplit] the battle's process 77 builds its window's match: mode 4\n";
        fs::write(&log, format!("{own}{other}{other}")).unwrap();
        record_with(&g, now() - 60, None, &[]).unwrap();
        let title = "A solo battle couldn't run in two processes";
        assert_eq!(titles(&g, true), [title]);
        assert!(report(&g).text.contains("mismatch"));
    }

    #[test]
    fn reads_what_went_wrong_in_the_battles_own_process() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        let battle = g.mod_roots[0]
            .join(EXTENDER_FOLDER)
            .join("defiladese_battle.log");
        let wrong = "[21:50:01] [ERROR] [sight] no such soldier\n\
                     [21:50:01] [ERROR] [drone] Missing or inactive dependency: maps\n";
        fs::write(&battle, format!("{START}{wrong}")).unwrap();
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert_eq!(titles(&g, false), ["sight reported a problem"]);
        assert_eq!(titles(&g, true), ["drone didn't load, because maps didn't"]);
        assert!(report(&g).text.contains("no such soldier"));

        // The mods may have been put right after that battle.
        let g = played(t.path(), &format!("{START}[21:52:00] {RELOAD}\n"));
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert!(titles(&g, true).is_empty());

        // From an earlier game.
        fs::File::options()
            .write(true)
            .open(&battle)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert!(titles(&g, false).is_empty());
    }

    #[test]
    fn forgets_mistakes_fixed_before_the_last_reload() {
        let t = tempfile::tempdir().unwrap();
        let loaded = "[21:44:27] [INFO] [DefiladeSE] Loaded mod: sight v1.0 by me\n";
        let wrong =
            "[21:44:28] [ERROR] [DefiladeSE] Compile error (43) in: C:/g/mods/sight/main.gd\n\
                     [21:44:28] [ERROR] [drone] Missing or inactive dependency: sight\n\
                     [21:44:28] [ERROR] [maps] no terrain\n";
        let reload = format!("[21:44:29] {RELOAD}\n");
        let g = played(
            t.path(),
            &format!("{START}{loaded}{reload}{wrong}{reload}{loaded}"),
        );
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert!(titles(&g, true).is_empty());
        assert_eq!(titles(&g, false), ["maps reported a problem"]);

        // Broken by the last reload, so none of it was running at the end.
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), &format!("{START}{loaded}{reload}{wrong}"));
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert_eq!(
            titles(&g, true),
            [
                "sight didn't load, because of a mistake in its script",
                "drone didn't load, because sight didn't",
            ]
        );
    }

    #[test]
    fn forgets_mistakes_of_a_mod_that_was_started_again() {
        let wrong =
            "[21:44:28] [ERROR] [DefiladeSE] Compile error (43) in: C:/g/mods/sight/main.gd\n\
             [21:44:28] [ERROR] [drone] Missing or inactive dependency: sight\n\
             [21:44:28] [ERROR] [maps] Missing or inactive dependency: sight\n";
        let start = |id: &str| {
            format!(
                "[21:50:00] [INFO] [dmm_live] Starting mod: {id}\n\
                 [21:50:00] [INFO] [DefiladeSE] Loaded mod: {id} v1.1 by me\n"
            )
        };
        let t = tempfile::tempdir().unwrap();
        let (sight, drone) = (start("sight"), start("drone"));
        let g = played(t.path(), &format!("{START}{wrong}{sight}{drone}"));
        record_with(&g, now() - 60, None, &[]).unwrap();
        // Only the one that nobody started again.
        assert_eq!(titles(&g, true), ["maps didn't load, because sight didn't"]);

        // What went wrong after that still counts.
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), &format!("{START}{sight}{drone}{wrong}"));
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert_eq!(
            titles(&g, true),
            [
                "Part of sight didn't load, because of a mistake in its script",
                "drone didn't load, because sight didn't",
                "maps didn't load, because sight didn't",
            ]
        );
    }

    #[test]
    fn forgets_problems_that_were_dealt_with() {
        let t = tempfile::tempdir().unwrap();
        let line = "[21:44:27] [ERROR] [DefiladeSE] Compile error (43) in: C:/g/mods/sight/main.gd";
        let g = played(t.path(), &format!("{START}{line}\n"));
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert_eq!(titles(&g, true).len(), 1);
        mods::set_enabled(&g, 0, "sight", true, false).unwrap();
        assert!(titles(&g, true).is_empty());
        mods::set_enabled(&g, 0, "sight", false, true).unwrap();
        assert_eq!(titles(&g, true).len(), 1);

        // As if the mod was added again after that game.
        let mut old = read_record(&g).unwrap();
        old.ended -= 30;
        write_record(&g, &old).unwrap();
        assert!(titles(&g, true).is_empty());

        assert!(!report(&g).hidden);
        hide_problems(&g).unwrap();
        assert!(report(&g).hidden);
    }

    #[test]
    fn notices_when_the_loader_did_not_start() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        let se = g.mod_roots[0].join(EXTENDER_FOLDER);
        let native = se.join("defiladese_native.log");
        record_with(&g, now() - 600, None, &[]).unwrap();
        assert!(report(&g).problems.is_empty());

        // Logs from an earlier game don't count.
        let later = now() + 5;
        let logs = Logs::read(&g, later);
        assert!(logs.runtime.is_empty());
        assert_eq!(
            logs.problems(&[], 600, &[])[0].title,
            "Defilade ran without DefiladeSE"
        );
        assert!(logs.problems(&[], 20, &[]).is_empty());

        fs::remove_file(se.join("defiladese_runtime.log")).unwrap();
        fs::write(&native, "Bootstrap initializing...\n").unwrap();
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert_eq!(titles(&g, true), ["DefiladeSE didn't finish starting"]);
        // Closed while it was still loading.
        fs::write(
            &native,
            "Bootstrap initializing...\nMainLoop shutdown_func invoked.\n",
        )
        .unwrap();
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert!(report(&g).problems.is_empty());
    }

    #[test]
    fn finds_crashes_in_any_of_the_games_logs() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        let logs = g.dir.join("user/logs");
        fs::write(logs.join("godot.log"), "fine\n").unwrap();
        fs::write(
            logs.join("godot2026-12-21T21.44.13.log"),
            b"\xff\nERROR: Vulkan device was lost.\n",
        )
        .unwrap();
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert_eq!(titles(&g, true), ["The graphics card stopped answering"]);
    }

    #[test]
    fn finds_crashes_that_no_log_mentions() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        let exit = |crashed, code: &str| Exit {
            crashed,
            code: code.into(),
        };
        let normal = exit(false, "0");
        record_with(&g, now() - 60, None, std::slice::from_ref(&normal)).unwrap();
        assert!(report(&g).problems.is_empty());
        assert!(report(&g).text.contains("Exit codes: 0.\n"));

        let crash = exit(true, "0xC0000374, heap corruption");
        record_with(&g, now() - 60, None, &[crash.clone(), normal]).unwrap();
        assert_eq!(titles(&g, true), ["Defilade crashed"]);
        let text = report(&g).text;
        assert!(text.contains("Exit codes: 0xC0000374, heap corruption; 0.\n"));

        // A log that says why is worth more.
        let log = g.dir.join("user/logs/godot.log");
        fs::write(log, "ERROR: Vulkan device was lost.\n").unwrap();
        record_with(&g, now() - 60, None, &[crash]).unwrap();
        assert_eq!(titles(&g, true), ["The graphics card stopped answering"]);

        record_with(&g, now() - 60, None, &[]).unwrap();
        assert!(report(&g).text.contains("Exit codes: unknown.\n"));
    }

    #[test]
    fn notices_a_game_update() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        assert!(last(&g, &[]).is_none());
        let steam = |build: &str| {
            let acf = format!(
                "\"AppState\"\n{{\n\t\"buildid\"\t\t\"{build}\"\n\t\"TargetBuildID\"\t\t\"9\"\n}}"
            );
            fs::write(t.path().join("steamapps/appmanifest_5246700.acf"), acf).unwrap();
        };
        steam("100");
        record_with(&g, now() - 60, g.steam_build(), &[]).unwrap();
        assert!(!report(&g).game_updated);
        steam("101");
        assert!(report(&g).game_updated);
        hide_update(&g).unwrap();
        assert!(!report(&g).game_updated);
        // Without Steam's file there is nothing to compare.
        fs::remove_file(t.path().join("steamapps/appmanifest_5246700.acf")).unwrap();
        assert!(!report(&g).game_updated);
    }

    #[test]
    fn survives_hostile_logs() {
        let t = tempfile::tempdir().unwrap();
        let long = "é".repeat(5000);
        let mut log = START.to_string();
        for i in 0..2000 {
            log += &format!("[x] [ERROR] [m{i}] {long}\n");
        }
        log += "[x] [ERROR] [\n[] [ERROR] [] \n[x] [ERROR] [DefiladeSE] Compile error (1) in: \n";
        let g = played(t.path(), &log);
        record_with(&g, now() - 60, None, &[]).unwrap();
        assert!(report(&g).text.len() < 500_000);
        fs::write(record_file(&g).unwrap(), "not json").unwrap();
        assert!(last(&g, &[]).is_none());
    }

    #[test]
    fn names_what_is_new_only_after_a_game_that_went_wrong() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        let play = |minutes: u64, crashed: bool, stopped: bool| {
            let code = String::new();
            let seen = Seen {
                started: now() - minutes * 60,
                exits: vec![Exit { crashed, code }],
                played: newest::lineup(&g, &mods::list(&g)),
                stopped,
                ..Seen::default()
            };
            record(&g, seen).unwrap();
            let newest = report(&g).newest.into_iter();
            newest.map(|n| n.name).collect::<Vec<_>>()
        };
        let changed = "New or changed since the last game that went well: fresh.";
        // Nothing to compare with yet.
        assert!(play(60, true, false).is_empty());
        assert!(play(60, false, false).is_empty());

        add(&g.mod_roots[0], "fresh", "");
        // Too short to say that the new one is fine, but nothing went wrong either.
        assert!(play(2, false, false).is_empty());
        assert_eq!(play(2, false, true), ["fresh"]);
        assert!(report(&g).stopped && report(&g).problems.is_empty());
        assert!(report(&g).text.contains(changed), "{}", report(&g).text);
        assert_eq!(play(60, true, false), ["fresh"]);
        // Hiding the problems keeps what is known.
        hide_problems(&g).unwrap();
        assert_eq!(report(&g).newest.len(), 1);

        mods::set_enabled(&g, 0, "fresh", true, false).unwrap();
        assert!(report(&g).newest.is_empty());
        mods::set_enabled(&g, 0, "fresh", false, true).unwrap();
        assert!(play(10, false, false).is_empty());
        assert!(play(60, true, false).is_empty());
        assert!(!report(&g).text.contains("New or changed"));
    }

    #[test]
    fn reads_a_report_from_before_mods_were_compared() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        let old = r#"{"ended":5,"build":"1","problems":[],"text":"x","hidden":false}"#;
        fs::write(record_file(&g).unwrap(), old).unwrap();
        assert!(report(&g).newest.is_empty() && !report(&g).stopped);
    }

    #[test]
    fn tells_of_files_left_beside_the_game_until_they_are_gone() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        fs::write(g.dir.join("version.dll"), "x").unwrap();
        let seen = || Seen {
            started: now() - 3600,
            changed: vec!["override.cfg".into()],
            beside: beside::Changes {
                new: vec!["version.dll".into()],
                different: vec!["steam_api64.dll".into()],
            },
            ..Seen::default()
        };
        record(&g, seen()).unwrap();
        assert_eq!(titles(&g, true).len(), 3);
        assert!(report(&g).text.contains("  version.dll\n"));
        assert!(read_record(&g).unwrap().good.is_none());
        take_out_files(&g).unwrap();
        assert!(!g.dir.join("version.dll").exists());
        assert!(titles(&g, true)
            .iter()
            .all(|t| !t.contains("New program files")));
        assert_eq!(titles(&g, true).len(), 2);
    }

    #[test]
    fn a_mod_loaded_during_the_game_counts_as_new() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        let start = newest::lineup(&g, &mods::list(&g));
        let long = now() - GOOD_TIME;
        let seen = |started, stopped, loaded: &[&str]| Seen {
            played: start.clone(),
            started,
            stopped,
            loaded: loaded.iter().map(|l| l.to_string()).collect(),
            ..Seen::default()
        };
        let new = |g: &Game| -> Vec<_> {
            let newest = report(g).newest.into_iter();
            newest.map(|n| n.key.entry).collect()
        };
        record(&g, seen(long, false, &[])).unwrap();
        add(&g.mod_roots[0], "fresh", "");
        record(&g, seen(now(), true, &["fresh"])).unwrap();
        assert_eq!(new(&g), ["fresh"]);
        assert!(report(&g).text.contains("went well: fresh"));
        // And one that ran well is known from then on.
        record(&g, seen(long, false, &["fresh"])).unwrap();
        record(&g, seen(now(), true, &["fresh"])).unwrap();
        assert!(new(&g).is_empty());
    }

    #[test]
    fn tells_what_would_outlast_a_mod_and_puts_mods_back() {
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), START);
        let script = g.mod_roots[0].join("sight/main.gd");
        fs::write(&script, "one").unwrap();
        let good = newest::lineup(&g, &mods::list(&g));
        let seen = Seen {
            played: good,
            started: now() - GOOD_TIME,
            ..Seen::default()
        };
        record(&g, seen).unwrap();
        assert!(report(&g).problems.is_empty());

        add(&g.mod_roots[0], "fresh", "");
        let before = altered::Mods::take(&g);
        let with_new = newest::lineup(&g, &mods::list(&g));
        fs::write(&script, "two").unwrap();
        let later = vec![r"Starts with Windows, odd: C:\odd.exe --key 123".to_string()];
        let seen = Seen {
            played: with_new,
            altered: before.changes(&g, &[]),
            loaded: vec![],
            later: later::Changes {
                lines: later.clone(),
                unread: vec!["Scheduled task".into()],
            },
            ..Seen::default()
        };
        record(&g, seen).unwrap();
        let last = report(&g);
        assert_eq!(last.problems.len(), 3);
        assert_eq!(last.problems[2].found, ["Scheduled task"]);
        assert!(!last.problems[2].serious);
        assert_eq!(last.problems[0].found, ["Changed: sight"]);
        assert_eq!(last.problems[1].found, later);
        assert!(last.text.contains("odd") && !last.text.contains("--key"));
        // A hint about where to look, as after a crash. Not the mod that was changed.
        let newest: Vec<_> = last.newest.iter().map(|n| &n.key.entry).collect();
        assert_eq!(newest, ["fresh"]);

        assert_eq!(put_mods_back(&g), Ok(0));
        assert_eq!(fs::read_to_string(&script).unwrap(), "one");
        assert_eq!(report(&g).problems.len(), 2);
    }
}
