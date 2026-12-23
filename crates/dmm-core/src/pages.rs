//! A mod's own page in the manager, described in docs/mod-pages.md.
//!
//! A mod can bring a file that says what is on its page: texts, values, tables, buttons and
//! its settings. The manager draws it. Nothing in the file is ever run, opened or loaded: it
//! can't hold a script, a picture or a link, and it can only name data files in the mod's own
//! folder. Everything in it comes from a stranger, so all of it is measured and cleaned here.

use crate::{
    game::Game,
    live,
    mods::{self, read_json, read_strict_json, Mod},
    order::Key,
    settings::{self, Setting},
    text::{one_line, paragraphs},
    unpack::safe_path,
    Result,
};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::rc::Rc;

pub const FILE: &str = "manager_page.json";
/// Raise it only for what an older manager would show wrongly. New kinds of parts don't need
/// it, because a manager leaves out the ones it doesn't know and says so.
const FORMAT: i64 = 1;

const MAX_TABS: usize = 12;
const MAX_PARTS: usize = 60;
const MAX_ITEMS: usize = 60;
const MAX_COLUMNS: usize = 8;
const MAX_ROWS: usize = 500;
/// On the whole page, because each of them has to be drawn.
const MAX_ALL_ROWS: usize = 2000;
const MAX_LABEL: usize = 80;
const MAX_LINE: usize = 300;
const MAX_TEXT: usize = 4000;
const MAX_DATA: u64 = 1024 * 1024;
const MAX_FILES: usize = 12;

#[derive(Debug, Default, Serialize)]
pub struct Page {
    pub title: String,
    pub text: String,
    pub tabs: Vec<Tab>,
    /// Something on it only has a value while the game runs.
    pub live: bool,
    /// The first part that this version can't show, for the player.
    pub left_out: bool,
}

