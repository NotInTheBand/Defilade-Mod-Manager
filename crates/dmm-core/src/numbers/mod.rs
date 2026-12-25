//! The numbers of the person's own game: units, guns, explosions, artillery, prices, and every
//! value in every script. For people who make mods, and for the AI programs that help them.
//!
//! While `on` is set, Play puts a small helper mod of ours in the mods folder. At the main menu
//! and in the first battle without other players it writes down what the game says about itself,
//! curves from the game's own functions included. `collect` moves that into the app's folder.
//! Nothing here holds a number of the game, so an update can't make it out of date, and nothing
//! that comes from the game may ever get into this repository.
//!
//! `NOTES` explains in our own words how the game puts its numbers together. Those can become
//! wrong, so each names the scripts it is about and the version it was read in, and `Fit` says
//! whether they have changed since.

use crate::{
    ctx, extender, files,
    game::Game,
    leftovers::Helper,
    mods::{self, read_json},
    report,
    text::{json_from_godot, one_line},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

mod ask;
mod out;

pub use ask::{answer, tools};
pub use out::{file_name, write_all, write_page, write_sheet};

/// Also its id. `install` refuses a mod that calls itself this.
pub(crate) const FOLDER: &str = "dmm_numbers";
const SCRIPT: &str = include_str!("../../numbers/main.gd");
const READER: &str = include_str!("../../numbers/reader.gd");
const NOTES: &str = include_str!("../../numbers/notes.json");
/// Which mods were on, from before the game, and what the guard adds afterwards.
const WITH: &str = "with.json";
const DONE: &str = "done.json";
const FORMAT: u32 = 1;
/// About 2 MB for v0.1.261, read outside the game.
const MAX_FILE: u64 = 32 << 20;
const MAX_SHEETS: usize = 60;
const MAX_ROWS: usize = 2_000;
const MAX_COLUMNS: usize = 400;
const MAX_LINES: usize = 60;
const MAX_POINTS: usize = 500;
/// For a name or an explanation, and for one cell.
const MAX_TEXT: usize = 600;
const MAX_CELL: usize = 4_000;
/// What one search or one comparison shows.
const MAX_FOUND: usize = 300;
const MAX_CHANGES: usize = 5_000;

// ---- What the helper writes. Mods can change it, so nothing in it is trusted. ----

/// Where the game was when the numbers were read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    Menu,
    Match,
}

impl When {
    pub const ALL: [When; 2] = [When::Menu, When::Match];

    pub fn name(self) -> &'static str {
        match self {
            When::Menu => "menu",
            When::Match => "match",
        }
    }

    fn file(self) -> String {
        format!("{}.json", self.name())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Column {
    pub name: String,
    /// Where in the game it is.
    pub from: String,
    /// Shown without being asked for.
    pub first: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    pub id: String,
    pub group: String,
    pub title: String,
    pub about: String,
    pub columns: Vec<Column>,
    /// As long as `columns`. The first cell names the row.
    pub rows: Vec<Vec<Value>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub name: String,
    pub points: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Curve {
    pub id: String,
    pub group: String,
    pub title: String,
    pub about: String,
    pub x: String,
    pub y: String,
    pub from: String,
    /// The note that explains how we work it out, if the game has no function for it.
    pub ours: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Script {
    pub constants: Map<String, Value>,
    pub variables: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    format: u32,
    game: String,
    sheets: Vec<Sheet>,
    curves: Vec<Curve>,
    values: BTreeMap<String, Script>,
    /// A mark for each script that changes with it.
    prints: BTreeMap<String, String>,
    missing: Vec<String>,
}

/// One reading of the game.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reading {
    pub when: When,
    /// The version the game shows.
    pub game: String,
    /// Steam's number for it. Empty while the game that wrote it still runs.
    pub build: String,
    /// In seconds since 1970.
    pub made: u64,
    /// The mods that were on.
    pub mods: Vec<String>,
    pub sheets: Vec<Sheet>,
    pub curves: Vec<Curve>,
    pub values: BTreeMap<String, Script>,
    prints: BTreeMap<String, String>,
    /// Names that this version of the game no longer has. What needed them is left out.
    pub missing: Vec<String>,
}

fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let what = "Could not read the game's numbers";
    let mut bytes = Vec::new();
    let file = ctx(fs::File::open(path), what)?;
    ctx(file.take(MAX_FILE + 1).read_to_end(&mut bytes), what)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(format!("{what}: the file is too large"));
    }
    serde_json::from_str(&json_from_godot(&bytes)).map_err(|e| format!("{what}: {e}"))
}

