//! Reads what a mod's scripts change in the game, without running them.
//!
//! Defilade mods hardly ever replace files. They change the running game: they set values
//! on its objects, swap an object's script for their own, and listen for keys. Each of
//! those is a `Touch` here. A touch also knows which of the mod's own settings it depends
//! on, because that is what makes it possible to give up one part of a mod and keep the rest.
//!
//! This follows names through a script; it is not a full GDScript reader. Whatever it can't
//! follow is left out or marked as unsure, never guessed at.

use regex::Regex;
use serde::Serialize;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// Only after the person presses a button or key.
    Asked,
    /// At certain moments, such as the start of a match.
    Once,
    /// Again and again while the game runs.
    Always,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Sets a value. The text is kept only if it is written out in place.
    Set(Option<String>),
    /// Puts its own script on a game object: (method, whether it also runs the original).
    Swap(Vec<(String, bool)>),
    /// Reacts to a key. Has details if it goes through DefiladeSE's list of keys.
    Key(Option<Hotkey>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hotkey {
    pub action: String,
    /// What the mod says it does. Empty if that is worked out while running.
    pub label: String,
    /// Written out in the call, so no setting changes it.
    pub fixed: bool,
}

#[derive(Debug, Clone)]
pub struct Touch {
    /// What is changed, such as `soldier.move_speed` or `key F8`.
    pub target: String,
    pub act: Act,
    pub when: When,
    /// The new value is worked out from the old one, so two mods can both do it.
    pub relative: bool,
    /// Settings this depends on. Of each group, at least one has to be on.
    pub needs: Needs,
    /// Only for units that are dead (true) or alive (false), if the script checks.
    pub dead: Option<bool>,
    pub file: String,
    pub line: usize,
}

/// Groups of settings that can stand in for each other.
pub type Needs = BTreeSet<BTreeSet<String>>;
type Origins = BTreeSet<String>;

/// Longer lines hold data. People write far shorter ones.
const MAX_LINE: usize = 4000;
/// How many names may stand for each other in one expression. Real ones have a handful.
const MAX_STEPS: usize = 60;

/// Marks a mod's own menu switch among its settings.
const TOGGLE: char = '~';
/// Stands for a setting that is never on.
const NEVER: &str = "!";
/// Stand for "only dead units" and "only living ones".
const DEAD: &str = "!dead";
const ALIVE: &str = "!alive";

fn re(cell: &'static LazyLock<Regex>) -> &'static Regex {
    cell
}

macro_rules! regexes {
    ($($name:ident = $text:expr;)*) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());)*
    };
}

regexes! {
    FUNC = r"^(\s*)(?:static\s+)?func\s+(\w+)\s*\((.*)$";
    ASSIGN = r"^(?:@\w+(?:\([^)]*\))?\s+)*(?:static\s+)?(var\s+|const\s+)?(\w+)\s*(?::\s*(\w+)?[\w\[\], ]*)?\s*:?=\s*([^=].*)$";
    FOR = r"^for\s+(\w+)(?:\s*:\s*\w+)?\s+in\s+(.+):";
    SETTER = r#"([\w.]+(?:\([^()]*\))?|\([^()]*\))\.set\(\s*&?"(\w+)"\s*,\s*"#;
    SHADER = r#"([\w.]+|\([^()]*\))\.set_shader_parameter\(\s*&?"(\w+)"\s*,\s*"#;
    SET_PROP = r#"\.(?:set_prop|scale_prop)\(\s*([\w.]+)\s*,\s*"(\w+)"\s*,\s*"#;
    SET_GAME = r#"\.set_game_prop\(\s*"(\w+)"\s*,\s*"#;
    ENGINE = r"\b(Engine\.\w+)\s*=\s*([^=].*)$";
    MEMBER = r"^([a-z_]\w*(?:\.\w+)*)\.(\w+)\s*[-+*/]?=\s*([^=].*)$";
    SWAP = r"([\w.]+)\.set_script\(\s*(\w+)\s*\)";
    EXTENDS = r#"extends\s+(?:\\?"([^"\\]+)\\?"|(\w+))"#;
    KEY_CHECK = r"\bkeycode\s*(?:==|in)\s*(.+)";
    ANY_KEY = r"\bKEY_([A-Z]\w+)\b";
    KEY_NAME = r"\bKEY_(F\d+)\b";
    HOTKEY = r#"register_hotkey\(\s*"([^"]*)"\s*,\s*([\w.]+)\s*,\s*(?:"([^"]*)")?"#;
    GET_SETTING = r#"get_setting\(\s*&?"(\w+)""#;
    REGISTER = r#"register_setting\(\s*"(\w+)""#;
    RES = r#""(res://[^"]+)""#;
    GET = r#"^(.*)\.get\(\s*&?"(\w+)"\s*\)$"#;
    GET_PROP = r#"\.get_prop\(\s*([\w.]+)\s*,\s*"(\w+)""#;
    NODE = r#"get_node(?:_or_null)?\(\s*\^?"([^"]+)"\s*\)$"#;
    WORD = r"\b[A-Za-z_]\w*\b";
    ON = r#"\.(?:on|watch_nodes)\(\s*"([^"]+)"\s*,\s*(?:func\s*\(\s*(\w*)|(\w+))"#;
    HAS_FILE = r#"^FileAccess\.file_exists\([\w.]*resolve_path\("([^"]+)"\)\)$"#;
    ONE_CASE = r#"^"\w+"\s*:\s*\w+ = "#;
    IS_DEAD = r#"^(?:bool\()?\w+\.(?:get\("dead"\)|dead)\)?$"#;
    CASE = r#"^"(\w+)"\s*:$"#;
    NUMBER = r"^-?\d+(\.\d+)?$";
}

