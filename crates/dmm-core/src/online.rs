//! Finds out whether a mod asks if the match is online, which is how mods hold back there.
//!
//! DefiladeSE (1.1.3 and 1.2.1) answers that with `is_online_mp()` and knows no label for it in
//! `mod.json`. Some mods look at the game's network state themselves instead. A script can hold
//! back all of a mod or one small part, and this doesn't tell which. What can't be read or
//! followed is named, never guessed at.
//!
//! This only reads. The answer belongs to the contents of the files, not to a version number, so
//! it is worked out again whenever they change.

use crate::{
    check::{self, Contents},
    game::Game,
    mods::{self, Mod},
    notes,
};
use regex::Regex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

const MAX_FILES: usize = 50_000;
/// Far more than real mods have. The rest would only fill the window.
const MAX_USES: usize = 1000;
/// A script with more functions than this isn't followed from one to the next.
const MAX_FUNCS: usize = 5000;
/// How many functions may pass an answer on to each other. Real ones have two or three.
const MAX_PASSED: usize = 50;
const QUESTION: &str = "is_online_mp";
/// What of `mod.json` decides what is loaded.
const LOADED: [&str; 5] = ["id", "entry", "packs", "patches", "depends"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Record {
    /// Of everything in the mod that can run and what `mod.json` loads. Stays the same when a
    /// mod only saves its own data.
    pub print: String,
    pub answer: Answer,
    /// Whether the places could be changed to ask somebody else.
    pub swap: Swap,
    pub uses: Vec<Use>,
    /// Files that can hold code nobody can look at.
    pub unread: Vec<Unread>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Asks,
    NotFound,
    /// Nothing was found, but something couldn't be read or followed.
    CantTell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Swap {
    All,
    /// The mod may still hold back somewhere else.
    Some,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Use {
    pub file: String,
    pub line: usize,
    pub form: Form,
    /// The question exactly as it is in the file, if it is a single call.
    pub code: String,
    /// The byte in the file at which `code` starts.
    pub at: usize,
    pub swap: bool,
    pub moment: Moment,
    /// The variable of the script that keeps the answer for later.
    pub kept: Option<String>,
    /// Not reached once DefiladeSE has said that the match isn't online.
    pub covered: bool,
    /// In a text that the mod may turn into a script.
    pub in_text: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// `api.is_online_mp()`
    Call,
    /// The same with the name as a text, such as `api.call("is_online_mp")`.
    ByName,
    /// Looks at the network state of the game or of Godot itself.
    Network,
    /// Calls a function of the mod that passes the answer on.
    Own,
    /// The name is there, but it isn't clear what for.
    Unclear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Moment {
    /// Only as the mod loads, when nobody is in a match yet.
    Start,
    Running,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unread {
    pub file: String,
    pub why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Packed,
    Program,
    TooLarge,
    Unreadable,
}

/// What is known about every installed mod. Reads a mod only if one of its files is new, gone or
/// has another size or date since the last time, and each of them once after the app starts.
pub fn all(game: &Game) -> Vec<(Mod, Arc<Record>)> {
    // Only in memory, because mods can change files.
    static KNOWN: Mutex<BTreeMap<PathBuf, (Stamp, Arc<Record>)>> = Mutex::new(BTreeMap::new());
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    known.retain(|dir, _| dir.exists());
    let look = |m: Mod| {
        let dir = mods::path_of(game, &m);
        // Taken first, so a change while the files are being read counts next time.
        let stamp = Stamp::of(&dir);
        let old = known
            .get(&dir)
            .filter(|(s, _)| stamp.settled && *s == stamp);
        let record = match old {
            Some((_, record)) => record.clone(),
            None => Arc::new(self::look(&dir)),
        };
        known.insert(dir, (stamp, record.clone()));
        (m, record)
    };
    mods::list(game).into_iter().map(look).collect()
}

/// Reads the mod in this folder, whatever is known about it.
pub fn look(dir: &Path) -> Record {
    let mut unread = Vec::new();
    let mut add = |file: String, why| unread.push(Unread { file, why });
    let mut hash = Sha256::new();
    let mut part = |name: &str, bytes: &[u8]| {
        for x in [name.as_bytes(), bytes] {
            hash.update((x.len() as u64).to_le_bytes());
            hash.update(x);
        }
    };

    let (mut entry, mut patches) = (dir.join("main.gd"), None);
    match mods::read_json(&dir.join("mod.json")) {
        Ok(json) => {
            for key in LOADED {
                part(key, json[key].to_string().as_bytes());
            }
            entry = dir.join(json["entry"].as_str().unwrap_or("main.gd"));
            patches = json["patches"].as_str().map(|p| dir.join(p));
            let packs = json["packs"].as_array().into_iter().flatten();
            let mut paths = packs.chain([&json["entry"], &json["patches"]]);
            if paths.any(|p| p.as_str().is_some_and(check::leaves_the_mod)) {
                add("mod.json".into(), Why::Unreadable);
            }
        }
        // The loader may still understand it, and then nobody knows what it starts.
        Err(_) => add("mod.json".into(), Why::Unreadable),
    }

    let mut scripts = Vec::new();
    let (files, complete) = walk(dir);
    if !complete {
        add("more files than can be checked".into(), Why::Unreadable);
    }
    for path in files {
        let name = check::shown(dir, &path);
        // A link can point anywhere.
        let plain = fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
        if plain
            && (is_from_a_mac(&path)
                || is_from_git(&name, &path)
                || path.parent() == Some(dir) && notes::is_ours(&name, &path))
        {
            continue;
        }
        let Some(contents) = plain
            .then(|| check::contents(&path, path == entry).ok())
            .flatten()
        else {
            part(&name, b"unreadable");
            add(name, Why::Unreadable);
            continue;
        };
        let why = match contents {
            Contents::Script(bytes) => {
                part(&name, &without_returns(&bytes));
                scripts.push((name, bytes));
                continue;
            }
            Contents::Harmless if patches.as_ref() != Some(&path) => continue,
            Contents::Harmless => None,
            Contents::Program => Some(Why::Program),
            Contents::Packed => Some(Why::Packed),
            Contents::TooLarge => Some(Why::TooLarge),
        };
        let whole = whole(&path);
        part(&name, whole.as_deref().unwrap_or(b"unreadable"));
        if let Some(why) = why.or(whole.is_err().then_some(Why::Unreadable)) {
            add(name, why);
        }
    }

    let main = check::shown(dir, &entry);
    let (uses, all_uses) = uses(&scripts, &main);
    if !all_uses {
        unread.push(Unread {
            file: "more places than can be looked at".into(),
            why: Why::TooLarge,
        });
    }
    let asks = |u: &&Use| !matches!(u.form, Form::Own | Form::Unclear);
    let counts = || uses.iter().filter(|u| u.form != Form::Own && !u.covered);
    Record {
        print: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
        answer: if uses.iter().any(|u| asks(&u)) {
            Answer::Asks
        } else if unread.is_empty() && uses.is_empty() {
            Answer::NotFound
        } else {
            Answer::CantTell
        },
        swap: if !counts().any(|u| u.swap) {
            Swap::None
        } else if unread.is_empty() && counts().all(|u| u.swap) {
            Swap::All
        } else {
            Swap::Some
        },
        uses,
        unread,
    }
}

/// What a Mac leaves behind in folders, such as `._main.gd` on a USB stick. Known by how it starts and
/// not only by its name, because a script can be called anything. Godot can't run one that starts so.
fn is_from_a_mac(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let start: &[u8] = match &*name {
        ".DS_Store" => b"\0\0\0\x01Bud1",
        _ if name.starts_with("._") => b"\0\x05\x16\x07",
        _ => return false,
    };
    let mut found = vec![0; start.len()];
    fs::File::open(path).is_ok_and(|mut f| f.read_exact(&mut found).is_ok()) && found == start
}

/// The examples that git puts into every clone. One that holds something Godot could run counts.
fn is_from_git(name: &str, path: &Path) -> bool {
    name.starts_with(".git/hooks/")
        && name.ends_with(".sample")
        && fs::File::open(path).is_ok_and(|mut f| check::holds_code(&mut f).is_ok_and(|c| !c))
}

/// The fingerprint of a script, whether its lines end as on Windows or as everywhere else. The same
/// mod comes with either, from Nexus Mods and from GitHub, and Godot reads both alike.
fn without_returns(script: &[u8]) -> Vec<u8> {
    let mut hash = Sha256::new();
    for line in script.split_inclusive(|b| *b == b'\n') {
        match line.strip_suffix(b"\r\n") {
            Some(line) => {
                hash.update(line);
                hash.update(b"\n");
            }
            None => hash.update(line),
        }
    }
    hash.finalize().to_vec()
}

/// The fingerprint of a file of any size.
fn whole(path: &Path) -> std::io::Result<Vec<u8>> {
    let (mut file, mut hash) = (fs::File::open(path)?, Sha256::new());
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hash.finalize().to_vec()),
            n => hash.update(&buffer[..n]),
        }
    }
}

/// Everything in a folder that isn't a folder, in the same order on every computer, and whether
/// that is all of it.
fn walk(dir: &Path) -> (Vec<PathBuf>, bool) {
    let (mut found, mut dirs) = (Vec::new(), vec![dir.to_path_buf()]);
    let mut complete = true;
    while let Some(at) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&at) else {
            // Counts as a file that can't be read.
            found.push(at);
            continue;
        };
        for e in entries.flatten() {
            if found.len() + dirs.len() >= MAX_FILES {
                complete = false;
                break;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push(e.path()),
                _ => found.push(e.path()),
            }
        }
    }
    found.sort_by_cached_key(|p| check::shown(dir, p));
    (found, complete)
}