#[derive(Debug, Serialize)]
pub struct Tab {
    pub title: String,
    pub parts: Vec<Part>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Heading {
        text: String,
    },
    Text {
        text: String,
        look: &'static str,
    },
    Values {
        items: Vec<Shown>,
    },
    Progress {
        label: String,
        value: Option<f64>,
        max: f64,
    },
    List {
        items: Vec<Value>,
        empty: String,
    },
    Table {
        columns: Vec<String>,
        rows: Vec<Row>,
        button: Option<Button>,
        empty: String,
    },
    Settings {
        keys: Vec<String>,
    },
    Buttons {
        items: Vec<Button>,
    },
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Shown {
    pub label: String,
    /// Null if there is none right now.
    pub value: Value,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Row {
    pub id: String,
    pub cells: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Button {
    pub label: String,
    pub press: String,
    /// What to ask first.
    pub confirm: String,
}

/// What a mod said while the game runs, by name.
type Live = Map<String, Value>;

/// Whether a mod has a page, without reading it.
pub fn has(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join(FILE)).is_ok_and(|m| m.is_file())
}

/// A mod in the list beside the pages.
#[derive(Debug, Serialize)]
pub struct Entry {
    #[serde(flatten)]
    pub key: Key,
    pub page: bool,
    pub settings: Vec<Setting>,
}

/// Every mod that is on, with its settings, in load order. One that has neither a page nor
/// settings is in it too.
pub fn all(game: &Game) -> Vec<Entry> {
    let on = mods::list(game).into_iter().filter(|m| m.enabled);
    let entry = |m: Mod| {
        let key = Key::of(&m);
        // A page of a mod whose settings can't be read still helps.
        let settings = settings::list(game, &key).unwrap_or_default();
        let page = has(&mods::path_of(game, &m));
        Entry {
            key,
            page,
            settings,
        }
    };
    on.map(entry).collect()
}

/// Far smaller than what `read_json` allows, because it is read every second.
fn small(file: &Path) -> Result<()> {
    match fs::metadata(file) {
        Ok(m) if m.len() > MAX_DATA => Err(format!("{FILE} can have up to 1 MB")),
        _ => Ok(()),
    }
}

fn find(game: &Game, key: &Key) -> Result<Mod> {
    let mut all = mods::list(game).into_iter();
    all.find(|m| Key::of(m) == *key)
        .ok_or_else(|| format!("\"{}\" is no longer there", key.entry))
}

/// A mod's page with everything filled in. `running` is whether to ask the running game too.
pub fn read(game: &Game, key: &Key, running: bool) -> Result<Page> {
    let m = find(game, key)?;
    let dir = mods::path_of(game, &m);
    let known = settings::list(game, key).unwrap_or_default();
    let shown = match running {
        true => live::shown(game, &m.id),
        false => Live::new(),
    };
    let mut reader = Reader::new(&dir, &known, shown);
    small(&dir.join(FILE))?;
    let mut page = reader.page(&read_json(&dir.join(FILE))?)?;
    if page.title.is_empty() {
        page.title = one_line(&m.name, MAX_LABEL);
    }
    Ok(page)
}

/// Tells the mod in the running game that a button on its page was pressed. `row` is the row
/// of the table it is in.
pub fn press(game: &Game, key: &Key, button: &str, row: Option<&str>) -> Result<()> {
    let page = read(game, key, true)?;
    // Only what is on the page, so nothing else can be sent.
    let parts = || page.tabs.iter().flat_map(|t| &t.parts);
    let there = match row {
        None => parts().any(|p| match p {
            Part::Buttons { items } => items.iter().any(|b| b.press == button),
            _ => false,
        }),
        Some(row) => parts().any(|p| match p {
            Part::Table {
                rows,
                button: Some(b),
                ..
            } => b.press == button && rows.iter().any(|r| r.id == row),
            _ => false,
        }),
    };
    if !there {
        return Err("The page has changed. Look at it again before you press that.".into());
    }
    live::press(game, &find(game, key)?.id, button, row)
}

/// What is wrong with a page, for its author. False for what may be fine.
pub(crate) fn mistakes(dir: &Path, known: &[Setting], scripts: &str) -> Vec<(String, bool)> {
    if !has(dir) {
        return vec![];
    }
    // Stricter than for players, because another program may read it too.
    let json = match small(&dir.join(FILE)).and_then(|()| read_strict_json(&dir.join(FILE))) {
        Ok(json) => json,
        Err(e) => return vec![(e, true)],
    };
    let mut reader = Reader::new(dir, known, Live::new());
    if let Err(e) = reader.page(&json) {
        return vec![(e, true)];
    }
    let mut found = reader.problems;
    let quoted = |name: &str| {
        scripts.contains(&format!("\"{name}\""))
            || scripts.contains(&format!("'{name}'"))
            // A dictionary can also be written as { name = value }.
            || scripts
                .match_indices(name)
                .any(|(at, _)| scripts[at + name.len()..].trim_start().starts_with('='))
    };
    let names = |all: HashSet<String>| {
        let mut all: Vec<_> = all.into_iter().filter(|n| !quoted(n)).collect();
        all.sort();
        all
    };
    let (asks, shows) = (!reader.presses.is_empty(), !reader.names.is_empty());
    for name in names(reader.presses) {
        found.push((
            format!("No script names the button \"{name}\", so pressing it may do nothing."),
            false,
        ));
    }
    for name in names(reader.names) {
        found.push((
            format!("No script names the live value \"{name}\", so it may stay empty."),
            false,
        ));
    }
    for (used, event) in [(asks, "manager_pressed"), (shows, "manager_show")] {
        if used && !scripts.contains(event) {
            found.push((format!("The page needs the event \"{event}\", and no script uses it. See docs/mod-pages.md of Defilade Mod Management."), true));
        }
    }
    found
}

struct Reader<'a> {
    dir: &'a Path,
    settings: &'a [Setting],
    live: Live,
    files: HashMap<String, Option<Rc<Value>>>,
    /// Settings that already have a place.
    placed: HashSet<String>,
    /// Buttons and live values that the mod has to know.
    presses: HashSet<String>,
    names: HashSet<String>,
    problems: Vec<(String, bool)>,
    left_out: bool,
    rows_left: usize,
    at: String,
}

impl<'a> Reader<'a> {
    fn new(dir: &'a Path, settings: &'a [Setting], live: Live) -> Self {
        Reader {
            dir,
            settings,
            live,
            files: HashMap::new(),
            placed: HashSet::new(),
            presses: HashSet::new(),
            names: HashSet::new(),
            problems: vec![],
            left_out: false,
            rows_left: MAX_ALL_ROWS,
            at: String::new(),
        }
    }