struct Line {
    no: usize,
    indent: usize,
    /// Without comments.
    text: String,
    func: Option<usize>,
    /// Inside a setting's `callback` or a button's, so it runs when the person clicks.
    asked: bool,
    /// The file's own functions named here, with where the name ends.
    names: Vec<(usize, usize)>,
}

struct Func {
    name: String,
    params: Vec<(String, Option<String>)>,
}

struct File {
    name: String,
    lines: Vec<Line>,
    funcs: Vec<Func>,
    /// Text in triple quotes, with the function it is in. Mods build scripts out of it.
    blocks: Vec<(Option<usize>, String)>,
}

/// Every change the scripts make. `files` holds (path in the mod, text), and `exists` tells
/// whether the mod came with a file, since some switch on extras only when one is there.
pub fn touches(files: &[(String, String)], exists: &dyn Fn(&str) -> bool) -> Vec<Touch> {
    let parsed: Vec<File> = files.iter().map(|(n, t)| parse(n, t)).collect();
    let mut keys = BTreeSet::new();
    for (_, text) in files {
        keys.extend(re(&REGISTER).captures_iter(text).map(|c| c[1].to_string()));
    }
    let mut out = Vec::new();
    for f in &parsed {
        Reader::new(f, &parsed, &keys, exists).run(&mut out);
    }
    out
}

fn parse(name: &str, text: &str) -> File {
    let (mut lines, mut funcs, mut blocks) = (Vec::new(), Vec::<Func>::new(), Vec::new());
    let mut current: Option<(usize, usize)> = None; // (function, its indent)
    let mut callback: Option<usize> = None;
    let mut ending: Option<usize> = None;
    let mut block: Option<String> = None;
    for (i, raw) in text.lines().enumerate() {
        let mut raw = raw.to_string();
        if let Some(open) = &mut block {
            let Some(end) = raw.find("\"\"\"") else {
                open.push_str(&raw);
                open.push('\n');
                continue;
            };
            open.push_str(&raw[..end]);
            blocks.push((current.map(|c| c.0), block.take().unwrap_or_default()));
            raw = raw[end + 3..].to_string();
        } else if let Some(start) = raw.find("\"\"\"") {
            let rest = raw[start + 3..].to_string();
            match rest.find("\"\"\"") {
                Some(end) => blocks.push((current.map(|c| c.0), rest[..end].to_string())),
                None => block = Some(rest + "\n"),
            }
            raw.truncate(start);
        }
        let text = without_comment(&raw);
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.len() > MAX_LINE {
            continue;
        }
        let indent = text.len() - text.trim_start().len();
        if let Some(c) = re(&FUNC).captures(&text) {
            current = Some((funcs.len(), indent));
            funcs.push(Func {
                name: c[2].to_string(),
                params: params(&c[3]),
            });
        } else if current.is_some_and(|(_, at)| indent <= at)
            && !trimmed.starts_with([')', '}', ']'])
        {
            current = None;
        }
        callback = callback.filter(|at| indent > *at);
        ending = ending.filter(|at| indent > *at);
        if trimmed.contains("\"match_ended\"") {
            ending = Some(indent);
        }
        // Mods put things back when a match ends. That isn't a change of its own.
        if ending.is_some() {
            continue;
        }
        let func = current.map(|c| c.0);
        let mut push = |indent, text: &str| {
            lines.push(Line {
                no: i + 1,
                indent,
                text: text.trim().to_string(),
                func,
                asked: callback.is_some(),
                names: vec![],
            });
        };
        // `if x: y` reads the same as on two lines.
        let split = ["if ", "elif ", "else", "for "]
            .iter()
            .any(|w| trimmed.starts_with(w))
            || re(&ONE_CASE).is_match(trimmed);
        match condition(trimmed) {
            (head, body) if split && !body.is_empty() => {
                push(indent, &format!("{head}:"));
                body.split("; ").for_each(|b| push(indent + 1, b));
            }
            _ => push(indent, trimmed),
        }
        let clicked = [
            "\"callback\"",
            "pressed.connect",
            "toggled.connect",
            "value_changed.connect",
            "item_selected.connect",
        ];
        if trimmed.ends_with(':') && clicked.iter().any(|w| trimmed.contains(w)) {
            callback = Some(indent);
        }
    }
    let index: HashMap<&str, usize> = funcs
        .iter()
        .enumerate()
        .map(|(i, f)| (f.name.as_str(), i))
        .collect();
    for l in &mut lines {
        let words = re(&WORD).find_iter(&l.text);
        l.names = words
            .filter_map(|w| Some((*index.get(w.as_str())?, w.end())))
            .collect();
    }
    File {
        name: name.into(),
        lines,
        funcs,
        blocks,
    }
}