/// How the files look from outside, to notice a change without reading them.
#[derive(PartialEq)]
struct Stamp {
    files: Vec<(PathBuf, u64, Option<SystemTime>, Option<SystemTime>)>,
    /// Nothing was written just now. Another write could get the same date.
    settled: bool,
}

impl Stamp {
    fn of(dir: &Path) -> Stamp {
        let now = SystemTime::now();
        let mut settled = true;
        let files = walk(dir).0.into_iter().map(|path| {
            let about = fs::symlink_metadata(&path).ok();
            let changed = about.as_ref().and_then(|m| m.modified().ok());
            let made = about.as_ref().and_then(|m| m.created().ok());
            let since = changed.map(|t| match now.duration_since(t) {
                Ok(past) => past,
                Err(future) => future.duration(),
            });
            settled &= since.is_none_or(|s| s > Duration::from_secs(3));
            (path, about.map_or(0, |m| m.len()), changed, made)
        });
        let files = files.collect();
        Stamp { files, settled }
    }
}

macro_rules! regexes {
    ($($name:ident = $text:expr;)*) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).expect("tested"));)*
    };
}

regexes! {
    FUNC = r"(?m)^([ \t]*)(?:static[ \t]+)?func[ \t]+(\w+)[ \t]*\(\s*(\w*)";
    WORD = r"\b[A-Za-z_]\w*";
    ASKED = r"\bis_online_mp\b";
    // `api.call(` and the like, up to what is called.
    BY_NAME = r"\.\s*(?:call|callv|call_deferred|get)\s*\(\s*";
    NO_ARGUMENTS = r"^\s*(?:,\s*\[\s*\]\s*)?\)";
    ASSIGN = r"^\s*(?:@\w+\s+)?(?:static\s+)?(var\s+|const\s+)?(?:self\s*\.\s*)?(\w+)\s*(?::\s*\w*\s*)?=\s*([^=].*)$";
    // Names of the game and of Godot that tell who plays with whom.
    NETWORK = r"\b(?:multiplayer_peer|has_multiplayer_peer|_net_role|_in_net_match|owner_joining|(?:is_client|has_live_clients|puppet)\s*\(|Net\s*\.\s*(?:role|is_host|is_client)|multiplayer\s*\.\s*is_server)\b";
    NETWORK_NAME = r"^(?:multiplayer_peer|has_multiplayer_peer|_net_role|_in_net_match|owner_joining|is_client|has_live_clients|puppet|Net)$";
    // Written like code, not like a sentence for the player.
    CODE = r"\b(?:func|extends|return|if|var)\b[^\n]*(?:\\n|\n|:|\()";
}