fn short(text: &mut String) {
    *text = one_line(text, MAX_TEXT);
}

impl Reading {
    fn from(book: Book, when: When, with: &Value, build: String, made: u64) -> Result<Reading> {
        if book.format != FORMAT || book.sheets.is_empty() {
            return Err("The game's numbers could not be read: the list is empty".into());
        }
        let on = with["mods"].as_array().into_iter().flatten();
        let mut new = Reading {
            when,
            game: one_line(&book.game, 40),
            build,
            made,
            mods: on
                .filter_map(|m| Some(one_line(m.as_str()?, 100)))
                .take(500)
                .collect(),
            sheets: book.sheets,
            curves: book.curves,
            values: book.values,
            prints: book.prints,
            missing: book.missing,
        };
        new.tidy();
        Ok(new)
    }

    fn tidy(&mut self) {
        self.sheets.truncate(MAX_SHEETS);
        self.sheets
            .retain(|s| !s.columns.is_empty() && is_id(&s.id));
        for s in &mut self.sheets {
            s.columns.truncate(MAX_COLUMNS);
            s.rows.truncate(MAX_ROWS);
            [&mut s.group, &mut s.title, &mut s.about]
                .into_iter()
                .for_each(short);
            for c in &mut s.columns {
                short(&mut c.name);
                short(&mut c.from);
            }
            for row in &mut s.rows {
                row.resize(s.columns.len(), Value::Null);
                for cell in row {
                    if cell.is_string() || cell.is_array() || cell.is_object() {
                        let text = words(cell);
                        if cell.is_string() || text.len() > MAX_CELL {
                            *cell = one_line(&text, MAX_CELL).into();
                        }
                    }
                }
            }
        }
        self.curves.truncate(MAX_SHEETS);
        self.curves.retain(|c| is_id(&c.id));
        for c in &mut self.curves {
            c.lines.truncate(MAX_LINES);
            let texts = [&mut c.group, &mut c.title, &mut c.about, &mut c.x];
            texts.into_iter().for_each(short);
            let texts = [&mut c.y, &mut c.from, &mut c.ours];
            texts.into_iter().for_each(short);
            for line in &mut c.lines {
                short(&mut line.name);
                line.points.truncate(MAX_POINTS);
            }
        }
        self.missing.truncate(MAX_FOUND);
        self.missing.iter_mut().for_each(short);
    }

    /// `path/script.gd: NAME`, as the notes and the sheets write it.
    fn value(&self, place: &str) -> Option<&Value> {
        let (script, name) = place.split_once(": ")?;
        let script = self.values.get(script)?;
        script
            .constants
            .get(name)
            .or_else(|| script.variables.get(name))
    }
}

/// Becomes the name of a file in an export.
fn is_id(id: &str) -> bool {
    let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    !id.is_empty() && id.len() <= 40 && id.chars().all(fine)
}

/// A value as people read it.
pub fn words(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "yes" } else { "no" }.into(),
        Value::Array(all) => {
            let all: Vec<_> = all.iter().map(words).collect();
            format!("[{}]", all.join(", "))
        }
        Value::Object(all) => {
            let all: Vec<_> = all
                .iter()
                .map(|(k, v)| format!("{k}: {}", words(v)))
                .collect();
            format!("{{{}}}", all.join(", "))
        }
        // Godot writes whole numbers as 5.0.
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
            _ => n.to_string(),
        },
    }
}

// ---- The helper ----

fn folder(game: &Game) -> Option<PathBuf> {
    Some(game.mod_roots.first()?.join(FOLDER))
}

fn manifest() -> Value {
    json!({
        "id": FOLDER,
        "name": "Game data",
        "version": "1",
        "author": "Defilade Mod Management",
        "description": "Writes down the game's numbers for the Game data tab. Changes nothing and is removed after the game.",
        // After the others, so that what they changed at the start is in the numbers.
        "priority": 999_999,
        "entry": "main.gd",
    })
}

fn is_data(name: &str) -> bool {
    let name = name.strip_suffix(".new").unwrap_or(name);
    [WITH, DONE].contains(&name) || When::ALL.iter().any(|w| w.file() == name)
}