fn without_comment(line: &str) -> String {
    let mut quote = None;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            _ if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(q), _) if q == c => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => return line[..i].to_string(),
            _ => {}
        }
    }
    line.to_string()
}

fn params(text: &str) -> Vec<(String, Option<String>)> {
    let inside = until_closed(text);
    let split = split_top(inside, ',');
    let named = split.iter().filter_map(|p| {
        let p = p.split('=').next()?.trim();
        let (name, kind) = p.split_once(':').unwrap_or((p, ""));
        let kind = kind.trim();
        let name = name.trim().to_string();
        (!name.is_empty()).then(|| (name, (!kind.is_empty()).then(|| kind.to_string())))
    });
    named.collect()
}

/// The text up to the bracket that closes the one just before it.
fn until_closed(text: &str) -> &str {
    let (mut depth, mut quote, mut escaped) = (0, None, false);
    for (i, c) in text.char_indices() {
        match (quote, c) {
            _ if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(q), _) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') if depth == 0 => return &text[..i],
            (None, ')' | ']' | '}') => depth -= 1,
            _ => {}
        }
    }
    text
}

/// Splits at a separator that isn't inside brackets or quotes.
fn split_top(text: &str, at: char) -> Vec<&str> {
    let (mut depth, mut quote, mut from, mut out) = (0, None, 0, Vec::new());
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), _) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth -= 1,
            (None, _) if c == at && depth == 0 => {
                out.push(&text[from..i]);
                from = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&text[from..]);
    out
}

/// Game classes that mods name in types.
fn of_class(name: &str) -> Option<&'static str> {
    Some(match name {
        "Soldier" => "soldier",
        "Vehicle" => "vehicle",
        "Squad" => "squad",
        "Game" => "game",
        "CommandLayer" => "game.command",
        _ => return None,
    })
}

/// One of the objects in a list of the game.
fn item_of(list: &str) -> String {
    match list {
        "game.soldiers" | "squad.members" | "squad.men" => "soldier".into(),
        "game.vehicles" => "vehicle".into(),
        "game.squads" => "squad".into(),
        other => format!("{other}[]"),
    }
}

/// `Main/CollapseFX/BlockHitFX` is the same object as `game.collapse_fx.block_hit_fx`.
fn node_path(path: &str) -> Option<String> {
    let path = path.trim_start_matches("/root/");
    let rest = path.strip_prefix("Main")?;
    let mut out = String::from("game");
    for part in rest.split('/').filter(|p| !p.is_empty()) {
        out.push('.');
        out.push_str(&snake(part));
    }
    Some(out)
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    let mut lower = false;
    for c in name.chars() {
        if c.is_uppercase() && lower {
            out.push('_');
        }
        lower = c.is_lowercase();
        out.extend(c.to_lowercase());
    }
    out
}

struct Reader<'a> {
    file: &'a File,
    all: &'a [File],
    keys: &'a BTreeSet<String>,
    exists: &'a dyn Fn(&str) -> bool,
    /// Which function (or none) a name belongs to, and what it stands for.
    names: HashMap<(Option<usize>, String), Origins>,
    returns: HashMap<usize, Origins>,
    /// Variables that hold a setting's value.
    settings: HashMap<String, String>,
    constants: HashMap<String, String>,
    toggles: BTreeSet<String>,
    /// Variables that hold whether a unit is dead.
    dead: BTreeSet<String>,
    /// How far into an expression `origins` is.
    steps: Cell<usize>,
}

impl<'a> Reader<'a> {
    fn new(
        file: &'a File,
        all: &'a [File],
        keys: &'a BTreeSet<String>,
        exists: &'a dyn Fn(&str) -> bool,
    ) -> Self {
        Reader {
            file,
            all,
            keys,
            exists,
            names: HashMap::new(),
            returns: HashMap::new(),
            settings: HashMap::new(),
            constants: HashMap::new(),
            toggles: BTreeSet::new(),
            dead: BTreeSet::new(),
            steps: Cell::new(0),
        }
    }

    fn run(mut self, out: &mut Vec<Touch>) {
        for f in &self.file.lines {
            if let Some(c) = re(&ASSIGN).captures(&f.text) {
                let value = c[4].trim_end_matches(',').to_string();
                if let Some(s) = re(&GET_SETTING).captures(&value) {
                    self.settings.insert(c[2].into(), s[1].into());
                }
                // `var stats = stats_on and not online` is off whenever the setting is.
                for part in split_words(&value, " and ") {
                    if let Some(key) = self.settings.get(part.trim()).cloned() {
                        self.settings.entry(c[2].into()).or_insert(key);
                    }
                }
                if re(&IS_DEAD).is_match(value.trim()) {
                    self.dead.insert(c[2].into());
                }
                if f.func.is_none() {
                    self.constants.insert(c[2].into(), value);
                }
            }
        }
        for (i, f) in self.file.funcs.iter().enumerate() {
            for (name, kind) in &f.params {
                if let Some(o) = kind.as_deref().and_then(of_class) {
                    self.learn(Some(i), name, [o.to_string()].into());
                }
            }
        }
        // Each pass follows names one call further. Real mods settle after three.
        for _ in 0..5 {
            self.follow();
        }
        let when = self.reached();
        self.find_toggles(&when);
        let needs = self.needs(&when);
        self.collect(&when, &needs, out);
    }