    fn wrong(&mut self, text: impl std::fmt::Display) {
        let at = &self.at;
        let text = match at.is_empty() {
            true => text.to_string(),
            false => format!("{at}: {text}"),
        };
        // A large page could have thousands.
        if self.problems.len() < 50 {
            self.problems.push((text, true));
        }
    }

    fn page(&mut self, json: &Value) -> Result<Page> {
        match json["format"].as_i64() {
            Some(FORMAT) => {}
            Some(n) if n > FORMAT => {
                return Err("This page needs a newer version of the manager.".into())
            }
            _ => return Err(format!("{FILE} needs \"format\": {FORMAT}")),
        }
        self.only(json, &["format", "title", "text", "tabs", "parts"]);
        let title = self.line(json, "title", MAX_LABEL, false);
        let text = self.line(json, "text", MAX_LINE, false);
        let mut tabs = Vec::new();
        match (json.get("tabs"), json.get("parts")) {
            (Some(all), None) => {
                // Named first, so that "the rest" on one tab leaves out what is on a later one.
                for tab in list(all).iter().take(MAX_TABS) {
                    self.place(tab);
                }
                for (i, tab) in self.items(all, "tabs", MAX_TABS).iter().enumerate() {
                    self.at = format!("Tab {}", i + 1);
                    self.only(tab, &["title", "parts"]);
                    let title = self.line(tab, "title", MAX_LABEL, true);
                    let parts = self.parts(&tab["parts"], i + 1);
                    tabs.push(Tab { title, parts });
                }
            }
            (None, Some(parts)) => {
                self.place(json);
                let parts = self.parts(parts, 0);
                tabs.push(Tab {
                    title: String::new(),
                    parts,
                });
            }
            _ => self.wrong("Give the page either \"parts\" or \"tabs\""),
        }
        self.at.clear();
        Ok(Page {
            title,
            text,
            tabs,
            live: !self.names.is_empty() || !self.presses.is_empty(),
            left_out: self.left_out,
        })
    }

    fn place(&mut self, holder: &Value) {
        for part in list(&holder["parts"]).iter().take(MAX_PARTS) {
            if part["type"] == "settings" {
                let keys = list(&part["keys"]).iter().take(MAX_ITEMS);
                self.placed
                    .extend(keys.filter_map(|k| k.as_str().map(String::from)));
            }
        }
    }

    fn parts(&mut self, all: &Value, tab: usize) -> Vec<Part> {
        let all = self.items(all, "parts", MAX_PARTS);
        let mut out = Vec::new();
        for (i, part) in all.iter().enumerate() {
            self.at = match tab {
                0 => format!("Part {}", i + 1),
                _ => format!("Tab {tab}, part {}", i + 1),
            };
            out.extend(self.part(part));
        }
        out
    }

