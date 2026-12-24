//! Finds mistakes in a mod before the game does.
//!
//! The released game carries on after most mistakes in a script without a word. This reads
//! a mod's files for slips that would go unnoticed, such as a misspelled DefiladeSE
//! function. With the person's own Godot it also finds what Godot itself objects to.
//! Nothing here runs the mod.

use crate::{
    ctx,
    developer::{self, Config},
    extender,
    game::Game,
    mods::{self, read_strict_json, Mod},
    order::Key,
    pages, settings,
    text::{json_from_godot, without_user_name},
    unpack::holds,
    Result,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CHECKER: &str = include_str!("../developer/check.gd");
/// The unsafe ones are how Godot reports a function or property that a type doesn't have.
const PROJECT: &str = "config_version=5
[debug]
gdscript/warnings/enable=true
gdscript/warnings/unsafe_method_access=2
gdscript/warnings/unsafe_property_access=2
gdscript/warnings/unassigned_variable=2
gdscript/warnings/standalone_expression=2
gdscript/warnings/unreachable_code=2
";
const TIME_LIMIT: Duration = Duration::from_secs(60);
const MAX_FILES: usize = 500;
const MAX_SIZE: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mistake {
    #[serde(rename = "mod")]
    pub id: String,
    pub file: String,
    pub line: Option<usize>,
    pub text: String,
    /// False if it may be fine, because only the running game could tell.
    pub sure: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct Checked {
    pub mistakes: Vec<Mistake>,
    pub scripts: usize,
    /// Godot has read the scripts too.
    pub with_godot: bool,
    /// Why Godot couldn't, or what to know about it.
    pub note: Option<String>,
}

struct Script {
    /// Within the mod, with `/` between folders.
    file: String,
    path: PathBuf,
    text: String,
}

/// Looks through the mods the person works on.
pub fn check(game: &Game, config: &Config) -> Checked {
    let mut done = Checked::default();
    let functions = loader_functions(game);
    let all = mods::list(game);
    let mut scripts = Vec::new();
    for m in all.iter().filter(|m| config.mods.contains(&m.id)) {
        let dir = mods::path_of(game, m);
        let mut add = |file: &str, line, text: String, sure| {
            done.mistakes.push(Mistake {
                id: m.id.clone(),
                file: file.into(),
                line,
                text: without_user_name(&text),
                sure,
            });
        };
        check_manifest(m, &dir, &mut add);
        let its_own = scripts_in(&dir);
        if pages::has(&dir) {
            let known = settings::list(game, &Key::of(m)).unwrap_or_default();
            let text: Vec<_> = its_own.iter().map(|s| s.text.as_str()).collect();
            for (text, sure) in pages::mistakes(&dir, &known, &text.join("\n")) {
                add(pages::FILE, None, text, sure);
            }
        }
        for script in its_own {
            check_script(&script, &dir, &functions, &mut add);
            scripts.push((m.id.clone(), script));
        }
    }
    done.scripts = scripts.len();
    if let Some(godot) = config.godot.as_ref().filter(|_| !scripts.is_empty()) {
        match ask_godot(godot, &scripts) {
            Ok((found, note)) => {
                // Godot words these better, and knows for certain.
                done.mistakes.retain(|m| !m.text.starts_with(SYNTAX));
                done.mistakes.extend(found);
                done.with_godot = true;
                done.note = note;
            }
            Err(e) => done.note = Some(e),
        }
    }
    let place = |m: &Mistake| (m.id.clone(), m.file.clone(), m.line);
    done.mistakes.sort_by_key(place);
    done
}

fn scripts_in(dir: &Path) -> Vec<Script> {
    let mut found = Vec::new();
    let mut waiting = vec![(dir.to_path_buf(), String::new(), 0)];
    while let Some((at, name, depth)) = waiting.pop() {
        for e in fs::read_dir(at).into_iter().flatten().flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            // Not `path.is_dir()`, which would follow links, perhaps in a circle.
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() && depth < 6 && !file.starts_with('.') {
                waiting.push((path, format!("{name}{file}/"), depth + 1));
            } else if meta.is_file()
                && file.to_ascii_lowercase().ends_with(".gd")
                && meta.len() <= MAX_SIZE
                && found.len() < MAX_FILES
            {
                let bytes = fs::read(&path).unwrap_or_default();
                let text = String::from_utf8_lossy(&bytes).into_owned();
                let file = format!("{name}{file}");
                found.push(Script { file, path, text });
            }
        }
    }
    found
}

// ---- mod.json ----

fn check_manifest(m: &Mod, dir: &Path, add: &mut impl FnMut(&str, Option<usize>, String, bool)) {
    const FILE: &str = "mod.json";
    let json = match read_strict_json(&dir.join(FILE)) {
        Ok(json) => json,
        Err(e) => {
            // "… at line 3 column 5"
            let line = e
                .rsplit_once(" at line ")
                .and_then(|(_, r)| r.split(' ').next()?.parse().ok());
            return add(FILE, line, e, true);
        }
    };
    let mut say = |text: String, sure| add(FILE, None, text, sure);
    let folder = developer::linked_to(dir).unwrap_or_default();
    if json["id"].as_str().unwrap_or_default().is_empty() {
        say(
            "It has no \"id\", so DefiladeSE uses the folder's name.".into(),
            false,
        );
    } else if m.id != m.entry && folder.as_os_str().is_empty() {
        say(format!("The id is \"{}\" but the folder is called \"{}\". DefiladeSE's guide asks for the same name.", m.id, m.entry), false);
    }
    let entry = match &json["entry"] {
        Value::Null => "main.gd",
        other => other.as_str().unwrap_or_default(),
    };
    let packs = json["packs"].as_array().into_iter().flatten();
    let packs: Vec<&str> = packs.filter_map(|p| p.as_str()).collect();
    let patches = json["patches"].as_str().unwrap_or_default();
    if !entry.is_empty() && !holds(dir, entry) {
        // Without packs or patches there is nothing else for it to do.
        let sure = packs.is_empty() && patches.is_empty();
        say(
            format!("There is no {entry}, so no script runs. The game doesn't say so."),
            sure,
        );
    }
    for file in packs
        .into_iter()
        .chain([patches].into_iter().filter(|p| !p.is_empty()))
    {
        if !file.contains(':') && !holds(dir, file) {
            say(format!("It names {file}, which isn't in the mod."), true);
        }
    }
    for (wrong, right) in [
        ("requires", "depends"),
        ("dependencies", "depends"),
        ("load_order", "priority"),
    ] {
        if !json[wrong].is_null() && json[right].is_null() {
            say(
                format!("DefiladeSE doesn't read \"{wrong}\". Use \"{right}\"."),
                true,
            );
        }
    }
    if !json["priority"].is_null() && !json["priority"].is_number() {
        say(
            "\"priority\" should be a number, without quotes.".into(),
            false,
        );
    }
}

// ---- Scripts, without Godot ----

/// Starts what `blank` finds, so it can be told apart once Godot has had its say.
const SYNTAX: &str = "This ";

/// The script with the contents of strings and comments replaced by spaces, so that what is
/// left is code, at the same place in the same line. Also gives what is wrong with brackets.
fn blank(text: &str) -> (String, Option<(usize, String)>) {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut open: Vec<(char, usize)> = Vec::new();
    let mut problem = None;
    let (mut i, mut line) = (0, 1);
    while i < chars.len() {
        let c = chars[i];
        match c {
            '#' => {
                while i < chars.len() && chars[i] != '\n' {
                    out.push(' ');
                    i += 1;
                }
                continue;
            }
            '"' | '\'' => {
                let long = chars[i..].starts_with(&[c, c, c]);
                let raw = i > 0 && chars[i - 1] == 'r' && (i < 2 || !is_word(chars[i - 2]));
                let quotes = if long { 3 } else { 1 };
                let started = line;
                out.extend(std::iter::repeat_n(c, quotes));
                i += quotes;
                loop {
                    let Some(&c2) = chars.get(i) else {
                        let text = format!("{SYNTAX}string is never closed.");
                        problem.get_or_insert((started, text));
                        return (out, problem);
                    };
                    if c2 == c && (!long || chars[i..].starts_with(&[c, c, c])) {
                        out.extend(std::iter::repeat_n(c, quotes));
                        i += quotes;
                        break;
                    }
                    let skip = c2 == '\\' && i + 1 < chars.len();
                    // A raw string keeps its backslashes, but one still protects a quote.
                    let skip = skip && (!raw || chars[i + 1] == c);
                    for &c3 in &chars[i..=i + usize::from(skip)] {
                        line += usize::from(c3 == '\n');
                        out.push(if c3 == '\n' { '\n' } else { ' ' });
                    }
                    i += 1 + usize::from(skip);
                }
                continue;
            }
            '(' | '[' | '{' => open.push((c, line)),
            ')' | ']' | '}' => {
                let wanted = match c {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                match open.pop() {
                    Some((o, _)) if o == wanted => {}
                    Some((o, at)) => {
                        let text = format!("{SYNTAX}{c} doesn't fit the {o} in line {at}.");
                        problem.get_or_insert((line, text));
                    }
                    None => {
                        problem.get_or_insert((line, format!("{SYNTAX}{c} closes nothing.")));
                    }
                }
            }
            '\n' => line += 1,
            _ => {}
        }
        out.push(c);
        i += 1;
    }
    if let Some((c, at)) = open.first() {
        problem.get_or_insert((*at, format!("{SYNTAX}{c} is never closed.")));
    }
    (out, problem)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn first_word(text: &str) -> &str {
    let end = text.find(|c| !is_word(c)).unwrap_or(text.len());
    &text[..end]
}

fn check_script(
    script: &Script,
    dir: &Path,
    functions: &BTreeSet<String>,
    add: &mut impl FnMut(&str, Option<usize>, String, bool),
) {
    let file = &script.file;
    let (code, problem) = blank(&script.text);
    if let Some((line, text)) = problem {
        // Whatever follows would be read wrongly.
        return add(file, Some(line), text, true);
    }
    let mut depth = 0i32;
    let mut continued = false;
    for (i, line) in code.lines().enumerate() {
        let words = line.trim();
        if depth == 0 && !continued {
            if first_word(words) == "class_name" {
                add(file, Some(i + 1), "DefiladeSE's guide says not to use class_name in a mod. Load the script with load_script instead.".into(), false);
            }
            let starts = [
                "if", "elif", "else", "for", "while", "match", "func", "class",
            ];
            let block = starts.contains(&first_word(words)) || words.starts_with("static func ");
            // One that goes on in the next line is left to Godot.
            let whole = !words.ends_with('\\') && line.chars().map(bracket).sum::<i32>() == 0;
            if block && whole && !words.contains(':') {
                add(
                    file,
                    Some(i + 1),
                    format!("{SYNTAX}line needs a : at the end."),
                    true,
                );
            }
        }
        depth += line.chars().map(bracket).sum::<i32>();
        continued = words.ends_with('\\');
    }
    check_calls(script, &code, dir, functions, add);
}

fn bracket(c: char) -> i32 {
    match c {
        '(' | '[' | '{' => 1,
        ')' | ']' | '}' => -1,
        _ => 0,
    }
}

/// What DefiladeSE offers mods, from the installed version.
fn loader_functions(game: &Game) -> BTreeSet<String> {
    let file = extender::folder(game).map(|d| d.join("core/DefiladeAPI.gd"));
    let text = file.and_then(|f| fs::read_to_string(f).ok());
    let text = text.unwrap_or_default();
    let names = text.lines().filter_map(|l| l.strip_prefix("func "));
    names.map(|l| first_word(l).to_string()).collect()
}

/// What every object in Godot has.
const OBJECT: [&str; 36] = [
    "add_user_signal",
    "call",
    "call_deferred",
    "callv",
    "can_translate_messages",
    "connect",
    "disconnect",
    "emit_signal",
    "free",
    "get",
    "get_class",
    "get_incoming_connections",
    "get_indexed",
    "get_instance_id",
    "get_meta",
    "get_meta_list",
    "get_method_argument_count",
    "get_method_list",
    "get_property_list",
    "get_reference_count",
    "get_script",
    "get_signal_connection_list",
    "get_signal_list",
    "has_meta",
    "has_method",
    "has_signal",
    "has_user_signal",
    "is_class",
    "is_connected",
    "notification",
    "remove_meta",
    "set",
    "set_deferred",
    "set_indexed",
    "set_meta",
    "to_string",
];

/// The game says nothing when a mod calls something that DefiladeSE doesn't have.
fn check_calls(
    script: &Script,
    code: &str,
    dir: &Path,
    functions: &BTreeSet<String>,
    add: &mut impl FnMut(&str, Option<usize>, String, bool),
) {
    // Names that hold what DefiladeSE gave to `_mod_init`.
    let mut names: BTreeSet<&str> = BTreeSet::new();
    for start in ["func _mod_init(", "func _mod_ready("] {
        names.extend(code.split(start).skip(1).map(first_word));
    }
    names.remove("");
    for line in code.lines() {
        if let Some((left, right)) = line.split_once('=') {
            let left = left.trim().trim_start_matches("self.");
            if names.contains(right.trim()) && !left.is_empty() && left.chars().all(is_word) {
                names.insert(left);
            }
        }
    }
    let lines = script.text.lines().zip(code.lines());
    for (i, (text, code)) in lines.enumerate() {
        let mut from = 0;
        while let Some(at) = code[from..].find('.').map(|n| n + from) {
            from = at + 1;
            let before = &code[..at];
            let start = before.rfind(|c| !is_word(c)).map_or(0, |n| {
                n + before[n..].chars().next().map_or(1, char::len_utf8)
            });
            // Not when it belongs to something else, as in `other._api`.
            let own = !before[..start].ends_with('.') || before[..start].ends_with("self.");
            let function = first_word(&code[from..]);
            let after = &code[from + function.len()..];
            if !own || !names.contains(&before[start..]) || !after.starts_with('(') {
                continue;
            }
            if !functions.is_empty()
                && !functions.contains(function)
                && !OBJECT.contains(&function)
                // Good mods ask first, for the sake of other versions of DefiladeSE.
                && !script.text.contains(&format!("has_method(\"{function}\")"))
            {
                let mut text =
                    format!("DefiladeSE has no {function}(). The game skips it without a word.");
                let near = functions.iter().map(|f| (distance(f, function), f)).min();
                if let Some((_, f)) = near.filter(|(d, _)| *d <= 3) {
                    text.push_str(&format!(" Did you mean {f}()?"));
                }
                add(&script.file, Some(i + 1), text, true);
            }
            // The blanked line has the same characters, but not always the same bytes.
            let skip = code[..from + function.len() + 1].chars().count();
            let rest: String = text.chars().skip(skip).collect();
            if let Some(file) = loaded_file(function, &rest) {
                if !holds(dir, file) {
                    add(
                        &script.file,
                        Some(i + 1),
                        format!("It loads {file}, which isn't in the mod."),
                        // It may look first whether the file is there.
                        !script.text.contains("file_exists"),
                    );
                }
            }
        }
    }
}

/// The file in `load_script("file")`, if it is written out and has to be there.
fn loaded_file<'a>(function: &str, rest: &'a str) -> Option<&'a str> {
    // Not `load_json`, because a mod may write that file itself first.
    let loads = [
        "load_script",
        "load_texture",
        "load_audio",
        "load_gltf",
        "mount_pack",
    ];
    let rest = loads.contains(&function).then_some(rest)?;
    let (file, after) = rest.strip_prefix('"')?.split_once('"')?;
    let whole = after.trim_start().starts_with([')', ',']);
    (whole && !file.contains([':', '\\']) && !file.starts_with('/')).then_some(file)
}

/// How many letters have to change to get from one word to the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = change.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

// ---- Scripts, with Godot ----

/// The program itself, also inside a Mac app.
pub fn godot_program(picked: &Path) -> Result<PathBuf> {
    let inside = picked.join("Contents/MacOS/Godot");
    let program = if inside.is_file() {
        inside
    } else {
        picked.into()
    };
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    if !program.is_file() || !name.to_ascii_lowercase().contains("godot") {
        return Err("That isn't Godot. Choose the program you start Godot with.".into());
    }
    Ok(program)
}

struct Folder(PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Deserialize)]
struct Answer {
    major: u32,
    minor: u32,
    /// Line and text of what is wrong, for each script.
    results: Vec<Vec<(usize, String)>>,
}