pub(crate) fn helper() -> Helper {
    Helper {
        folder: FOLDER,
        manifest: manifest(),
        scripts: vec![("main.gd", SCRIPT), ("reader.gd", READER)],
        data: is_data,
    }
}

/// True only for exactly what we wrote. Anything else with this name has to stay visible.
pub(crate) fn is_ours(dir: &Path) -> bool {
    let known = |e: fs::DirEntry| {
        let name = e.file_name().to_string_lossy().into_owned();
        let name = name.strip_suffix(".tmp").unwrap_or(&name);
        ["mod.json", "main.gd", "reader.gd"].contains(&name) || is_data(name)
    };
    let same = |name, text| fs::read_to_string(dir.join(name)).is_ok_and(|s| s == text);
    dir.file_name().is_some_and(|n| n == FOLDER)
        && fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(known)))
        && same("main.gd", SCRIPT)
        && same("reader.gd", READER)
        && read_json(&dir.join("mod.json"))
            .is_ok_and(|m| crate::leftovers::same_manifest(&m, &manifest()))
}

fn clean(game: &Game) -> Result<()> {
    match folder(game) {
        Some(dir) if is_ours(&dir) => ctx(
            fs::remove_dir_all(dir),
            "Could not remove the helper that reads the game's numbers",
        ),
        _ => Ok(()),
    }
}

/// Puts the helper in place for the next game, if the person wants the numbers.
pub fn prepare(game: &Game, store: &Path, on: bool) -> Result<()> {
    // What an earlier game left is worth keeping, whether or not it is wanted again.
    let kept = collect(game, store);
    if !on || extender::status(game) != extender::Status::Installed {
        return kept;
    }
    let what = "Could not prepare the reading of the game's numbers";
    let dir = folder(game).ok_or("No mod folder found")?;
    let names: Vec<_> = mods::list(game)
        .into_iter()
        .filter(|m| m.enabled)
        .map(|m| match m.version.is_empty() {
            true => m.name,
            false => format!("{} {}", m.name, m.version),
        })
        .collect();
    if dir.exists() {
        // From another version of the app, or not ours at all. Either way it is kept.
        mods::retire(&game.mod_roots[0], &dir)?;
    }
    ctx(fs::create_dir_all(&dir), what)?;
    write_json(&dir.join(WITH), &json!({ "mods": names }), what)?;
    ctx(fs::write(dir.join("reader.gd"), READER), what)?;
    ctx(fs::write(dir.join("main.gd"), SCRIPT), what)?;
    // Without a mod.json the folder does nothing yet.
    write_json(&dir.join("mod.json"), &manifest(), what)?;
    mods::switch_on_in_game(game, FOLDER)
}

/// Notes which version of the game wrote the numbers. Only the guard, which saw it start, knows.
pub(crate) fn played(game: &Game, build: Option<&str>) -> Result<()> {
    let (Some(dir), Some(build)) = (folder(game).filter(|d| is_ours(d)), build) else {
        return Ok(());
    };
    write_json(
        &dir.join(DONE),
        &json!({ "build": build }),
        "Could not save the game's numbers",
    )
}

/// Takes the helper out again, after keeping what it wrote. Only while no game is running.
pub fn collect(game: &Game, store: &Path) -> Result<()> {
    let Some(dir) = folder(game).filter(|d| is_ours(d)) else {
        return Ok(());
    };
    let build = read_json(&dir.join(DONE)).ok();
    let build = build.and_then(|d| d["build"].as_str().map(String::from));
    let mut kept = Ok(());
    for when in When::ALL {
        // The game closed too early for one that isn't there, or nobody started a battle.
        if let Some(new) = fresh(&dir, when, build.clone().unwrap_or_default()) {
            kept = kept.and(new.and_then(|new| keep(store, &new)));
        }
    }
    clean(game)?;
    kept
}

/// What the helper has written in this game, if it has.
fn fresh(dir: &Path, when: When, build: String) -> Option<Result<Reading>> {
    let path = dir.join(when.file());
    let made = made(&path)?;
    let with = read_json(&dir.join(WITH)).unwrap_or_default();
    Some(load(&path).and_then(|book| Reading::from(book, when, &with, build, made)))
}

// ---- What is kept ----