    fn learn(&mut self, scope: Option<usize>, name: &str, what: Origins) {
        if what.is_empty() {
            return;
        }
        let known = self.names.entry((scope, name.into())).or_default();
        // More than a few means the name is used for all sorts of things.
        if known.len() < 6 {
            known.extend(what);
        }
    }

    fn follow(&mut self) {
        let file = self.file;
        for l in &file.lines {
            if let Some(c) = re(&FOR).captures(&l.text) {
                let items = self.origins(&c[2], l.func);
                self.learn(l.func, &c[1], items.iter().map(|o| item_of(o)).collect());
            } else if let Some(c) = re(&ASSIGN).captures(&l.text) {
                let mut what = self.origins(&c[4], l.func);
                if let Some(o) = c.get(3).and_then(|t| of_class(t.as_str())) {
                    what.insert(o.into());
                }
                let member = c.get(1).is_none() && self.names.contains_key(&(l.func, c[2].into()));
                let local = c.get(1).is_some() || member;
                self.learn(if local { l.func } else { None }, &c[2], what);
            }
            if let (Some(value), Some(f)) = (l.text.strip_prefix("return "), l.func) {
                let what = self.origins(value, Some(f));
                self.returns.entry(f).or_default().extend(what);
            }
            if let Some(c) = re(&ON).captures(&l.text) {
                let what = match &c[1] {
                    "match_started" | "match_ended" => "game",
                    "soldier_spawned" => "soldier",
                    "vehicle_spawned" => "vehicle",
                    "squad_spawned" => "squad",
                    _ => continue,
                };
                let what: Origins = [what.to_string()].into();
                if let Some(name) = c.get(2) {
                    self.learn(l.func, name.as_str(), what);
                } else if let Some(i) = c.get(3).and_then(|n| self.func(n.as_str())) {
                    if let Some((name, _)) = file.funcs[i].params.first() {
                        self.learn(Some(i), name, what);
                    }
                }
            }
            for &(i, end) in &l.names {
                let after = &l.text[end..];
                if !after.starts_with('(') {
                    continue;
                }
                let args = split_top(until_closed(&after[1..]), ',');
                for (arg, (name, _)) in args.iter().zip(&file.funcs[i].params) {
                    let what = self.origins(arg, l.func);
                    self.learn(Some(i), name, what);
                }
            }
        }
    }

    fn func(&self, name: &str) -> Option<usize> {
        self.file.funcs.iter().position(|f| f.name == name)
    }

    /// What an expression stands for in the game, or nothing if that can't be told.
    fn origins(&self, text: &str, scope: Option<usize>) -> Origins {
        // Each step calls this again.
        let steps = self.steps.get();
        if steps >= MAX_STEPS {
            return Origins::new();
        }
        self.steps.set(steps + 1);
        let found = self.step(text, scope);
        self.steps.set(steps);
        found
    }