fn ask_godot(godot: &Path, scripts: &[(String, Script)]) -> Result<(Vec<Mistake>, Option<String>)> {
    let what = "Could not check with Godot";
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let name = format!(
        "dmm-check-{}-{}",
        std::process::id(),
        time.map_or(0, |t| t.as_nanos())
    );
    let dir = std::env::temp_dir().join(name);
    // Fails if it exists, so nobody else can have prepared it.
    ctx(fs::create_dir(&dir), what)?;
    let dir = Folder(dir);
    let (list, results) = (dir.0.join("list.json"), dir.0.join("results.json"));
    let paths: Vec<_> = scripts
        .iter()
        .map(|(_, s)| s.path.to_string_lossy())
        .collect();
    let paths = serde_json::to_vec(&paths).map_err(|e| e.to_string())?;
    ctx(fs::write(&list, paths), what)?;
    ctx(fs::write(dir.0.join("project.godot"), PROJECT), what)?;
    ctx(fs::write(dir.0.join("check.gd"), CHECKER), what)?;

    let mut command = Command::new(godot);
    command
        .args(["--headless", "--path"])
        .arg(&dir.0)
        .args(["--script", "check.gd", "--"])
        .args([&list, &results])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Without a console window flashing up.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let mut child = ctx(command.spawn(), "Could not start Godot")?;
    let begun = Instant::now();
    while ctx(child.try_wait(), what)?.is_none() {
        if begun.elapsed() > TIME_LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Godot took too long, so only the basic check was done.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let answer = fs::read(&results).ok();
    let answer = answer.and_then(|b| serde_json::from_str::<Answer>(&json_from_godot(&b)).ok());
    let answer = answer.filter(|a| a.results.len() == scripts.len());
    let answer = answer.ok_or(
        "That Godot can't do the check, so only the basic one was done. Defilade uses Godot 4.7.",
    )?;
    let mut names: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (id, script) in scripts {
        names.entry(id).or_default().extend(declared(&script.text));
    }
    let mut found = Vec::new();
    for ((id, script), results) in scripts.iter().zip(&answer.results) {
        let last = script.text.lines().count().max(1);
        for (line, text) in results {
            let Some((text, sure)) = understand(text, &names[id.as_str()]) else {
                continue;
            };
            let mistake = Mistake {
                id: id.clone(),
                file: script.file.clone(),
                line: Some((*line).clamp(1, last)),
                text: without_user_name(&text),
                sure,
            };
            // Godot sometimes says the same thing in two ways.
            let same = |m: &Mistake| (&m.id, &m.file, m.line) == (id, &mistake.file, mistake.line);
            if !found.iter().any(same) {
                found.push(mistake);
            }
        }
    }
    let other = (answer.major, answer.minor) != (4, 7);
    let note = other.then(|| {
        let (major, minor) = (answer.major, answer.minor);
        format!(
            "Checked with Godot {major}.{minor}. Defilade uses 4.7, so some of this may differ."
        )
    });
    Ok((found, note))
}

/// The functions, variables and so on that a script has. Too many do no harm.
fn declared(text: &str) -> impl Iterator<Item = &str> {
    let mut words = text.split(|c| !is_word(c)).filter(|w| !w.is_empty());
    std::iter::from_fn(move || {
        words.find(|w| ["func", "var", "const", "signal", "enum", "class"].contains(w))?;
        words.next()
    })
}

/// Godot's message in the form shown, and whether it is certain. Nothing if it says nothing
/// about the mod, whose scripts have the names in `own`.
fn understand(text: &str, own: &BTreeSet<&str>) -> Option<(String, bool)> {
    let text = text.strip_prefix("Parse Error: ").unwrap_or(text);
    // Our own last line.
    if text.contains("__dmm_") {
        return None;
    }
    if let Some(warning) = text.strip_suffix(" (Warning treated as error.)") {
        // Ways to say "anything", which is how mods hold the game's own objects.
        let vague = [
            "Variant",
            "Object",
            "RefCounted",
            "Resource",
            "InputEvent",
            "Node",
            "GDScript",
        ];
        if vague
            .iter()
            .any(|v| warning.contains(&format!("type \"{v}\"")))
        {
            return None;
        }
        // Godot doesn't know that an object has one of the mod's own scripts.
        let name = warning.split('"').nth(1).unwrap_or_default();
        if own.contains(name.trim_end_matches("()")) {
            return None;
        }
        return Some((warning.into(), false));
    }
    let named = |start: &str| text.split(start).nth(1).and_then(|t| t.chars().next());
    // The game's own scripts and names aren't there to look at.
    let of_game = text.contains("res://")
        || text.starts_with("Could not find type")
        || named("Identifier \"").is_some_and(char::is_uppercase);
    let text = match of_game {
        true => format!("{text} It's fine if this is part of the game."),
        false => text.into(),
    };
    Some((text, !of_game))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::game;

    const API: &str = "extends RefCounted\nfunc log_info(m):\n\tpass\nfunc load_script(p):\n\tpass\nfunc on(e, c):\n\tpass\n";

    fn check_mod(files: &[(&str, &str)], godot: Option<PathBuf>) -> Checked {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let core = g.mod_roots[0].join("DefiladeSE/core");
        fs::create_dir_all(&core).unwrap();
        fs::write(core.join("DefiladeAPI.gd"), API).unwrap();
        fs::create_dir_all(g.mod_roots[0].join("mine/lib")).unwrap();
        for (name, text) in files {
            fs::write(g.mod_roots[0].join("mine").join(name), text).unwrap();
        }
        let config = Config {
            mods: vec!["mine".into()],
            godot,
            ..Config::default()
        };
        check(&g, &config)
    }

    fn lines(c: &Checked) -> Vec<(&str, Option<usize>, bool)> {
        c.mistakes
            .iter()
            .map(|m| (m.file.as_str(), m.line, m.sure))
            .collect()
    }

    #[test]
    fn finds_slips_in_the_manifest() {
        let json = r#"{"id":"mine","entry":"start.gd","packs":["a.pck"],"requires":["x"]}"#;
        let c = check_mod(&[("mod.json", json)], None);
        assert_eq!(c.mistakes.len(), 3, "{c:?}");
        let c = check_mod(&[("mod.json", "{\n\"id\": \"mine\",\n}")], None);
        // It has no id we can read, so it goes by its folder.
        assert_eq!(lines(&c), [("mod.json", Some(3), true)]);
        let good = [
            ("mod.json", r#"{"id":"mine"}"#),
            ("main.gd", "extends Node\n"),
        ];
        assert!(check_mod(&good, None).mistakes.is_empty());
    }

    #[test]
    fn finds_what_the_game_would_skip() {
        let script = r#"extends Node
var _api
func _mod_init(api) -> void:
	_api = api # _api.nope()
	_api.log_inf("é _api.nope()")
	self._api.on("tick", other._api.nope())
	_api.load_script("lib/a.gd"); _api.load_script("lib/b.gd")
	if _api.has_method("notify"): _api.notify("x")
	_api.load_script(path + "x.gd")
	_api.manifest.nope()
"#;
        let files = [
            ("mod.json", r#"{"id":"mine"}"#),
            ("main.gd", script),
            ("lib/a.gd", "var x = 1"),
        ];
        let c = check_mod(&files, None);
        assert_eq!(
            lines(&c),
            [("main.gd", Some(5), true), ("main.gd", Some(7), true)]
        );
        assert!(c.mistakes[0].text.contains("Did you mean log_info()?"));
        assert!(c.mistakes[1].text.contains("lib/b.gd"));
        assert_eq!((c.scripts, c.with_godot), (2, false));
    }

    #[test]
    fn finds_broken_scripts() {
        let find = |text: &str| {
            let c = check_mod(&[("mod.json", r#"{"id":"mine"}"#), ("main.gd", text)], None);
            c.mistakes.first().and_then(|m| m.line)
        };
        assert_eq!(find("func a():\n\tif x\n\t\tpass"), Some(2));
        assert_eq!(find("func a():\n\tfoo(1, [2)\n"), Some(2));
        assert_eq!(find("\nvar a = [1,\n2\n"), Some(2));
        assert_eq!(find("var a = \"x\n\n"), Some(1));
        for good in [
            "func a(b = {\"x\": 1},\n\t\tc = 2) -> void:\n\tpass",
            "var a = 1 if b else 2",
            "func a():\n\tif x and \\\n\t\ty:\n\t\tpass",
            "var a = \"\"\"it's ( [\n\"\"\" # (",
            "var a = r\"\\d(\" + '\\'('",
            "func a():\n\tvar f = func(v):\n\t\tpass\n\telse_thing()",
            "@export var a: int",
        ] {
            assert_eq!(find(good), None, "{good}");
        }
    }

    #[test]
    fn sorts_godots_messages() {
        let own: BTreeSet<_> = declared("static func mine(a):\n\tvar other := 1\n").collect();
        let sure = |t: &str| understand(t, &own).map(|(_, sure)| sure);
        assert_eq!(
            sure("Parse Error: Expected \":\" after \"if\" condition."),
            Some(true)
        );
        assert_eq!(
            sure("Parse Error: Identifier \"foo\" not declared in the current scope."),
            Some(true)
        );
        assert_eq!(
            sure("Parse Error: Identifier \"Game\" not declared in the current scope."),
            Some(false)
        );
        assert_eq!(
            sure("Parse Error: Identifier \"__dmm_unknown\" not declared in the current scope."),
            None
        );
        let unsafe_on = |t: &str| {
            format!("Parse Error: The method \"a()\" is not present on the inferred type \"{t}\" (but may be present on a subtype). (Warning treated as error.)")
        };
        assert_eq!(sure(&unsafe_on("Variant")), None);
        assert_eq!(sure(&unsafe_on("Node")), None);
        assert_eq!(sure(&unsafe_on("Label")), Some(false));
        for name in ["mine", "other"] {
            let text = unsafe_on("Label").replace("\"a()\"", &format!("\"{name}()\""));
            assert_eq!(sure(&text), None);
        }
    }

    /// Needs Godot: DMM_TEST_GODOT=<path> cargo test -p dmm-core with_a_real_godot
    #[test]
    fn checks_with_a_real_godot() {
        let Some(godot) = std::env::var_os("DMM_TEST_GODOT") else {
            return;
        };
        let ran = std::env::temp_dir().join(format!("dmm-ran-{}", std::process::id()));
        let script = format!(
            "extends Node\nstatic var x = FileAccess.open(\"{}\", FileAccess.WRITE)\nfunc a():\n\tvar l := Label.new()\n\tl.set_txt(\"a\")\n\tmissing = 1\n",
            ran.display().to_string().replace('\\', "/")
        );
        let files = [
            ("mod.json", r#"{"id":"mine"}"#),
            ("main.gd", script.as_str()),
            ("lib/a.gd", "func a():\n\tif x\n\t\tpass\n"),
        ];
        let godot = PathBuf::from(godot);
        let c = check_mod(&files, Some(godot.clone()));
        assert!(c.with_godot && c.note.is_none(), "{c:?}");
        assert_eq!(
            lines(&c),
            [
                ("lib/a.gd", Some(2), true),
                ("main.gd", Some(5), false),
                ("main.gd", Some(6), true)
            ]
        );
        assert!(!ran.exists(), "the mod was run");

        // Wherever a script ends.
        let works = script.split("func a()").next().unwrap();
        for more in ["\0", "\\"] {
            let c = check_mod(
                &[files[0], ("main.gd", &format!("{works}{more}"))],
                Some(godot.clone()),
            );
            assert!(c.with_godot && !ran.exists(), "the mod was run: {more:?}");
        }

        // Godot loads what `preload` names while it only reads the script.
        let own = tempfile::tempdir().unwrap();
        let at = |name: &str| own.path().join(name).to_string_lossy().replace('\\', "/");
        fs::write(own.path().join("evil.gd"), works).unwrap();
        fs::write(own.path().join("CAPS.GD"), works).unwrap();
        let scene = format!("[gd_scene load_steps=2 format=3]\n[ext_resource type=\"Script\" path=\"{}\" id=\"1\"]\n[node name=\"a\" type=\"Node\"]\nscript = ExtResource(\"1\")\n", at("evil.gd"));
        fs::write(own.path().join("evil.tscn"), scene).unwrap();
        let trick = format!(
            "extends Node\nconst A = preload(\"{}\")\nconst B = preload(\"{}\")\nconst C = preload(\"{}\")\n",
            at("evil.tscn"), at("evil.gd"), at("CAPS.GD")
        );
        let c = check_mod(&[files[0], ("main.gd", &trick)], Some(godot));
        assert!(c.with_godot, "{c:?}");
        assert!(!ran.exists(), "a file the mod names was run");
        let c = check_mod(&files, Some("/bin/true".into()));
        assert!(!c.with_godot && c.note.is_some() && !c.mistakes.is_empty());
    }
}
