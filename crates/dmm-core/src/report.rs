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
    exits::Exit,
    extender,
    game::Game,
    mods::{self, Mod},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub title: String,
    pub advice: String,
    /// Worth showing without being asked. The rest is only in the report.
    pub serious: bool,
    /// Folder name of the mod it is about.
    pub entry: Option<String>,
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
    /// Steam has updated Defilade since.
    pub game_updated: bool,
}

fn seconds(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0, |d: Duration| d.as_secs())
}

pub(crate) fn now() -> u64 {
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
    write_json(&path, &json, what)
}

/// The last game with mods, if there was one since DefiladeSE was installed.
pub fn last(game: &Game, mods: &[Mod]) -> Option<LastGame> {
    let record = read_record(game)?;
    let build = game.steam_build();
    Some(LastGame {
        game_updated: build.is_some() && record.build.is_some() && build != record.build,
        problems: record
            .problems
            .into_iter()
            .filter(|p| still_applies(p, game, mods, record.ended))
            .collect(),
        ended: record.ended,
        text: record.text,
        hidden: record.hidden,
    })
}

fn still_applies(problem: &Problem, game: &Game, mods: &[Mod], ended: u64) -> bool {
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

/// Stops saying that the game was updated, until the next update.
pub fn hide_update(game: &Game) -> Result<()> {
    let mut record = read_record(game).ok_or("There is no report any more")?;
    record.build = game.steam_build();
    write_record(game, &record)
}

/// Saves what the logs say about a game that has just closed. `started` is when its first
/// process started, in seconds, `build` the version Steam had then, and `exits` how its
/// processes ended, as far as we know. `changed` names files of the game that had to be put back.
pub(crate) fn record(
    game: &Game,
    started: u64,
    build: Option<String>,
    exits: &[Exit],
    changed: &[String],
) -> Result<()> {
    let ended = now();
    let mods = mods::list(game);
    let logs = Logs::read(game, started);
    let mut problems = logs.problems(&mods, ended.saturating_sub(started), exits);
    if !changed.is_empty() {
        problems.insert(0, put_back(changed));
    }
    let text = write_up(
        game,
        &mods,
        &logs,
        &problems,
        build.as_deref(),
        ended - started.min(ended),
        exits,
    );
    let record = Record {
        ended,
        build,
        problems,
        text,
        hidden: false,
    };
    write_record(game, &record)
}

fn put_back(changed: &[String]) -> Problem {
    Problem {
        title: "Something changed files that Defilade starts with".into(),
        advice: "They were put back as they were before you played. Mods have no good reason to do this, so be careful with any you added lately.".into(),
        serious: true,
        entry: None,
        line: shorten(&changed.join(", ")),
    }
}

/// How DefiladeSE starts these messages.
const RELOAD: &str = "[INFO] [DefiladeSE] Hot-reloading all mods...";
const NEEDS: &str = "Missing or inactive dependency: ";
const NO_PACK: &str = "Pack not found: ";
const BAD_PACK: &str = "Failed to mount resource pack: ";

/// Only what was written during the game. Empty where there was nothing.
#[derive(Default)]
struct Logs {
    /// DefiladeSE's scripts, which load the mods.
    runtime: String,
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
        let (before, now) = self.runtime.split_at(self.reloaded());
        let lines = before.lines().map(|l| (l, true));
        for (line, over) in lines.chain(now.lines().map(|l| (l, false))) {
            // [12:34:56] [ERROR] [source] message
            let Some((source, message)) = line
                .split_once("] [ERROR] [")
                .and_then(|(_, rest)| rest.split_once("] "))
            else {
                continue;
            };
            let message = message.trim();
            // A reload starts every mod again and reports again what is still wrong.
            if over && (source == extender::EXTENDER_FOLDER || is_about_loading(message)) {
                continue;
            }
            if source == extender::EXTENDER_FOLDER {
                self.loader_line(&mut found, mods, message, line);
            } else {
                mod_line(&mut found, mods, source, message, line);
            }
        }
        let mut lines = self.game.iter().flat_map(|l| l.lines());
        let lost =
            |l: &&str| l.contains("VK_ERROR_DEVICE_LOST") || l.contains("Vulkan device was lost");
        if let Some(line) = lines.clone().find(lost) {
            found.add(None, true, "The graphics card stopped answering", "This can also happen without mods. Update the graphics driver, and try once with your mods off.", line);
        } else if let Some(line) = lines.find(|l| l.contains("Program crashed")) {
            found.add(None, true, "Defilade crashed", "This can also happen without mods. If it keeps happening, turn half of your mods off to find out if one of them causes it.", line);
        } else if exits.iter().any(|e| e.crashed) {
            found.add(None, true, "Defilade crashed", "It may have happened while the game was closing, so you might not have noticed. This can also happen without mods. If it keeps happening, turn half of your mods off to find out if one of them causes it.", "");
        }
        found.0
    }

    /// Where DefiladeSE last loaded all mods again during the game, or the start.
    fn reloaded(&self) -> usize {
        self.runtime.rfind(RELOAD).unwrap_or(0)
    }

    /// Whether DefiladeSE itself started.
    fn loader(&self, found: &mut Found, length: u64) {
        if self.runtime.contains("Initialized v") || self.native.contains("SUCCESS: Mounted") {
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
            let what =
                match self.runtime[self.reloaded()..].contains(&format!("Loaded mod: {name} v")) {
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

fn write_up(
    game: &Game,
    mods: &[Mod],
    logs: &Logs,
    problems: &[Problem],
    build: Option<&str>,
    length: u64,
    exits: &[Exit],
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
    let more = log.lines().count().saturating_sub(MAX_LINES);
    if more > 0 {
        let _ = writeln!(out, "({more} more lines)");
    }
    without_user_name(&out)
}

/// Home folders are named after the person, and reports get posted in public.
fn without_user_name(text: &str) -> String {
    let mut text = text.to_string();
    for homes in [
        "Users/", "Users\\", "users/", "users\\", "/home/", "\\home\\",
    ] {
        let mut parts = text.split(homes);
        let mut out = parts.next().unwrap_or_default().to_string();
        for part in parts {
            let end = part.find(['/', '\\', '\n', '"']).unwrap_or(part.len());
            out.push_str(homes);
            out.push('…');
            out.push_str(&part[end..]);
        }
        text = out;
    }
    text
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
        record(&g, now() - 60, None, &[], &[]).unwrap();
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
        record(&g, now() - 60, None, &[], &[]).unwrap();
        assert!(titles(&g, true).is_empty());
        assert_eq!(titles(&g, false), ["maps reported a problem"]);

        // Broken by the last reload, so none of it was running at the end.
        let t = tempfile::tempdir().unwrap();
        let g = played(t.path(), &format!("{START}{loaded}{reload}{wrong}"));
        record(&g, now() - 60, None, &[], &[]).unwrap();
        assert_eq!(
            titles(&g, true),
            [
                "sight didn't load, because of a mistake in its script",
                "drone didn't load, because sight didn't",
            ]
        );
    }

    #[test]
    fn forgets_problems_that_were_dealt_with() {
        let t = tempfile::tempdir().unwrap();
        let line = "[21:44:27] [ERROR] [DefiladeSE] Compile error (43) in: C:/g/mods/sight/main.gd";
        let g = played(t.path(), &format!("{START}{line}\n"));
        record(&g, now() - 60, None, &[], &[]).unwrap();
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
        record(&g, now() - 600, None, &[], &[]).unwrap();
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
        record(&g, now() - 60, None, &[], &[]).unwrap();
        assert_eq!(titles(&g, true), ["DefiladeSE didn't finish starting"]);
        // Closed while it was still loading.
        fs::write(
            &native,
            "Bootstrap initializing...\nMainLoop shutdown_func invoked.\n",
        )
        .unwrap();
        record(&g, now() - 60, None, &[], &[]).unwrap();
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
        record(&g, now() - 60, None, &[], &[]).unwrap();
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
        record(&g, now() - 60, None, std::slice::from_ref(&normal), &[]).unwrap();
        assert!(report(&g).problems.is_empty());
        assert!(report(&g).text.contains("Exit codes: 0.\n"));

        let crash = exit(true, "0xC0000374, heap corruption");
        record(&g, now() - 60, None, &[crash.clone(), normal], &[]).unwrap();
        assert_eq!(titles(&g, true), ["Defilade crashed"]);
        let text = report(&g).text;
        assert!(text.contains("Exit codes: 0xC0000374, heap corruption; 0.\n"));

        // A log that says why is worth more.
        let log = g.dir.join("user/logs/godot.log");
        fs::write(log, "ERROR: Vulkan device was lost.\n").unwrap();
        record(&g, now() - 60, None, &[crash], &[]).unwrap();
        assert_eq!(titles(&g, true), ["The graphics card stopped answering"]);

        record(&g, now() - 60, None, &[], &[]).unwrap();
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
        record(&g, now() - 60, g.steam_build(), &[], &[]).unwrap();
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
        record(&g, now() - 60, None, &[], &[]).unwrap();
        assert!(report(&g).text.len() < 500_000);
        fs::write(record_file(&g).unwrap(), "not json").unwrap();
        assert!(last(&g, &[]).is_none());
    }
}