    fn part(&mut self, p: &Value) -> Option<Part> {
        let kind = p["type"].as_str().unwrap_or_default();
        Some(match kind {
            "heading" => {
                self.only(p, &["type", "text"]);
                Part::Heading {
                    text: self.line(p, "text", MAX_LABEL, true),
                }
            }
            "text" => {
                self.only(p, &["type", "text", "look"]);
                let look = match p.get("look").map(|l| l.as_str().unwrap_or_default()) {
                    None | Some("normal") => "normal",
                    Some("note") => "note",
                    Some("warning") => "warning",
                    Some(_) => {
                        self.wrong("\"look\" can be \"normal\", \"note\" or \"warning\"");
                        "normal"
                    }
                };
                let text = match &p["text"] {
                    Value::String(s) => paragraphs(s, MAX_TEXT),
                    other => match self.value(other) {
                        Value::Null => String::new(),
                        Value::String(s) => s,
                        v => v.to_string(),
                    },
                };
                Part::Text { text, look }
            }
            "values" => {
                self.only(p, &["type", "items"]);
                let items = self.items(&p["items"], "items", MAX_ITEMS);
                let shown = items.iter().map(|item| {
                    self.only(item, &["label", "value"]);
                    let label = self.line(item, "label", MAX_LABEL, true);
                    let value = self.value(&item["value"]);
                    Shown { label, value }
                });
                Part::Values {
                    items: shown.collect(),
                }
            }
            "progress" => {
                self.only(p, &["type", "label", "value", "max"]);
                let label = self.line(p, "label", MAX_LABEL, true);
                let value = self.value(&p["value"]).as_f64();
                let max = match p.get("max") {
                    None => 100.0,
                    Some(max) => self.value(max).as_f64().unwrap_or(0.0),
                };
                Part::Progress { label, value, max }
            }
            "list" => {
                self.only(p, &["type", "items", "empty"]);
                let items = self.many(&p["items"]);
                let items = items.iter().map(clean).collect();
                let empty = self.line(p, "empty", MAX_LINE, false);
                Part::List { items, empty }
            }
            "table" => self.table(p),
            "settings" => {
                self.only(p, &["type", "keys"]);
                self.settings(p)
            }
            "buttons" => {
                self.only(p, &["type", "items"]);
                let items = self.items(&p["items"], "items", MAX_ITEMS);
                Part::Buttons {
                    items: items.iter().filter_map(|b| self.button(b)).collect(),
                }
            }
            _ => {
                self.left_out = true;
                let kind = one_line(kind, MAX_LABEL);
                self.wrong(format!("There is no part of the type \"{kind}\""));
                return None;
            }
        })
    }

    fn table(&mut self, p: &Value) -> Part {
        self.only(p, &["type", "columns", "rows", "button", "empty"]);
        let columns = self.items(&p["columns"], "columns", MAX_COLUMNS);
        let mut names = Vec::new();
        let mut from = Vec::new();
        for c in &columns {
            self.only(c, &["title", "from"]);
            names.push(self.line(c, "title", MAX_LABEL, true));
            from.push(self.line(c, "from", MAX_LABEL, true));
        }
        let button = p.get("button").and_then(|b| self.button(b));
        let rows = self.many(&p["rows"]);
        let row = |r: &Value| Row {
            id: match &r["id"] {
                Value::String(s) => s.chars().take(MAX_LINE).collect(),
                // Godot writes every number it read from a file with a decimal point.
                Value::Number(n) => whole(n),
                _ => String::new(),
            },
            cells: from.iter().map(|f| clean(&r[f.as_str()])).collect(),
        };
        let rows: Vec<Row> = rows.iter().map(row).collect();
        if button.is_some() && rows.iter().any(|r| r.id.is_empty()) {
            self.wrong("Every row needs an \"id\", so the mod knows which button was pressed");
        }
        let empty = self.line(p, "empty", MAX_LINE, false);
        Part::Table {
            columns: names,
            rows,
            button,
            empty,
        }
    }

    fn settings(&mut self, p: &Value) -> Part {
        let known = self.settings;
        if p.get("keys").is_none() {
            let rest = known.iter().filter(|s| !self.placed.contains(&s.key));
            let keys: Vec<String> = rest.map(|s| s.key.clone()).collect();
            self.placed.extend(keys.iter().cloned());
            return Part::Settings { keys };
        }
        let mut keys = Vec::new();
        for key in self.items(&p["keys"], "keys", MAX_ITEMS) {
            let key = key.as_str().unwrap_or_default();
            if known.iter().any(|s| s.key == key) {
                keys.push(key.to_string());
            } else {
                let key = one_line(key, MAX_LABEL);
                // One registered in a loop can't be seen from outside.
                let text = format!("{}: No setting \"{key}\" was found in the scripts", self.at);
                self.problems.push((text, false));
            }
        }
        Part::Settings { keys }
    }