/// An earlier reading to compare with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Against {
    /// The last one from another version of the game.
    Update,
    /// The one before this, whatever was different: mostly the mods.
    Last,
    /// The main menu, for one from a battle.
    Menu,
}

fn older(when: When, against: Against) -> String {
    match against {
        Against::Update => format!("{}-update.json", when.name()),
        Against::Last => format!("{}-last.json", when.name()),
        Against::Menu => When::Menu.file(),
    }
}

/// The marks of the scripts in a version that a note was read in.
fn marks(version: &str) -> String {
    format!("marks-{version}.json")
}

/// Without spaces and line ends, unlike `write_json`: these are megabytes.
fn write(path: &Path, data: &impl Serialize, what: &str) -> Result<()> {
    let bytes = serde_json::to_vec(data).map_err(|e| format!("{what}: {e}"))?;
    let written = files::replace_through(path.with_extension("json.tmp"), path, |file| {
        file.write_all(&bytes)
    });
    ctx(written, what)
}

fn keep(store: &Path, new: &Reading) -> Result<()> {
    let what = "Could not keep the game's numbers";
    ctx(fs::create_dir_all(store), what)?;
    let now = store.join(new.when.file());
    if let Ok(old) = load::<Reading>(&now) {
        ctx(
            fs::copy(&now, store.join(older(new.when, Against::Last))),
            what,
        )?;
        if old.game != new.game || old.build != new.build && !old.build.is_empty() {
            let to = store.join(older(new.when, Against::Update));
            ctx(fs::copy(&now, to), what)?;
        }
    }
    let marks = store.join(marks(&new.game));
    if notes().iter().any(|n| n.version == new.game) && !marks.exists() {
        write(&marks, &new.prints, what)?;
    }
    write(&now, new, what)
}

/// The newest reading: from the game that is running, or the last one that was kept.
pub fn read(game: Option<&Game>, store: &Path, when: When) -> Result<Reading> {
    Ok(newest(game, store, when)?.0)
}

/// The same, and whether it is still in the mods folder.
fn newest(game: Option<&Game>, store: &Path, when: When) -> Result<(Reading, bool)> {
    if let Some(dir) = game.and_then(folder).filter(|d| is_ours(d)) {
        if let Some(Ok(new)) = fresh(&dir, when, String::new()) {
            return Ok((new, true));
        }
    }
    let file = store.join(when.file());
    if !file.is_file() {
        return Err(match when {
            When::Menu => "The game's numbers haven't been read yet. Turn it on in the Game data tab of Defilade Mod Management and press Play",
            When::Match => "No numbers from a battle yet. Start one without other players",
        }
        .into());
    }
    let mut kept: Reading = load(&file)?;
    kept.tidy();
    Ok((kept, false))
}

/// One reading, without the numbers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kept {
    pub when: When,
    pub build: String,
    pub made: u64,
}

/// Which readings there are.
pub fn have(game: Option<&Game>, store: &Path) -> Vec<Kept> {
    let dir = game.and_then(folder).filter(|d| is_ours(d));
    let there = |when: When| {
        let made = dir.as_ref().and_then(|d| made(&d.join(when.file())));
        let waits = made.map(|made| Kept {
            when,
            build: String::new(),
            made,
        });
        waits.or_else(|| load(&store.join(when.file())).ok())
    };
    When::ALL.into_iter().filter_map(there).collect()
}

/// When a file was last written, in seconds since 1970.
fn made(path: &Path) -> Option<u64> {
    let at = fs::metadata(path).ok()?.modified().ok()?;
    let at = at.duration_since(std::time::UNIX_EPOCH);
    Some(at.map_or_else(|_| report::now(), |d| d.as_secs()))
}

fn earlier(store: &Path, now: &Reading, waits: bool, against: Against) -> Result<Reading> {
    // Numbers that wait in the mods folder haven't pushed the last ones aside yet.
    let last = store.join(now.when.file());
    if let Some(last) = waits.then(|| load::<Reading>(&last).ok()).flatten() {
        if against == Against::Last || last.game != now.game {
            return Ok(last);
        }
    }
    load(&store.join(older(now.when, against))).map_err(|_| match against {
        Against::Update => "Nothing to compare with yet. After the next update of Defilade, this shows what it changed".into(),
        _ => "Nothing to compare with yet. This compares with the time before, for example without one of your mods".into(),
    })
}