/// A script with its comments and texts blanked out, so nothing in them is taken for code.
/// Every byte keeps its place.
struct Script<'a> {
    name: &'a str,
    text: &'a str,
    code: String,
    /// Where each text starts and ends, without its quotes.
    texts: Vec<(usize, usize)>,
    /// Where each line starts.
    lines: Vec<usize>,
    funcs: Vec<Func>,
    /// Names that stand for DefiladeSE.
    apis: BTreeSet<String>,
    /// The bytes aren't the text's, so places in it can't be trusted.
    broken: bool,
}

struct Func {
    name: String,
    start: usize,
    end: usize,
}

/// Every place that asks, and whether that is all of them.
fn uses(files: &[(String, Vec<u8>)], main: &str) -> (Vec<Use>, bool) {
    let texts: Vec<_> = files
        .iter()
        .map(|(n, b)| {
            (
                n,
                String::from_utf8_lossy(b),
                std::str::from_utf8(b).is_err(),
            )
        })
        .collect();
    let scripts: Vec<Script> = texts
        .iter()
        .map(|(n, t, broken)| Script::new(n, t, *broken))
        .collect();
    let has = |name: &str| {
        scripts
            .iter()
            .any(|s| s.funcs.iter().any(|f| f.name == name))
    };
    // Functions that answer the same as DefiladeSE, and all that pass on some answer.
    let (mut same, mut own) = (BTreeSet::new(), BTreeSet::new());
    if has(QUESTION) {
        own.insert(QUESTION.to_string());
    }
    let mut found: Vec<Vec<Use>> = scripts.iter().map(|s| s.questions(&has)).collect();
    let mut complete = true;
    let mut cut = |uses: &mut Vec<Use>| {
        complete &= uses.len() <= MAX_USES;
        uses.truncate(MAX_USES);
    };
    // Everything below looks through the whole script again for each of them.
    found.iter_mut().for_each(&mut cut);
    for _ in 0..MAX_PASSED {
        let before = (same.len(), own.len());
        for (s, uses) in scripts.iter().zip(&found) {
            s.passed_on(uses, &mut same, &mut own);
        }
        if before == (same.len(), own.len()) {
            break;
        }
    }
    let at_start = at_start(&scripts, main);
    let mut out = Vec::new();
    for (s, uses) in scripts.iter().zip(&mut found) {
        let swapped = uses.iter().filter(|u| u.swap).map(|u| (u.at, u.code.len()));
        let answers = s.calls_of(&same).map(|(_, at, code)| (at, code.len()));
        let answers: Vec<_> = answers.chain(swapped).collect();
        for u in uses.iter_mut().filter(|u| u.form == Form::Network) {
            u.covered = s.is_covered(u.at, &answers);
        }
        let known: BTreeSet<_> = uses.iter().map(|u| u.at).collect();
        let calls = s.calls_of(&own).filter(|(_, at, _)| !known.contains(at));
        uses.extend(calls.map(|(_, at, code)| s.found(Form::Own, at, code)));
        uses.sort_by_key(|u| u.at);
        cut(uses);
        for mut u in uses.drain(..) {
            u.moment = match s.func_at(u.at) {
                Some(f) if at_start.contains(&(s.name, f.name.as_str())) => {
                    match s.is_inside_another(f, u.at) {
                        false => Moment::Start,
                        true => Moment::Unknown,
                    }
                }
                Some(f) if f.name.trim_start_matches('_') == "init" => Moment::Unknown,
                Some(_) => Moment::Running,
                None if s.name == main && !u.in_text => Moment::Start,
                None => Moment::Unknown,
            };
            u.kept = s.kept(u.at).filter(|_| !u.in_text);
            out.push(u);
        }
    }
    cut(&mut out);
    (out, complete)
}