    fn button(&mut self, b: &Value) -> Option<Button> {
        self.only(b, &["label", "press", "confirm"]);
        let label = self.line(b, "label", MAX_LABEL, true);
        let press = self.line(b, "press", MAX_LABEL, true);
        let confirm = self.line(b, "confirm", MAX_LINE, false);
        if label.is_empty() || press.is_empty() {
            return None;
        }
        self.presses.insert(press.clone());
        Some(Button {
            label,
            press,
            confirm,
        })
    }

    /// One value, written in place or taken from somewhere else.
    fn value(&mut self, v: &Value) -> Value {
        if v.is_object() {
            let found = self.look_up(v);
            let found = clean(&found.unwrap_or_default());
            return if found.is_null() {
                clean(&v["else"])
            } else {
                found
            };
        }
        if v.is_null() || v.is_array() {
            self.wrong(
                "A value is a text, a number, true or false, or { \"live\": … } or { \"file\": … }",
            );
        }
        clean(v)
    }

    /// The same for something with many entries.
    fn many(&mut self, v: &Value) -> Vec<Value> {
        let found: Vec<Value> = self.entries(v);
        self.rows_left -= found.len();
        found
    }

    fn entries(&mut self, v: &Value) -> Vec<Value> {
        let most = MAX_ROWS.min(self.rows_left);
        let first = |all: &[Value]| all.iter().take(most).cloned().collect();
        let found = match v {
            Value::Array(all) => return first(all),
            Value::Object(_) => self.look_up(v),
            _ => {
                self.wrong("It needs a list, or { \"live\": … } or { \"file\": … }");
                None
            }
        };
        match found {
            Some(Value::Array(all)) => first(&all),
            _ => first(list(&v["else"])),
        }
    }

    fn look_up(&mut self, v: &Value) -> Option<Value> {
        self.only(v, &["live", "file", "at", "else"]);
        match (&v["live"], &v["file"]) {
            (Value::String(name), Value::Null) => {
                self.names.insert(name.clone());
                self.live.get(name).map(short)
            }
            (Value::Null, Value::String(file)) => {
                let whole = self.file(file)?;
                let mut at = &*whole;
                for step in v["at"].as_str().into_iter().flat_map(|a| a.split('.')) {
                    at = match at {
                        Value::Array(all) => all.get(step.parse::<usize>().ok()?)?,
                        other => other.get(step)?,
                    };
                }
                Some(short(at))
            }
            _ => {
                self.wrong("A value from elsewhere needs either \"live\" or \"file\"");
                None
            }
        }
    }

    /// A data file in the mod's own folder. It doesn't have to be there yet.
    fn file(&mut self, name: &str) -> Option<Rc<Value>> {
        if let Some(known) = self.files.get(name) {
            return known.clone();
        }
        let shown = one_line(name, MAX_LINE);
        // Checked before anything looks for it: see `holds` in unpack.rs.
        let path = safe_path(name)
            .ok()
            .filter(|_| name.to_ascii_lowercase().ends_with(".json"));
        let Some(path) = path else {
            self.wrong(format!(
                "\"{shown}\" has to be a .json file in the mod's own folder"
            ));
            return None;
        };
        if self.files.len() >= MAX_FILES {
            self.wrong(format!("A page can use up to {MAX_FILES} files"));
            return None;
        }
        // A link in there could lead anywhere.
        let mut at = self.dir.to_path_buf();
        let mut parts = path.components().peekable();
        let mut fine = true;
        while let Some(part) = parts.next() {
            at.push(part);
            fine = fine
                && fs::symlink_metadata(&at).is_ok_and(|m| match parts.peek() {
                    Some(_) => m.is_dir(),
                    None => m.is_file() && m.len() <= MAX_DATA,
                });
        }
        let read = || {
            let text = crate::text::json_from_godot(&fs::read(&at).ok()?);
            serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
        };
        let found: Option<Rc<Value>> = fine.then(read).flatten().map(Rc::new);
        self.files.insert(name.into(), found.clone());
        found
    }