// ---- Comparing ----

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    /// The title of a sheet, or a script.
    pub place: String,
    pub what: String,
    /// Null if it wasn't there.
    pub before: Value,
    pub after: Value,
}

#[derive(Debug, Serialize)]
pub struct Changes {
    pub before: About,
    pub after: About,
    pub changes: Vec<Change>,
    /// Curves that run differently.
    pub curves: Vec<String>,
    /// Scripts whose code or values an update changed, whether or not a number did.
    pub scripts: Vec<String>,
    pub left_out: usize,
}

/// Where numbers come from, for every page and export.
#[derive(Debug, Clone, Serialize)]
pub struct About {
    pub when: When,
    pub game: String,
    pub build: String,
    pub made: u64,
    pub mods: Vec<String>,
}

impl From<&Reading> for About {
    fn from(r: &Reading) -> About {
        About {
            when: r.when,
            game: r.game.clone(),
            build: r.build.clone(),
            made: r.made,
            mods: r.mods.clone(),
        }
    }
}

/// Godot and we round in different places, so numbers may differ in the last digit.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(0.0), b.as_f64().unwrap_or(0.0));
            (a - b).abs() <= 1e-5 * a.abs().max(b.abs())
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

pub fn compare(before: &Reading, after: &Reading) -> Changes {
    let mut all = Vec::new();
    let mut add = |place: &str, what: String, before: &Value, after: &Value| {
        if !same(before, after) {
            all.push(Change {
                place: place.into(),
                what,
                before: before.clone(),
                after: after.clone(),
            });
        }
    };
    // What a sheet shows needn't be named again among the values.
    let mut shown = HashSet::new();
    for new in &after.sheets {
        shown.extend(new.columns.iter().map(|c| c.from.as_str()));
        let Some(old) = before.sheets.iter().find(|s| s.id == new.id) else {
            continue;
        };
        let columns: HashMap<_, _> = old.columns.iter().map(|c| &c.name).zip(0..).collect();
        let rows: HashMap<_, _> = old.rows.iter().map(|r| (words(&r[0]), r)).collect();
        for row in &new.rows {
            let name = words(&row[0]);
            let Some(was) = rows.get(&name) else {
                add(&new.title, name, &Value::Null, &"new".into());
                continue;
            };
            for (column, cell) in new.columns.iter().zip(row).skip(1) {
                let was = columns
                    .get(&column.name)
                    .map_or(&Value::Null, |i: &usize| &was[*i]);
                add(&new.title, format!("{name}, {}", column.name), was, cell);
            }
        }
        let still: HashSet<_> = new.rows.iter().map(|r| words(&r[0])).collect();
        for name in rows.into_keys().filter(|n| !still.contains(n)) {
            add(&new.title, name, &"there".into(), &Value::Null);
        }
    }
    let none = Script::default();
    let scripts: std::collections::BTreeSet<_> =
        before.values.keys().chain(after.values.keys()).collect();
    for path in scripts {
        let (old, new) = (before.values.get(path), after.values.get(path));
        let (old, new) = (old.unwrap_or(&none), new.unwrap_or(&none));
        // What a script only knows while running differs from game to game, so it counts only
        // if it was there both times.
        let names = old.constants.keys().chain(new.constants.keys());
        let names: std::collections::BTreeSet<_> = names.collect();
        for name in names {
            if !shown.contains(format!("{path}: {name}").as_str()) {
                let of = |s: &Script| s.constants.get(name).cloned().unwrap_or_default();
                add(path, name.clone(), &of(old), &of(new));
            }
        }
        for (name, value) in &new.variables {
            if let Some(was) = old.variables.get(name) {
                if !shown.contains(format!("{path}: {name}").as_str()) {
                    add(path, name.clone(), was, value);
                }
            }
        }
    }
    let curves = after.curves.iter().filter(|new| {
        let old = before.curves.iter().find(|c| c.id == new.id);
        old.is_some_and(|old| !same(&json!(old.lines), &json!(new.lines)))
    });
    let mut scripts: Vec<_> = after
        .prints
        .iter()
        .filter(|(path, mark)| before.prints.get(*path).is_some_and(|m| m != *mark))
        .map(|(path, _)| path.clone())
        .collect();
    let gone = before
        .prints
        .keys()
        .filter(|p| !after.prints.contains_key(*p));
    if !after.prints.is_empty() {
        scripts.extend(gone.map(|p| format!("{p} (gone)")));
    }
    let left_out = all.len().saturating_sub(MAX_CHANGES);
    all.truncate(MAX_CHANGES);
    Changes {
        before: before.into(),
        after: after.into(),
        changes: all,
        curves: curves.map(|c| c.title.clone()).collect(),
        scripts,
        left_out,
    }
}