    fn step(&self, text: &str, scope: Option<usize>) -> Origins {
        let mut t = text.trim().trim_end_matches([':', ';']).trim();
        if let Some((value, other)) = t.split_once(" else ") {
            let value = value.split(" if ").next().unwrap_or(value);
            let mut both = self.origins(value, scope);
            both.extend(self.origins(other, scope));
            return both;
        }
        if let Some((value, _)) = t.rsplit_once(" as ") {
            t = value.trim();
        }
        while t.starts_with('(') && until_closed(&t[1..]).len() + 2 == t.len() {
            t = &t[1..t.len() - 1];
            if let Some((value, _)) = t.rsplit_once(" as ") {
                t = value.trim();
            }
        }
        if let Some(c) = re(&RES).captures(t) {
            return [c[1].to_string()].into();
        }
        let ends = [
            ("get_game()", "game"),
            ("get_soldiers()", "game.soldiers"),
            ("get_vehicles()", "game.vehicles"),
            ("get_squads()", "game.squads"),
        ];
        if let Some((_, what)) = ends.iter().find(|(end, _)| t.ends_with(end)) {
            return [what.to_string()].into();
        }
        if let Some(c) = re(&GET_PROP).captures(t) {
            return self.member(&c[1], &c[2], scope);
        }
        if let Some(c) = re(&GET).captures(t) {
            return self.member(&c[1], &c[2], scope);
        }
        if let Some(c) = re(&NODE).captures(t) {
            if let Some(path) = node_path(&c[1]) {
                return [path].into();
            }
            let before = t.split(".get_node").next().unwrap_or_default();
            if c[1].contains("..") || before == t {
                return Origins::new();
            }
            let steps = c[1].split('/').map(snake).collect::<Vec<_>>().join(".");
            let owner = self.origins(before, scope);
            return owner.iter().map(|o| format!("{o}.{steps}")).collect();
        }
        for call in ["load_script(", "_load_module("] {
            if let Some((_, rest)) = t.split_once(call) {
                let name = until_closed(rest).trim().trim_matches('"');
                if name.ends_with(".gd") {
                    return [format!("file:{name}")].into();
                }
            }
        }
        if let Some(name) = t.strip_suffix(')').and_then(|s| s.split('(').next()) {
            if let Some(i) = self.func(name) {
                return self.returns.get(&i).cloned().unwrap_or_default();
            }
            return Origins::new();
        }
        if let Some((owner, name)) = t.rsplit_once('.') {
            if name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                return self.member(owner, name, scope);
            }
            return Origins::new();
        }
        let local = self.names.get(&(scope, t.to_string()));
        let known = local.or_else(|| self.names.get(&(None, t.to_string())));
        known.cloned().unwrap_or_default()
    }

    fn member(&self, owner: &str, name: &str, scope: Option<usize>) -> Origins {
        let owners = self.origins(owner, scope);
        let owners = owners.iter().filter(|o| !o.starts_with("file:"));
        owners.map(|o| format!("{o}.{name}")).collect()
    }

    /// When each function runs, following calls from the places the game starts them.
    fn reached(&self) -> Vec<Option<When>> {
        const ALWAYS: [&str; 2] = ["_process", "_physics_process"];
        const ONCE: [&str; 5] = ["_mod_init", "_mod_ready", "_ready", "_enter_tree", "setup"];
        let mut calls: BTreeMap<usize, Vec<(usize, bool)>> = BTreeMap::new();
        let mut asked = Vec::new();
        for l in &self.file.lines {
            let by_hand = [
                "register_hotkey",
                "register_quick_button",
                "register_setting",
                "pressed.connect",
                "toggled.connect",
                "\"callback\"",
                "_add_action_btn",
            ];
            let by_hand = l.asked || by_hand.iter().any(|w| l.text.contains(w));
            for &(to, _) in &l.names {
                match l.func {
                    Some(from) if from == to => {}
                    Some(from) => calls.entry(from).or_default().push((to, by_hand)),
                    None => asked.push(to),
                }
            }
        }
        let mut when: Vec<Option<When>> = vec![None; self.file.funcs.len()];
        let mut todo = Vec::new();
        for (i, f) in self.file.funcs.iter().enumerate() {
            let name = f.name.as_str();
            let start = if ALWAYS.contains(&name) || name == "tick" || name.starts_with("tick_") {
                When::Always
            } else if ONCE.contains(&name) || name.starts_with("on_") || name.starts_with("_on_") {
                When::Once
            } else if !name.starts_with('_')
                || name.starts_with("_input")
                || name.starts_with("_unhandled")
            {
                // Nothing in this file shows when it is used, so assume the mildest.
                When::Asked
            } else {
                continue;
            };
            todo.push((i, start));
        }
        todo.extend(asked.into_iter().map(|i| (i, When::Asked)));
        while let Some((i, w)) = todo.pop() {
            // Putting things back when a mod is switched off isn't a change of its own.
            let name = &self.file.funcs[i].name;
            if when[i] >= Some(w) || name.contains("unload") || name.contains("restore") {
                continue;
            }
            when[i] = Some(w);
            for &(to, by_hand) in calls.get(&i).into_iter().flatten() {
                todo.push((to, if by_hand { When::Asked } else { w }));
            }
        }
        when
    }

    /// The settings that have to be on for a condition to hold.
    fn wanted(&self, condition: &str) -> Needs {
        let mut out = Needs::new();
        for part in split_words(condition, " and ") {
            let mut group = BTreeSet::new();
            // `if a or b` only tells something when every side is a setting.
            let sides = split_words(unwrapped(part), " or ");
            let known = sides.iter().all(|side| {
                let side = side.trim();
                let found = (!is_off_check(side)).then(|| self.setting_in(side));
                found.flatten().map(|s| group.insert(s)).is_some()
            });
            if known {
                out.insert(group);
            }
            if sides.len() == 1 {
                out.extend(self.life(part).map(|l| [l.to_string()].into()));
            }
        }
        out
    }

    /// Whether a condition asks for a dead unit or a living one.
    fn life(&self, part: &str) -> Option<&'static str> {
        let part = unwrapped(part);
        let (part, not) = match part.strip_prefix("not ") {
            Some(rest) => (rest.trim(), true),
            None => (part, false),
        };
        let asks = re(&IS_DEAD).is_match(part) || self.dead.contains(part);
        asks.then_some(if not { ALIVE } else { DEAD })
    }

    /// The settings that have to be on for `if ...: return` not to stop here.
    fn required(&self, condition: &str) -> Needs {
        let mut out = Needs::new();
        if split_words(condition, " and ").len() > 1 {
            return out;
        }
        for part in split_words(condition, " or ") {
            if let Some(rest) = part.trim().strip_prefix("not ") {
                out.extend(self.setting_in(rest).map(|s| [s].into()));
            }
        }
        out
    }

    /// True if a condition can't hold in this copy of the mod, as with developer tools.
    fn never(&self, condition: &str) -> bool {
        split_words(unwrapped(condition), " or ")
            .iter()
            .all(|side| {
                let side = side.trim();
                if let Some(c) = re(&HAS_FILE).captures(side) {
                    return !(self.exists)(&c[1]);
                }
                let (name, off) = match side.strip_prefix("not ") {
                    Some(name) => (name.trim(), "true"),
                    None => (side, "false"),
                };
                let shouted = name.chars().all(|c| c.is_uppercase() || c == '_');
                shouted && self.constants.get(name).is_some_and(|v| v == off)
            })
    }

    fn setting_in(&self, part: &str) -> Option<String> {
        if let Some(c) = re(&GET_SETTING).captures(part) {
            return Some(c[1].to_string());
        }
        // `if speed != 1.0` depends on the setting as much as `if speed_on` does.
        let words = re(&WORD).find_iter(part).map(|w| w.as_str());
        let mut known = words.filter_map(|w| match self.settings.get(w) {
            Some(key) => Some(key.clone()),
            None if self.keys.contains(w) => Some(w.into()),
            None if self.toggles.contains(w) => Some(format!("{TOGGLE}{w}")),
            None => None,
        });
        known.next()
    }

    /// Variables that start out off and that only the person's own clicks change. Some mods
    /// have a menu of their own whose switches are kept nowhere else.
    fn find_toggles(&mut self, when: &[Option<When>]) {
        let mut found: BTreeMap<String, bool> = BTreeMap::new();
        for l in &self.file.lines {
            let Some(c) = re(&ASSIGN).captures(&l.text) else {
                continue;
            };
            let value = c[4].trim();
            match l.func {
                None => {
                    let off = matches!(value, "false" | "0" | "0.0" | "1.0" | "-1" | "-1.0");
                    found.insert(c[2].into(), off && c.get(1).is_some());
                }
                Some(f) if c.get(1).is_none() => {
                    let by_hand = l.asked || when[f].is_none_or(|w| w == When::Asked);
                    if let Some(ok) = found.get_mut(&c[2]) {
                        *ok &= by_hand;
                    }
                }
                _ => {}
            }
        }
        // One that nothing ever changes is not a switch.
        let used = |name: &String| {
            let mut lines = self.file.lines.iter().filter(|l| l.func.is_some());
            lines.any(|l| {
                re(&ASSIGN)
                    .captures(&l.text)
                    .is_some_and(|c| c[2] == **name)
            })
        };
        let found = found.into_iter().filter(|(name, ok)| *ok && used(name));
        self.toggles = found.map(|(name, _)| name).collect();
    }

    /// The settings each line depends on, not counting where its function is called from.
    fn guards(&self) -> Vec<Needs> {
        let mut out = Vec::new();
        let mut open: Vec<(usize, Needs)> = Vec::new();
        let mut stops: BTreeMap<usize, Needs> = BTreeMap::new();
        let mut last_if: HashMap<usize, &str> = HashMap::new();
        let lines = &self.file.lines;
        for (i, l) in lines.iter().enumerate() {
            open.retain(|(at, _)| *at < l.indent);
            let mut here: Needs = open.iter().flat_map(|o| o.1.clone()).collect();
            here.extend(
                l.func
                    .and_then(|f| stops.get(&f))
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
            let t = l.text.as_str();
            if let Some(rest) = t.strip_prefix("if ").or(t.strip_prefix("elif ")) {
                let (condition, _) = condition(rest);
                let next = lines.get(i + 1).map_or("", |n| n.text.as_str());
                let ends = next == "return" || next.starts_with("return ") || next == "continue";
                if ends && split_words(condition, " and ").len() == 1 {
                    // What follows in this block is only for the units that got past this.
                    let mut sides = split_words(condition, " or ").into_iter();
                    let life = sides.find_map(|side| self.life(side));
                    if let Some(at) = life.and(l.indent.checked_sub(1)) {
                        let left = if life == Some(DEAD) { ALIVE } else { DEAD };
                        open.push((at, [[left.to_string()].into()].into()));
                    }
                }
                if next == "return" || next.starts_with("return ") {
                    // Only a check at the top level of a function covers all that follows.
                    if let Some(f) = l.func.filter(|f| self.first_indent(*f) == Some(l.indent)) {
                        stops.entry(f).or_default().extend(self.required(condition));
                    }
                }
                let mut wanted = self.wanted(condition);
                if t.starts_with("if ") && self.never(condition) {
                    wanted.insert([NEVER.to_string()].into());
                }
                open.push((l.indent, wanted));
                last_if.insert(l.indent, condition);
            } else if t.starts_with("else") {
                let before = last_if.get(&l.indent).filter(|c| is_off_check(c));
                let setting = before.and_then(|c| self.setting_in(c));
                open.push((l.indent, setting.map(|s| [s].into()).into_iter().collect()));
            } else if let Some(c) = re(&CASE).captures(t) {
                // `match key:` with a setting's name as one of the cases.
                if self.keys.contains(&c[1]) {
                    open.push((l.indent, [[c[1].to_string()].into()].into()));
                }
            }
            out.push(here);
        }
        out
    }

    fn first_indent(&self, func: usize) -> Option<usize> {
        let name = &self.file.funcs[func].name;
        let mut body = self.file.lines.iter().filter(|l| l.func == Some(func));
        body.find(|l| !l.text.contains(&format!("func {name}")))
            .map(|l| l.indent)
    }

    /// What each line depends on, wherever its function is called from. True if one of the
    /// mod's own menu switches has to be on as well.
    fn needs(&self, when: &[Option<When>]) -> Vec<(Needs, bool)> {
        let guards = self.guards();
        let mut func: Vec<Option<Needs>> = vec![None; self.file.funcs.len()];
        for _ in 0..6 {
            let mut next: Vec<Option<Needs>> = vec![None; func.len()];
            for (l, guard) in self.file.lines.iter().zip(&guards) {
                for to in l.names.iter().map(|n| n.0).filter(|to| Some(*to) != l.func) {
                    // A click on a button doesn't count when the game also gets there itself.
                    let from = l.func.and_then(|f| when[f]);
                    if (l.asked || from < when[to]) && when[to] > Some(When::Asked) {
                        continue;
                    }
                    let mut here = guard.clone();
                    here.extend(l.func.and_then(|f| func[f].clone()).into_iter().flatten());
                    next[to] = Some(match next[to].take() {
                        Some(before) => either(&before, &here),
                        None => here,
                    });
                }
            }
            if next == func {
                break;
            }
            func = next;
        }
        let with_func = |(l, mut guard): (&Line, Needs)| {
            guard.extend(l.func.and_then(|f| func[f].clone()).into_iter().flatten());
            let own = |g: &BTreeSet<String>| g.iter().all(|k| k.starts_with(TOGGLE));
            let by_hand = guard.iter().any(own);
            guard.retain(|g| !g.iter().any(|k| k.starts_with(TOGGLE)));
            (guard, by_hand)
        };
        self.file.lines.iter().zip(guards).map(with_func).collect()
    }

    fn collect(&self, when: &[Option<When>], needs: &[(Needs, bool)], out: &mut Vec<Touch>) {
        for (l, needs) in self.file.lines.iter().zip(needs) {
            let Some(mut when) = l.func.and_then(|f| when[f]) else {
                continue;
            };
            let (needs, by_hand) = needs;
            let has = |what: &str| needs.iter().any(|g| g.contains(what));
            if has(NEVER) {
                continue;
            }
            let dead = match (has(DEAD), has(ALIVE)) {
                (true, false) => Some(true),
                (false, true) => Some(false),
                _ => None,
            };
            let mut needs = needs.clone();
            needs.retain(|g| !g.iter().any(|k| k.starts_with('!')));
            if l.asked || *by_hand {
                when = When::Asked;
            }
            let mut add = |targets: Vec<String>, act: Act, value: &str| {
                for target in targets {
                    out.push(Touch {
                        target: target.clone(),
                        act: act.clone(),
                        when,
                        relative: self.relative(&target, value, l.func),
                        needs: needs.clone(),
                        dead,
                        file: self.file.name.clone(),
                        line: l.no,
                    });
                }
            };
            let named = |owner: &str, name: &str| -> Vec<String> {
                let known = self.member(owner, name, l.func);
                known
                    .into_iter()
                    .filter(|t| !t.starts_with("file:"))
                    .collect()
            };
            for (pattern, shader) in [(&SETTER, false), (&SHADER, true)] {
                for c in re(pattern).captures_iter(&l.text) {
                    let rest = &l.text[c.get(0).map_or(0, |m| m.end())..];
                    let name = if shader {
                        format!("shader:{}", &c[2])
                    } else {
                        c[2].into()
                    };
                    let value = until_closed(rest);
                    add(named(&c[1], &name), Act::Set(self.plain(value)), value);
                }
            }
            for c in re(&SET_PROP).captures_iter(&l.text) {
                let rest = &l.text[c.get(0).map_or(0, |m| m.end())..];
                let scaled = c[0]
                    .contains("scale_prop")
                    .then(|| format!("\"{}\"", &c[2]));
                let value = scaled.as_deref().unwrap_or(until_closed(rest));
                add(named(&c[1], &c[2]), Act::Set(self.plain(value)), value);
            }
            for c in re(&SET_GAME).captures_iter(&l.text) {
                let rest = &l.text[c.get(0).map_or(0, |m| m.end())..];
                let value = until_closed(rest);
                add(
                    vec![format!("game.{}", &c[1])],
                    Act::Set(self.plain(value)),
                    value,
                );
            }
            for c in re(&ENGINE).captures_iter(&l.text) {
                add(vec![c[1].to_string()], Act::Set(self.plain(&c[2])), &c[2]);
            }
            if let Some(c) = re(&MEMBER).captures(&l.text) {
                add(named(&c[1], &c[2]), Act::Set(self.plain(&c[3])), &c[3]);
            }
            for c in re(&SWAP).captures_iter(&l.text) {
                let (base, methods) = self.swapped_in(&c[2], l.func);
                let mut targets: Vec<String> = self.origins(&c[1], l.func).into_iter().collect();
                targets.extend(base);
                add(targets, Act::Swap(methods), "");
            }
            for c in re(&HOTKEY).captures_iter(&l.text) {
                if let Some(key) = self.key(&c[2]) {
                    let hotkey = Hotkey {
                        action: c[1].into(),
                        label: c.get(3).map_or("", |m| m.as_str()).into(),
                        fixed: c[2].starts_with("KEY_"),
                    };
                    add(vec![format!("key {key}")], Act::Key(Some(hotkey)), "");
                }
            }
            if let Some(c) = re(&KEY_CHECK).captures(&l.text) {
                for k in re(&KEY_NAME).captures_iter(&c[1]) {
                    add(vec![format!("key {}", &k[1])], Act::Key(None), "");
                }
            }
        }
    }

    /// True if the value comes from what was there before, directly or through a variable.
    fn relative(&self, target: &str, value: &str, scope: Option<usize>) -> bool {
        let name = target.rsplit('.').next().unwrap_or(target);
        let old = [format!("\"{name}\""), format!(".{name}")];
        let mut words: BTreeSet<&str> = re(&WORD).find_iter(value).map(|w| w.as_str()).collect();
        if old.iter().any(|o| value.contains(o.as_str())) {
            return true;
        }
        for _ in 0..3 {
            for l in self.file.lines.iter().filter(|l| l.func == scope) {
                let Some(c) = re(&ASSIGN).captures(&l.text) else {
                    continue;
                };
                let from = c.get(4).map_or("", |m| m.as_str());
                if !c.get(2).is_some_and(|n| words.contains(n.as_str())) {
                    continue;
                }
                if old.iter().any(|o| from.contains(o.as_str())) {
                    return true;
                }
                words.extend(re(&WORD).find_iter(from).map(|w| w.as_str()));
            }
        }
        false
    }

    /// The value, if it is a plain one.
    fn plain(&self, text: &str) -> Option<String> {
        let t = text.trim().trim_end_matches(',').trim();
        let plain = re(&NUMBER).is_match(t) || matches!(t, "true" | "false" | "null");
        plain.then(|| t.trim_end_matches(".0").to_string())
    }

    fn key(&self, text: &str) -> Option<String> {
        let name = text.strip_prefix("KEY_");
        let name = name.or_else(|| self.constants.get(text)?.strip_prefix("KEY_"))?;
        Some(name.to_string())
    }

    /// The game script that a mod's own one is built on, and the methods it replaces.
    fn swapped_in(
        &self,
        name: &str,
        scope: Option<usize>,
    ) -> (Option<String>, Vec<(String, bool)>) {
        let files = self.origins(name, scope);
        let files = files.iter().filter_map(|o| o.strip_prefix("file:"));
        for f in files {
            if let Some(found) = self.all.iter().find(|a| a.name == f) {
                return script_of(&source(found));
            }
        }
        // Built from text in the same function, or in the one that made it.
        let here = |s: &Option<usize>| s.is_some() && *s == scope;
        let blocks = self.file.blocks.iter().filter(|(s, _)| here(s));
        for (_, text) in blocks {
            if text.contains("extends") {
                return script_of(text);
            }
        }
        (None, vec![])
    }
}