    fn items(&mut self, v: &Value, name: &str, most: usize) -> Vec<Value> {
        let all = list(v);
        if !v.is_array() {
            self.wrong(format!("\"{name}\" has to be a list"));
        } else if all.len() > most {
            self.wrong(format!("\"{name}\" can have up to {most} entries"));
        }
        all.iter().take(most).cloned().collect()
    }

    fn line(&mut self, from: &Value, name: &str, longest: usize, needed: bool) -> String {
        match from.get(name) {
            Some(Value::String(s)) if !s.trim().is_empty() => {
                if s.chars().count() > longest {
                    self.wrong(format!("\"{name}\" can have up to {longest} characters"));
                }
                one_line(s, longest)
            }
            None if !needed => String::new(),
            None => {
                self.wrong(format!("\"{name}\" is missing"));
                String::new()
            }
            _ => {
                self.wrong(format!("\"{name}\" has to be a text"));
                String::new()
            }
        }
    }

    /// Finds misspelled names, which would otherwise do nothing without a word.
    fn only(&mut self, v: &Value, names: &[&str]) {
        let Some(v) = v.as_object() else {
            self.wrong("This has to be written in { }");
            return;
        };
        let unknown: Vec<_> = v.keys().filter(|k| !names.contains(&k.as_str())).collect();
        for name in unknown.into_iter().take(5) {
            let name = one_line(name, MAX_LABEL);
            self.wrong(format!(
                "\"{name}\" isn't known here. There is: {}",
                names.join(", ")
            ));
        }
    }
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn whole(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
        _ => n.to_string(),
    }
}

/// A copy with no more than a page can use. A stranger decides how large a file is and how
/// often a page asks for it.
fn short(v: &Value) -> Value {
    let one = |v: &Value| match v {
        Value::String(s) => s.chars().take(MAX_TEXT).collect::<String>().into(),
        Value::Number(_) | Value::Bool(_) => v.clone(),
        _ => Value::Null,
    };
    let row = |v: &Value| match v {
        Value::Object(o) => {
            let some = o
                .iter()
                .filter(|(k, _)| k.len() <= MAX_LINE)
                .take(MAX_ITEMS);
            Value::Object(some.map(|(k, v)| (k.clone(), one(v))).collect())
        }
        v => one(v),
    };
    match v {
        Value::Array(all) => all.iter().take(MAX_ROWS).map(row).collect(),
        v => one(v),
    }
}

/// Something small enough to show in one place. Null for the rest.
fn clean(v: &Value) -> Value {
    match v {
        Value::String(s) => one_line(s, MAX_LINE).into(),
        Value::Number(_) | Value::Bool(_) => v.clone(),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        developer::Config,
        install, mistakes,
        mods::tests::{add, game},
        pack,
    };
    use serde_json::json;
    use std::path::PathBuf;

    fn example() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/example_page_mod")
    }

    fn put(dir: &Path, page: &Value) {
        fs::write(dir.join(FILE), page.to_string()).unwrap();
    }

    fn told(dir: &Path, page: Value) -> Vec<String> {
        put(dir, &page);
        let found = super::mistakes(dir, &[], "manager_show manager_pressed");
        found.into_iter().map(|(text, _)| text).collect()
    }

    #[test]
    fn the_example_has_no_mistakes_and_comes_and_goes_as_one_mod() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = g.mod_roots[0].join("example_page_mod");
        fs::create_dir_all(&dir).unwrap();
        for file in ["mod.json", "main.gd", FILE] {
            fs::copy(example().join(file), dir.join(file)).unwrap();
        }
        let config = Config {
            mods: vec!["example_page_mod".into()],
            ..Config::default()
        };
        assert_eq!(mistakes::check(&g, &config).mistakes, []);