/// What is different from an earlier reading.
pub fn changes(game: Option<&Game>, store: &Path, when: When, against: Against) -> Result<Changes> {
    let (now, waits) = newest(game, store, when)?;
    let before = match against {
        Against::Menu => read(game, store, When::Menu)?,
        _ => earlier(store, &now, waits, against)?,
    };
    Ok(compare(&before, &now))
}

// ---- Notes ----

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Note {
    id: String,
    group: String,
    title: String,
    text: String,
    /// The version of the game it was read in.
    version: String,
    /// The scripts it is about.
    scripts: Vec<String>,
    /// Shown beside it as they are now.
    values: Vec<String>,
}

fn notes() -> Vec<Note> {
    serde_json::from_str(NOTES).expect("a test reads the notes")
}

/// Whether a note still fits the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Nothing it is about has changed since it was written.
    Same,
    /// These scripts have, or are gone.
    Changed(Vec<String>),
    /// The game has another version, and there is nothing to compare with.
    Unknown,
}

impl Fit {
    pub fn words(&self) -> &'static str {
        match self {
            Fit::Same => "fits this version",
            Fit::Changed(_) => "check again: a script it is about has changed since",
            Fit::Unknown => "written for another version, so it may not fit",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Told {
    pub id: String,
    pub group: String,
    pub title: String,
    pub text: String,
    pub version: String,
    pub scripts: Vec<String>,
    pub fit: Fit,
    pub values: Vec<(String, Value)>,
}

/// How the game puts its numbers together, in our own words, held against this reading.
pub fn told(store: &Path, now: &Reading) -> Vec<Told> {
    let fit = |n: &Note| {
        if n.version == now.game {
            return Fit::Same;
        }
        let Ok(then) = load::<BTreeMap<String, String>>(&store.join(marks(&n.version))) else {
            return Fit::Unknown;
        };
        let differs = |s: &&String| !then.contains_key(*s) || then.get(*s) != now.prints.get(*s);
        let changed: Vec<_> = n.scripts.iter().filter(differs).cloned().collect();
        match changed.is_empty() {
            true => Fit::Same,
            false => Fit::Changed(changed),
        }
    };
    let told = notes().into_iter().map(|n| Told {
        fit: fit(&n),
        values: n
            .values
            .iter()
            .filter_map(|v| Some((v.clone(), now.value(v)?.clone())))
            .collect(),
        id: n.id,
        group: n.group,
        title: n.title,
        text: n.text,
        version: n.version,
        scripts: n.scripts,
    });
    told.collect()
}

// ---- Searching ----

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub script: String,
    pub name: String,
    pub value: Value,
    /// Always the same in this version of the game. Otherwise it is what the script had at the
    /// moment of the reading.
    pub constant: bool,
}

#[derive(Debug, Serialize)]
pub struct Search {
    pub found: Vec<Found>,
    pub more: usize,
}

/// Every value whose script or name has all these words.
pub fn find(now: &Reading, query: &str) -> Search {
    let wanted: Vec<_> = query
        .to_lowercase()
        .split_whitespace()
        .take(8)
        .map(String::from)
        .collect();
    let mut search = Search {
        found: vec![],
        more: 0,
    };
    for (path, script) in &now.values {
        let constants = script.constants.iter().map(|v| (v, true));
        let all = constants.chain(script.variables.iter().map(|v| (v, false)));
        for ((name, value), constant) in all {
            let place = format!("{path}: {name}").to_lowercase();
            if !wanted.iter().all(|w| place.contains(w)) {
                continue;
            }
            if search.found.len() < MAX_FOUND {
                search.found.push(Found {
                    script: path.clone(),
                    name: name.clone(),
                    value: value.clone(),
                    constant,
                });
            } else {
                search.more += 1;
            }
        }
    }
    search
}

#[cfg(test)]
mod tests;