/// Every key a script mentions, whatever for.
pub fn keys_named(text: &str) -> impl Iterator<Item = String> + '_ {
    re(&ANY_KEY).captures_iter(text).map(|c| c[1].to_string())
}

/// True for the keys that `touches` finds wherever a mod listens for them.
pub fn is_followed(target: &str) -> bool {
    let number = target.strip_prefix("key F");
    number.is_some_and(|n| n.parse::<u8>().is_ok())
}

fn source(file: &File) -> String {
    let lines = file.lines.iter();
    let lines = lines.map(|l| format!("{}{}", "\t".repeat(l.indent), l.text));
    lines.collect::<Vec<_>>().join("\n")
}

/// Reads a script a mod puts on a game object: what it is built on, and what it replaces.
pub fn script_of(text: &str) -> (Option<String>, Vec<(String, bool)>) {
    let base = re(&EXTENDS).captures(text).and_then(|c| {
        let name = c.get(1).or(c.get(2))?.as_str();
        (!name.contains('%')).then(|| name.to_string())
    });
    let mut methods: Vec<(String, bool)> = Vec::new();
    for line in text.lines() {
        if let Some(c) = re(&FUNC).captures(line).filter(|c| c[1].is_empty()) {
            methods.push((c[2].to_string(), false));
        } else if let Some(last) = methods.last_mut() {
            let named = format!("super.{}(", last.0);
            last.1 |= line.contains(&named) || line.contains("super(");
        }
    }
    (base, methods)
}