        let m = &mods::list(&g)[0];
        let zip = t.path().join("one.zip");
        assert_eq!(pack::pack(&g, m, &config, &zip).unwrap().mistakes, []);
        let there = tempfile::tempdir().unwrap();
        let new = game(there.path());
        install::from_zip(&new, &zip).unwrap();
        assert!(all(&new).is_empty()); // New mods are off.
        let key = Key::of(&mods::list(&new)[0]);
        mods::set_all_enabled(&new, &[key], true).unwrap();
        let [one] = &all(&new)[..] else { panic!() };
        assert!(one.page && one.settings.len() == 3);
        let page = read(&new, &one.key, false).unwrap();
        assert_eq!(
            (page.tabs.len(), page.live, page.left_out),
            (2, true, false)
        );
        // The rest of the settings leaves out the two that were named.
        assert_eq!(
            page.tabs[1].parts[2],
            Part::Settings {
                keys: vec!["name".into()]
            }
        );
        mods::remove(&new, 0, "example_page_mod", true).unwrap();
        assert!(all(&new).is_empty());
    }

    #[test]
    fn fills_in_values_from_files_and_from_the_game() {
        let t = tempfile::tempdir().unwrap();
        let data = "{\"best\": {\"waves\": [3.0, 5.0]}, \"all\": [{\"id\": 7.0, \"n\": \"A\u{202e}b\\tc\", \"x\": {}}], \"bell\": \"\u{7}\"}";
        fs::write(t.path().join("a.json"), data).unwrap();
        let page = json!({"format": 1, "parts": [
            {"type": "values", "items": [
                {"label": "Wave", "value": {"file": "a.json", "at": "best.waves.1"}},
                {"label": "None", "value": {"file": "a.json", "at": "best.nothing", "else": "-"}},
                {"label": "Men", "value": {"live": "men"}},
                {"label": "Gone", "value": {"live": "gone", "else": 0}},
            ]},
            {"type": "table", "columns": [{"title": "N", "from": "n"}, {"title": "X", "from": "x"}],
             "rows": {"file": "a.json", "at": "all"}, "button": {"label": "Go", "press": "go"}},
            {"type": "list", "items": {"live": "names"}},
        ]});
        let live = json!({"men": 312, "names": ["a", ["b"]]});
        let mut reader = Reader::new(t.path(), &[], live.as_object().unwrap().clone());
        let page = reader.page(&page).unwrap();
        assert_eq!(reader.problems, []);
        let parts = &page.tabs[0].parts;
        let Part::Values { items } = &parts[0] else {
            panic!()
        };
        let values: Vec<_> = items.iter().map(|i| i.value.clone()).collect();
        assert_eq!(json!(values), json!([5.0, "-", 312, 0]));
        let Part::Table { rows, .. } = &parts[1] else {
            panic!()
        };
        assert_eq!(rows[0].id, "7");
        assert_eq!(rows[0].cells, [json!("Ab c"), Value::Null]);
        assert!(
            matches!(&parts[2], Part::List { items, .. } if items == &[json!("a"), Value::Null])
        );
    }

    #[test]
    fn never_looks_outside_the_mod() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("mod");
        fs::create_dir(&dir).unwrap();
        fs::write(t.path().join("secret.json"), "{\"a\": 1}").unwrap();
        fs::write(dir.join("notes.txt"), "{\"a\": 1}").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(t.path(), dir.join("out")).unwrap();
            std::os::unix::fs::symlink(t.path().join("secret.json"), dir.join("in.json")).unwrap();
        }
        for file in [
            "../secret.json",
            "out/secret.json",
            "in.json",
            "notes.txt",
            "/etc/x.json",
            "\\\\server\\share\\x.json",
            "C:\\x.json",
            "nul.json",
        ] {
            let mut reader = Reader::new(&dir, &[], Live::new());
            assert_eq!(reader.file(file), None, "{file}");
        }
    }

    #[test]
    fn names_what_is_wrong_and_shows_the_rest() {
        let t = tempfile::tempdir().unwrap();
        let said = told(
            t.path(),
            json!({"format": 1, "script": "x.gd", "parts": [
                {"type": "html", "text": "<b>"},
                {"type": "text", "txt": "a", "text": "ok"},
                {"type": "buttons", "items": [{"label": "Go"}]},
                {"type": "settings", "keys": ["nope"]},
                {"type": "values", "items": 5},
                7,
            ]}),
        );
        let all = said.join("\n");
        for part in [
            "\"script\" isn't known here",
            "Part 1: There is no part of the type \"html\"",
            "Part 2: \"txt\" isn't known here. There is: type, text, look",
            "Part 3: \"press\" is missing",
            "No setting \"nope\"",
            "Part 5: \"items\" has to be a list",
        ] {
            assert!(all.contains(part), "{part} in\n{all}");
        }
        assert!(told(t.path(), json!({"format": 2}))[0].contains("newer version"));
        assert!(told(t.path(), json!({"text": "a".repeat(1_100_000)}))[0].contains("1 MB"));
        assert!(told(t.path(), json!({}))[0].contains("\"format\": 1"));

        let page = json!({"format": 1, "parts": [
            {"type": "text", "text": {"live": "fps"}},
            {"type": "buttons", "items": [{"label": "Go", "press": "go"}]},
        ]});
        put(t.path(), &page);
        let check = |text: &str| super::mistakes(t.path(), &[], text).len();
        assert_eq!(check(""), 4);
        assert_eq!(check("manager_show { fps = 1 } manager_pressed 'go'"), 0);
    }

    #[test]
    fn a_hostile_page_costs_little() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "big", "");
        let dir = g.mod_roots[0].join("big");
        let rows: Vec<_> = (0..20_000).map(|i| json!({"id": i})).collect();
        fs::write(dir.join("rows.json"), json!(rows).to_string()).unwrap();
        let table = json!({"type": "table", "columns": [{"title": "I", "from": "id"}], "rows": {"file": "rows.json"}});
        let tab = json!({"title": "T".repeat(5000), "parts": vec![table; 100]});
        put(&dir, &json!({"format": 1, "tabs": vec![tab; 20]}));
        let begun = std::time::Instant::now();
        let page = read(&g, &Key::of(&mods::list(&g)[0]), false).unwrap();
        assert!(begun.elapsed().as_secs() < 5, "{:?}", begun.elapsed());
        assert_eq!(page.tabs.len(), MAX_TABS);
        assert_eq!(page.tabs[0].title.len(), MAX_LABEL);
        let cells = page.tabs.iter().flat_map(|t| &t.parts).map(|p| match p {
            Part::Table { rows, .. } => rows.len(),
            _ => 0,
        });
        assert!(cells.sum::<usize>() <= MAX_ALL_ROWS);
    }

    #[test]
    fn only_a_button_on_the_page_can_be_pressed() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        add(&g.mod_roots[0], "m", "");
        let rows = json!([{"id": "a"}]);
        put(
            &g.mod_roots[0].join("m"),
            &json!({"format": 1, "parts": [
                {"type": "buttons", "items": [{"label": "Go", "press": "go"}]},
                {"type": "table", "columns": [], "rows": rows, "button": {"label": "X", "press": "row"}},
            ]}),
        );
        let key = Key::of(&mods::list(&g)[0]);
        let said = |button, row| press(&g, &key, button, row).unwrap_err();
        for (button, row) in [
            ("other", None),
            ("row", None),
            ("row", Some("b")),
            ("go", Some("a")),
        ] {
            assert!(said(button, row).contains("changed"), "{button}");
        }
        // These get as far as the game, which isn't there.
        assert!(said("go", None).contains("Play") && said("row", Some("a")).contains("Play"));
    }
}