/// The functions that only run while the mod loads, by script.
fn at_start<'a>(scripts: &'a [Script], main: &str) -> BTreeSet<(&'a str, &'a str)> {
    const FIRST: [&str; 5] = ["_init", "_enter_tree", "_ready", "_mod_init", "_mod_ready"];
    let mut out = BTreeSet::new();
    let main = scripts.iter().find(|s| s.name == main);
    let Some(s) = main.filter(|s| s.funcs.len() <= MAX_FUNCS) else {
        return out;
    };
    for f in s.funcs.iter().filter(|f| FIRST.contains(&f.name.as_str())) {
        out.insert((s.name, f.name.as_str()));
    }
    loop {
        let before = out.len();
        for f in &s.funcs {
            // Named somewhere without being called: it is handed on, and runs whenever.
            let only_there = |s2: &Script| {
                let mut named = s2.words(&f.name).filter(|at| !s2.defines(*at));
                named.all(|at| {
                    let called = s2.code[at + f.name.len()..].trim_start().starts_with('(');
                    let from = s2.func_at(at);
                    called
                        && from.is_some_and(|f| {
                            let known = out.contains(&(s2.name, f.name.as_str()));
                            known && !s2.is_inside_another(f, at)
                        })
                })
            };
            let named = s.words(&f.name).any(|at| !s.defines(at));
            let as_text = |s2: &Script| {
                let mut all = s2.texts.iter();
                all.any(|(from, to)| s2.text[*from..*to].contains(&f.name))
            };
            if named && scripts.iter().all(|s2| only_there(s2) && !as_text(s2)) {
                out.insert((s.name, f.name.as_str()));
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

impl<'a> Script<'a> {
    fn new(name: &'a str, text: &'a str, broken: bool) -> Self {
        let (code, texts) = blank(text);
        let newlines = text.match_indices('\n').map(|(i, _)| i + 1);
        let mut s = Script {
            name,
            text,
            lines: std::iter::once(0).chain(newlines).collect(),
            funcs: Vec::new(),
            apis: BTreeSet::new(),
            code,
            texts,
            broken,
        };
        for c in FUNC.captures_iter(&s.code) {
            let start = c.get(0).map_or(0, |m| m.start());
            let first = s.line_of(start);
            let after = (first + 1..s.lines.len()).find(|n| {
                let line = s.line(*n);
                let text = line.trim_start();
                !text.is_empty()
                    && line.len() - text.len() <= c[1].len()
                    && !text.starts_with([')', ']', '}'])
            });
            s.funcs.push(Func {
                name: c[2].to_string(),
                start,
                end: after.map_or(s.code.len(), |n| s.lines[n]),
            });
            if matches!(&c[2], "_mod_init" | "_mod_ready") && !c[3].is_empty() {
                s.apis.insert(c[3].to_string());
            }
        }
        // Two rounds, for a name that is given to another one further up.
        for _ in 0..2 {
            for n in 0..s.lines.len() {
                let Some((name, value)) = ASSIGN
                    .captures(s.line(n))
                    .map(|c| (c[2].to_string(), c[3].trim().to_string()))
                else {
                    continue;
                };
                if value.ends_with("get_se()") || (is_chain(&value) && s.is_api(&value)) {
                    s.apis.insert(name);
                }
            }
        }
        s
    }

    fn line_of(&self, at: usize) -> usize {
        self.lines.partition_point(|start| *start <= at) - 1
    }

    fn line(&self, n: usize) -> &str {
        let end = self.lines.get(n + 1).map_or(self.code.len(), |e| e - 1);
        &self.code[self.lines[n]..end]
    }

    fn func_at(&self, at: usize) -> Option<&Func> {
        self.funcs.iter().rfind(|f| f.start <= at && at < f.end)
    }

    /// Whether a function without a name may start before this place. That runs whenever it is
    /// called, not together with the lines around it.
    fn is_inside_another(&self, func: &Func, at: usize) -> bool {
        let mut funcs = self.words("func");
        funcs.any(|f| func.start < f && f < at && self.line_of(f) > self.line_of(func.start))
    }

    fn words<'s>(&'s self, word: &'s str) -> impl Iterator<Item = usize> + 's {
        let whole = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        self.code
            .match_indices(word)
            .map(|(at, _)| at)
            .filter(move |at| {
                whole(self.code[..*at].chars().next_back())
                    && whole(self.code[at + word.len()..].chars().next())
            })
    }

    /// Whether the name here is that of a function being written.
    fn defines(&self, at: usize) -> bool {
        self.code[..at].trim_end().ends_with("func")
    }

    fn found(&self, form: Form, at: usize, code: &str) -> Use {
        Use {
            file: self.name.to_string(),
            line: self.line_of(at) + 1,
            form,
            code: code.to_string(),
            at,
            swap: false,
            moment: Moment::Unknown,
            kept: None,
            covered: false,
            in_text: false,
        }
    }

    /// Whether what is before a dot is DefiladeSE.
    fn is_api(&self, owner: &str) -> bool {
        let last = owner.rsplit('.').next().unwrap_or_default().trim();
        self.apis.contains(last)
            || last == "get_se()"
            || matches!(last.trim_start_matches('_'), "api" | "mod_api")
    }

    /// Where the thing in front of the dot at `dot` starts, such as `self._api` or `get_se()`.
    fn owner(&self, dot: usize) -> usize {
        let code = self.code.as_bytes();
        let (mut at, mut depth) = (dot, 0);
        while at > 0 {
            match code[at - 1] {
                b')' | b']' => depth += 1,
                b'(' | b'[' if depth == 0 => break,
                b'(' | b'[' => depth -= 1,
                _ if depth > 0 => {}
                c if c.is_ascii_alphanumeric() || b"_.$%".contains(&c) || c >= 0x80 => {}
                _ => break,
            }
            at -= 1;
        }
        at
    }

    /// Every place that asks, apart from calls of the mod's own functions.
    fn questions(&self, has: &dyn Fn(&str) -> bool) -> Vec<Use> {
        let mut out = Vec::new();
        let own = has(QUESTION);
        for m in ASKED.find_iter(&self.code) {
            if self.defines(m.start()) {
                continue;
            }
            let before = self.code[..m.start()].trim_end();
            let Some(dot) = before.strip_suffix('.').map(|b| b.trim_end().len()) else {
                // Its own function, or a variable that is called the same.
                continue;
            };
            let start = self.owner(dot);
            let is_api = self.is_api(&self.code[start..dot]);
            if own && !is_api {
                continue;
            }
            let rest = &self.code[m.end()..];
            let inside = rest.trim_start().strip_prefix('(');
            let closed = inside.and_then(|r| r.trim_start().strip_prefix(')'));
            let mut u = match closed {
                Some(after) => {
                    let end = self.code.len() - after.len();
                    self.found(Form::Call, start, &self.text[start..end])
                }
                None => self.found(Form::ByName, start, &self.text[start..m.end()]),
            };
            u.swap = is_api && closed.is_some() && !self.broken;
            out.push(u);
        }
        self.called_by_name(own, &mut out);
        self.in_texts(&mut out);
        self.network(has, &mut out);
        out
    }

    fn called_by_name(&self, own: bool, out: &mut Vec<Use>) {
        let mut seen = BTreeSet::new();
        for m in BY_NAME.find_iter(&self.code) {
            let start = self.owner(m.start());
            let is_api = self.is_api(&self.code[start..m.start()]);
            let gets = m.as_str().contains("get");
            let quoted = self.code[m.end()..].trim_start_matches('&');
            let first = self.code.len() - quoted.len() + 1;
            let text = self.texts.iter().find(|(from, _)| *from == first);
            let after = |to: usize| self.code[to + 1..].trim_start();
            // One text and nothing added to it.
            let whole = text.filter(|(_, to)| after(*to).starts_with([',', ')']));
            let Some((from, to)) = whole else {
                if is_api && !quoted.starts_with(')') {
                    out.push(self.found(Form::Unclear, start, ""));
                }
                continue;
            };
            if &self.text[*from..*to] != QUESTION {
                continue;
            }
            seen.insert(*from);
            if own && !is_api {
                continue;
            }
            let end = NO_ARGUMENTS.find(&self.code[to + 1..]);
            let end = end.map_or(to + 1, |m| to + 1 + m.end());
            let mut u = self.found(Form::ByName, start, &self.text[start..end]);
            u.swap = is_api && !gets && !m.as_str().contains("deferred") && !self.broken;
            out.push(u);
        }
        for (from, to) in &self.texts {
            if &self.text[*from..*to] != QUESTION || seen.contains(from) {
                continue;
            }
            let before = self.code[..from - 1].trim_end_matches('&').trim_end();
            let before = before.strip_suffix('(').unwrap_or_default().trim_end();
            // Whether there is such a question isn't the question.
            if !before.ends_with("has_method") {
                out.push(self.found(Form::Unclear, *from, ""));
            }
        }
    }

    /// Mods build scripts out of texts.
    fn in_texts(&self, out: &mut Vec<Use>) {
        for (from, to) in &self.texts {
            let text = &self.text[*from..*to];
            if text == QUESTION {
                continue;
            }
            let code = CODE.is_match(text);
            let mut add = |form, at: usize| {
                let mut u = self.found(form, from + at, "");
                u.in_text = true;
                out.push(u);
            };
            for m in ASKED.find_iter(text) {
                match code {
                    true => add(Form::Call, m.start()),
                    false => add(Form::Unclear, m.start()),
                }
            }
            if let (true, Some(m)) = (code, NETWORK.find(text)) {
                add(Form::Network, m.start());
            }
        }
    }

    /// The first place in each function that looks at the network.
    fn network(&self, has: &dyn Fn(&str) -> bool, out: &mut Vec<Use>) {
        let words = NETWORK.find_iter(&self.code).filter(|m| {
            let name = WORD.find(m.as_str()).map_or("", |w| w.as_str());
            let after = self.code[m.end()..].trim_start();
            let sets = after.starts_with('=') && !after.starts_with("==");
            !sets && !self.defines(m.start()) && (name == "Net" || !has(name))
        });
        let texts = self.texts.iter().filter(|(from, to)| {
            NETWORK_NAME.is_match(&self.text[*from..*to])
                && !self.code[..from - 1].ends_with("has_method(")
        });
        let mut places: Vec<_> = words.map(|m| m.start()).collect();
        places.extend(texts.map(|(from, _)| *from));
        places.sort();
        let mut seen = BTreeSet::new();
        for at in places {
            if seen.insert(self.func_at(at).map(|f| f.start)) {
                out.push(self.found(Form::Network, at, ""));
            }
        }
    }

    /// Adds the functions that return an answer.
    fn passed_on(&self, uses: &[Use], same: &mut BTreeSet<String>, own: &mut BTreeSet<String>) {
        let known = self.calls_of(own).map(|(name, at, code)| {
            let is_same = same.contains(&name);
            (at, code.to_string(), is_same)
        });
        let known: Vec<_> = known
            .chain(uses.iter().map(|u| (u.at, u.code.clone(), u.swap)))
            .collect();
        for u in uses.iter().filter(|u| u.form == Form::Network) {
            // It can take a few lines to get to the answer.
            let yes_or_no = |f: &&Func| self.line(self.line_of(f.start)).contains("-> bool");
            own.extend(self.func_at(u.at).filter(yes_or_no).map(|f| f.name.clone()));
        }
        for (at, code, is_same) in known {
            let Some(func) = self.func_at(at) else {
                continue;
            };
            let line = self.line_of(at);
            let start = self.lines[line];
            let Some(word) = self.code[start..at].rfind("return") else {
                continue;
            };
            own.insert(func.name.clone());
            // `return bool(answer)` and nothing else.
            let before = self.code[start + word + 6..at].trim();
            let after = self.code[at..].get(code.len()..).unwrap_or_default();
            let after = after.lines().next().unwrap_or_default().trim();
            let alone = matches!((before, after), ("", "") | ("bool(", ")"));
            if is_same && alone && self.only_if_missing(line, func) {
                same.insert(func.name.clone());
            }
        }
    }

    /// Calls of these functions: the name, where it starts, and the call.
    fn calls_of<'s>(
        &'s self,
        names: &'s BTreeSet<String>,
    ) -> impl Iterator<Item = (String, usize, &'s str)> + 's {
        let written = names.iter().flat_map(move |name| {
            self.words(name).filter_map(move |at| {
                let end = at + name.len();
                let args = self.code[end..].trim_start().strip_prefix('(')?;
                let owner = self.code[..at].strip_suffix('.');
                let start = owner.map_or(at, |o| self.owner(o.len()));
                let api = owner.is_some_and(|o| self.is_api(&self.code[start..o.len()]));
                let args = args.trim_start();
                let end = match args.strip_prefix(')') {
                    Some(rest) => self.code.len() - rest.len(),
                    None => end,
                };
                let call = &self.text[start..end];
                (!self.defines(at) && !api).then(|| (name.clone(), start, call))
            })
        });
        let by_name = BY_NAME.find_iter(&self.code).filter_map(move |m| {
            let (from, to) = self.texts.iter().find(|(from, _)| *from == m.end() + 1)?;
            let name = names.get(&self.text[*from..*to])?;
            let start = self.owner(m.start());
            let end = NO_ARGUMENTS.find(&self.code[to + 1..])?.end();
            let api = self.is_api(&self.code[start..m.start()]);
            let call = &self.text[start..to + 1 + end];
            (!api).then(|| (name.clone(), start, call))
        });
        written.chain(by_name)
    }

    /// Whether the line is always reached, unless DefiladeSE or its question is missing.
    fn only_if_missing(&self, line: usize, func: &Func) -> bool {
        let indent = |n: usize| self.line(n).len() - self.line(n).trim_start().len();
        let first = self.line_of(func.start);
        let above = (first..line)
            .rev()
            .find(|n| !self.line(*n).trim().is_empty() && indent(*n) < indent(line));
        let Some(above) = above.filter(|n| *n != first) else {
            return true;
        };
        let condition = self.line(above).trim().trim_end_matches(':');
        condition.strip_prefix("if ").is_some_and(|c| {
            let there = ["!= null", "has_method(", "is_instance_valid("];
            c.split(" and ")
                .all(|p| !p.contains(" or ") && there.iter().any(|t| p.contains(t)))
        }) && indent(above) > indent(first)
            && self.only_if_missing(above, func)
    }

    /// Whether the function has returned before this place if DefiladeSE says "not online".
    /// `answers` are the places that say the same as DefiladeSE, with their length.
    fn is_covered(&self, at: usize, answers: &[(usize, usize)]) -> bool {
        let Some(func) = self.func_at(at) else {
            return false;
        };
        let last = self.line_of(at);
        let mut before = answers.iter().filter(|(a, _)| *a > func.start && *a < at);
        before.any(|(asked, len)| {
            let n = self.line_of(*asked);
            let (start, line) = (self.lines[n], self.line(n));
            if n >= last || asked + len > start + line.len() {
                return false;
            }
            let after = self.code[asked + len..start + line.len()].trim();
            match self.code[start..*asked].trim() {
                "return" | "return bool(" => self.only_if_missing(n, func),
                // `if not online: return`
                "if not" => {
                    let next = (n + 1..last).find(|n| !self.line(*n).trim().is_empty());
                    let then = match after {
                        ":" => next.map_or("", |n| self.line(n).trim()),
                        _ => after.strip_prefix(':').unwrap_or_default().trim(),
                    };
                    then.starts_with("return") && self.only_if_missing(n, func)
                }
                _ => false,
            }
        })
    }

    /// The variable of the script, not of the function, that gets what is asked here.
    fn kept(&self, at: usize) -> Option<String> {
        let n = self.line_of(at);
        let c = ASSIGN.captures(self.line(n))?;
        if self.lines[n] + c.get(3)?.start() > at {
            return None;
        }
        let name = c[2].to_string();
        let Some(func) = self.func_at(at) else {
            return Some(name);
        };
        let local = |m: usize| {
            let before = self.code[func.start..m].trim_end();
            // `var name`, or one of the values the function is given.
            before.ends_with("var") || !before.contains(')')
        };
        let is_local = self
            .words(&name)
            .any(|m| (func.start..func.end).contains(&m) && local(m));
        (!is_local).then_some(name)
    }
}

/// Only names and dots, and calls without anything in them.
fn is_chain(text: &str) -> bool {
    let word = |w: &str| {
        let w = w.strip_suffix("()").unwrap_or(w);
        !w.is_empty() && w.chars().all(|c| c.is_alphanumeric() || c == '_')
    };
    text.split('.').all(word)
}

/// Replaces what is in comments and texts with spaces, and tells where the texts are.
fn blank(text: &str) -> (String, Vec<(usize, usize)>) {
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let mut texts = Vec::new();
    let mut hide = |from: usize, to: usize| {
        for b in &mut out[from..to] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    };
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'#' => {
                let end = memchr::memchr(b'\n', &bytes[at..]).map_or(bytes.len(), |n| at + n);
                hide(at, end);
                at = end;
            }
            quote @ (b'"' | b'\'') => {
                let long = [quote; 3];
                let end: &[u8] = match bytes[at..].starts_with(&long) {
                    true => &long,
                    false => &long[..1],
                };
                let start = at + end.len();
                at = start;
                while at < bytes.len() && !bytes[at..].starts_with(end) {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at = at.min(bytes.len());
                hide(start, at);
                // Without an end, Godot doesn't run the script at all.
                if at < bytes.len() {
                    texts.push((start, at));
                }
                at += end.len();
            }
            _ => at += 1,
        }
    }
    (String::from_utf8(out).unwrap_or_default(), texts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::game;

    fn write(dir: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    fn of(files: &[(&str, &str)]) -> Record {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), &[("mod.json", r#"{"id":"a"}"#)]);
        write(t.path(), files);
        let record = look(t.path());
        for u in record.uses.iter().filter(|u| !u.code.is_empty()) {
            let text = files.iter().find(|(n, _)| *n == u.file).unwrap().1;
            assert!(text[u.at..].starts_with(&u.code), "{u:?}");
        }
        record
    }

    /// The uses in one script, as (line, form, can be swapped).
    fn script(text: &str) -> Vec<(usize, Form, bool)> {
        let uses = of(&[("main.gd", text)]).uses;
        uses.iter().map(|u| (u.line, u.form, u.swap)).collect()
    }

    #[test]
    fn says_so_when_there_are_too_many_places() {
        let text = "extends Node\nfunc _process(_d):\n".to_string();
        let r = of(&[(
            "main.gd",
            &(text + &"\tif api.is_online_mp(): return\n".repeat(5 * MAX_USES)),
        )]);
        assert_eq!((r.answer, r.swap), (Answer::Asks, Swap::Some));
        assert_eq!((r.uses.len(), r.unread.len()), (MAX_USES, 1));
    }

    #[test]
    fn finds_the_question_however_it_is_asked() {
        for (line, form, swap) in [
            ("if _api.is_online_mp(): return", Form::Call, true),
            ("if self._api . is_online_mp ( ): return", Form::Call, true),
            ("if _api.get_se().is_online_mp(): return", Form::Call, true),
            (
                "if bool(_api.call(\"is_online_mp\")): return",
                Form::ByName,
                true,
            ),
            (
                "if _api.callv(&'is_online_mp', []): return",
                Form::ByName,
                true,
            ),
            // Asks for sure, but it isn't clear whom, or the call isn't in one piece.
            ("if _thing.is_online_mp(): return", Form::Call, false),
            ("var ask = _api.is_online_mp", Form::ByName, false),
            (
                "var ask = Callable(_api, \"is_online_mp\")",
                Form::Unclear,
                false,
            ),
            (
                "if _api.call(\"is_online\" + \"_mp\"): return",
                Form::Unclear,
                false,
            ),
            ("if _api.call(name_of_it): return", Form::Unclear, false),
            ("for n in [\"is_online_mp\"]: ask(n)", Form::Unclear, false),
            (
                "if multiplayer.multiplayer_peer != null: return",
                Form::Network,
                false,
            ),
            ("if Net.role != 0: return", Form::Network, false),
            (
                "if menu.get(\"_net_role\") != 0: return",
                Form::Network,
                false,
            ),
            ("if s.call(\"is_client\"): return", Form::Network, false),
        ] {
            let text = format!("extends Node\nvar _api\nfunc _process(_d):\n\t{line}\n");
            assert_eq!(script(&text), [(4, form, swap)], "{line}");
        }
    }

    #[test]
    fn is_not_fooled_by_words() {
        for line in [
            "pass # _api.is_online_mp()",
            "print(\"Online: # off\")",
            "if _api.has_method(\"is_online_mp\"): pass",
            "if s.has_method(\"is_client\"): pass",
            "multiplayer.multiplayer_peer = peer",
            "_api.call(\"notify\", \"hello\")",
            "var is_online_mp = false",
        ] {
            let text = format!("extends Node\nvar _api\nfunc _process(_d):\n\t{line}\n");
            let record = of(&[("main.gd", &text)]);
            assert_eq!(record.answer, Answer::NotFound, "{line}: {:?}", record.uses);
        }
    }

    #[test]
    fn follows_names_for_defiladese() {
        let text = "extends Node\nvar loader\nvar se\nfunc _mod_init(a):\n\tloader = a\n\tse = a.get_se()\n\nfunc _process(_d):\n\tif loader.is_online_mp() or se.is_online_mp(): return\n";
        let call = (9, Form::Call, true);
        assert_eq!(script(text), [call, call]);
    }

    const WRAPPED: &str = "extends Node
var _api
func is_online_mp() -> bool:
\tif _api != null and _api.has_method(\"is_online_mp\"):
\t\treturn bool(_api.call(\"is_online_mp\"))
\tvar peer = multiplayer.multiplayer_peer
\treturn peer != null
func _state() -> String:
\tif not is_online_mp():
\t\treturn \"alone\"
\treturn \"host\" if Net.is_host() else \"guest\"
";

    #[test]
    fn sees_through_the_mods_own_functions() {
        let other =
            "extends Node\nvar _host\nfunc go():\n\tif _host.call(\"is_online_mp\"): return\n";
        let record = of(&[("main.gd", WRAPPED), ("other.gd", other)]);
        let uses = record.uses.iter();
        let found: Vec<_> = uses.map(|u| (u.line, u.form, u.swap, u.covered)).collect();
        assert_eq!(
            found,
            [
                (5, Form::ByName, true, false),
                (6, Form::Network, false, true),
                (9, Form::Own, false, false),
                (11, Form::Network, false, true),
                (4, Form::Own, false, false),
            ]
        );
        assert_eq!((record.answer, record.swap), (Answer::Asks, Swap::All));
    }

    #[test]
    fn a_way_around_the_question_is_not_covered() {
        for (from, to) in [
            // Can be skipped for another reason.
            ("_api != null and _api", "_wanted and _api"),
            ("_api != null and _api", "_api != null or _api"),
            // Goes on where the match isn't online.
            (
                "bool(_api.call(\"is_online_mp\"))",
                "_wanted and _api.call(\"is_online_mp\")",
            ),
        ] {
            let record = of(&[("main.gd", &WRAPPED.replace(from, to))]);
            assert_eq!(record.swap, Swap::Some, "{to}: {:?}", record.uses);
        }
        let turned = WRAPPED.replace("if not is_online_mp()", "if is_online_mp()");
        assert_eq!(of(&[("main.gd", &turned)]).swap, Swap::Some);
    }

    #[test]
    fn tells_when_it_asks_and_what_keeps_the_answer() {
        let text = "extends Node
var _api
var _online = false
func _mod_init(api):
\t_api = api
\t_online = _api.is_online_mp()
\t_setup()
\tapi.on(\"match_started\", func(_g):
\t\t_begin())
func _setup():
\tvar online = _api.is_online_mp()
func _begin():
\t_online = _api.is_online_mp()
";
        let uses = of(&[("main.gd", text)]).uses;
        let found: Vec<_> = uses.iter().map(|u| (u.moment, u.kept.as_deref())).collect();
        assert_eq!(
            found,
            [
                (Moment::Start, Some("_online")),
                (Moment::Start, None),
                (Moment::Running, Some("_online")),
            ]
        );
    }

    #[test]
    fn looks_into_texts() {
        let built = "extends Node\nfunc go():\n\tvar code = \"extends Node\\nfunc a():\\n\\tif x.is_online_mp(): return\"\n";
        let u = &of(&[("main.gd", built)]).uses[0];
        assert!(u.in_text && !u.swap && u.form == Form::Call);
        let told = "extends Node\nfunc go():\n\tprint(\"Asks is_online_mp first\")\n";
        assert_eq!(of(&[("main.gd", told)]).answer, Answer::CantTell);
    }

    #[test]
    fn says_what_it_cannot_read() {
        let plain = "extends Node\n";
        let packed = [("main.gd", plain), ("a.gdc", "GDSC\0\0")];
        let record = of(&packed);
        let why = |r: &Record| {
            r.unread
                .iter()
                .map(|u| (u.file.clone(), u.why))
                .collect::<Vec<_>>()
        };
        assert_eq!(why(&record), [("a.gdc".to_string(), Why::Packed)]);
        assert_eq!((record.answer, record.swap), (Answer::CantTell, Swap::None));
        let record = of(&[("main.gd", WRAPPED), ("a.dll", "MZ\0")]);
        assert_eq!(why(&record), [("a.dll".to_string(), Why::Program)]);
        assert_eq!((record.answer, record.swap), (Answer::Asks, Swap::Some));
        let away = [
            ("mod.json", r#"{"id":"a","packs":["../b/x.pck"]}"#),
            ("main.gd", plain),
        ];
        assert_eq!(of(&away).answer, Answer::CantTell);
        assert_eq!(
            of(&[("mod.json", "{"), ("main.gd", plain)]).answer,
            Answer::CantTell
        );
        assert_eq!(of(&[("main.gd", plain)]).answer, Answer::NotFound);
    }

    #[test]
    fn copes_with_broken_scripts() {
        for text in [
            "",
            "\"",
            "\"\"\"",
            "'\\",
            "func",
            "func (",
            "\tfunc a(",
            ".is_online_mp()",
            ").is_online_mp()",
            "_api.is_online_mp(",
            "_api.call(\"is_online_mp\"",
            "_api.call(",
            "_api.call(\"",
            "é.is_online_mp()",
            "func a():\n\treturn _api.is_online_mp()\nfunc a():\n\treturn a()",
            "var x = _api.call(&\"is_online_mp",
        ] {
            of(&[("main.gd", text)]);
        }
        // Bytes that aren't text would put `at` in the wrong place.
        let t = tempfile::tempdir().unwrap();
        fs::write(
            t.path().join("main.gd"),
            b"# \xff\nfunc a():\n\tif _api.is_online_mp(): pass\n",
        )
        .unwrap();
        assert!(!look(t.path()).uses[0].swap);
    }

    #[test]
    fn the_print_follows_what_can_run() {
        let t = tempfile::tempdir().unwrap();
        let start = [
            ("mod.json", r#"{"id":"a","version":"1","patches":"p.json"}"#),
            ("main.gd", "extends Node\n"),
            ("p.json", "{}"),
        ];
        write(t.path(), &start);
        let print = || look(t.path()).print;
        let first = print();
        // Its own data, another version number and a new place in the order change nothing.
        write(
            t.path(),
            &[
                ("save.json", "{\"wins\": 3}"),
                (
                    "mod.json",
                    r#"{"id":"a","version":"2","patches":"p.json","priority":5}"#,
                ),
            ],
        );
        assert_eq!(print(), first);
        let mut seen = BTreeSet::from([first.clone()]);
        for change in [
            ("main.gd", "extends Node2D\n"),
            ("more.gd", "extends Node\n"),
            ("a.dll", "MZ\0one"),
            ("a.dll", "MZ\0two"),
            ("data.pck", "GDPC"),
            ("p.json", "{\"game_properties\":{}}"),
            (
                "mod.json",
                r#"{"id":"a","entry":"more.gd","patches":"p.json"}"#,
            ),
        ] {
            write(t.path(), &[change]);
            assert!(seen.insert(print()), "{change:?}");
        }
        for file in ["more.gd", "a.dll", "data.pck"] {
            fs::remove_file(t.path().join(file)).unwrap();
        }
        write(t.path(), &start);
        assert_eq!(print(), first);
    }

    /// What computers leave behind in folders isn't a difference between two players.
    #[test]
    fn the_print_is_the_same_on_every_system() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            &[("mod.json", r#"{"id":"a"}"#), ("main.gd", "extends Node\n")],
        );
        let first = look(t.path());
        // How a Mac keeps what a USB stick or a Windows drive has no place for.
        let fork = "\0\x05\x16\x07\0\x02\0\0Mac OS X        \0\x02var x = 1";
        write(
            t.path(),
            &[
                ("._main.gd", fork),
                ("._mod.json", fork),
                (".DS_Store", "\0\0\0\x01Bud1var a = 1"),
                ("desktop.ini", "[.ShellClassInfo]"),
            ],
        );
        assert_eq!(look(t.path()), first);
        // Our notes for whoever makes this mod. Packing leaves them out, so nobody else has them.
        write(t.path(), &[("DEFILADE.md", notes::GUIDE)]);
        assert_eq!(look(t.path()), first);
        // From GitHub, with a clone's own files and the line ends of Windows.
        let hook = "#!/bin/sh\nexec true\n";
        write(
            t.path(),
            &[
                ("main.gd", "extends Node\r\n"),
                (".git/hooks/pre-push.sample", hook),
            ],
        );
        assert_eq!(look(t.path()), first);
        // A script that only has such a name is one.
        for name in ["._main.gd", ".git/hooks/pre-push.sample"] {
            write(t.path(), &[(name, "func a():\n\tpass\n")]);
            assert_ne!(look(t.path()).print, first.print, "{name}");
            fs::remove_file(t.path().join(name)).unwrap();
            assert_eq!(look(t.path()).print, first.print);
        }
        // Only the end of a line. In the middle of one, it is part of the script.
        write(t.path(), &[("main.gd", "extends\r Node\n")]);
        assert_ne!(look(t.path()).print, first.print);
    }

    #[test]
    fn looks_again_only_after_a_change() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dir = g.mod_roots[0].join("a");
        write(
            &dir,
            &[("mod.json", r#"{"id":"a"}"#), ("main.gd", "extends Node\n")],
        );
        let old = |name: &str| {
            let f = fs::File::options()
                .write(true)
                .open(dir.join(name))
                .unwrap();
            let ago = SystemTime::now() - Duration::from_secs(60);
            f.set_modified(ago).unwrap();
        };
        old("main.gd");
        old("mod.json");
        let ask = || all(&g).remove(0).1;
        let first = ask();
        assert_eq!(first.answer, Answer::NotFound);
        assert!(Arc::ptr_eq(&first, &ask()));

        // As long as before, and written within the same moment as the look at it.
        let asks = "func a():\n\tif _api.is_online_mp(): pass\n";
        let quiet = asks.replace("is_online", "is_onlime");
        write(&dir, &[("main.gd", asks)]);
        assert_eq!(ask().answer, Answer::Asks);
        write(&dir, &[("main.gd", &quiet)]);
        assert_eq!(ask().answer, Answer::NotFound);

        write(&dir, &[("a.dll", "MZ\0")]);
        assert_eq!(ask().answer, Answer::CantTell);
        fs::remove_file(dir.join("a.dll")).unwrap();
        assert_eq!(ask().answer, Answer::NotFound);
    }
}