/// `rest` is what follows `if`. Gives the condition and anything after its colon.
fn condition(rest: &str) -> (&str, &str) {
    let condition = split_top(rest, ':')[0];
    let body = rest.get(condition.len() + 1..).unwrap_or_default();
    (condition.trim(), body.trim())
}

/// What is needed either way, when something can be reached in two ways.
fn either(a: &Needs, b: &Needs) -> Needs {
    let pairs = a.iter().flat_map(|x| b.iter().map(move |y| (x, y)));
    let wider = pairs.filter_map(|(x, y)| match () {
        _ if x.is_subset(y) => Some(y.clone()),
        _ if y.is_subset(x) => Some(x.clone()),
        _ => None,
    });
    wider.collect()
}

/// `not x` and `x <= 0` ask whether something is off.
fn is_off_check(condition: &str) -> bool {
    let c = condition.trim();
    c.starts_with("not ") || [" <= ", " < ", " == 0"].iter().any(|w| c.contains(w))
}

fn unwrapped(text: &str) -> &str {
    let t = text.trim();
    match t.strip_prefix('(') {
        Some(inner) if until_closed(inner).len() + 2 == t.len() => until_closed(inner),
        _ => t,
    }
}

/// Splits at a word that isn't inside brackets.
fn split_words<'t>(text: &'t str, word: &str) -> Vec<&'t str> {
    let (mut out, mut from) = (Vec::new(), 0);
    for (at, _) in text.match_indices(word) {
        let open = |c| text[from..at].matches(c).count();
        if open('(') == open(')') && open('[') == open(']') {
            out.push(&text[from..at]);
            from = at + word.len();
        }
    }
    out.push(&text[from..]);
    out
}
