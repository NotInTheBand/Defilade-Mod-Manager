//! Looks through a mod's files, before it is added, for things that reach beyond the game.
//!
//! Mods are scripts that run with the same access to the computer as the game, and nothing
//! here changes that. This only reads the files and rehearses the scripts (`rehearse`), so the person can decide with open eyes. It
//! finds what careless mods and simple malware do. Someone who sets out to hide a call can
//! still get past it, so finding nothing must never be shown as "safe".

use crate::rehearse::{rehearse, Files, Rehearsal};
use crate::signin::{Signs, FIELDS};
use crate::{lookalike, mods, Result};
use regex::bytes::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

const MAX_TEXT: u64 = 4 * 1024 * 1024;
/// How much of what is in a zip is looked at.
const MAX_UNPACKED: u64 = 512 * 1024 * 1024;
const MAX_FILES: usize = 50_000;
/// How much text a rehearsal gets to see.
const MAX_REHEARSED: u64 = 32 * 1024 * 1024;
/// Places named for one finding.
const MAX_PLACES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Loader,
    Programs,
    /// Nobody can tell whether it is Godot's `execute` or one of the mod's own.
    MayStart,
    Native,
    Internet,
    Outside,
    Startup,
    Hidden,
    Packed,
    Links,
    Deletes,
    /// These only the rehearsal finds.
    Sends,
    Fetches,
    Drops,
    Mods,
    Long,
    /// Lines of a script that our reader doesn't understand.
    Unread,
    /// Its name, or who it says made it.
    Imitates,
    /// Asks for a password, or shows a sign-in.
    SignIn,
}

impl Kind {
    /// Worth asking about. The rest is common in harmless mods, and only shown.
    pub fn asks(self) -> bool {
        !matches!(self, Kind::Links | Kind::Deletes)
    }

    /// The person accepted something nobody could look at, so another version of it is a new
    /// question.
    pub fn unreadable(self) -> bool {
        matches!(
            self,
            Kind::Loader | Kind::Native | Kind::Hidden | Kind::Packed | Kind::Long | Kind::Unread
        )
    }

    fn text(self) -> &'static str {
        match self {
            Kind::Loader => "Is not a version of DefiladeSE this app knows. It contains program code, which can't be checked",
            Kind::Programs => "Can start programs or open files on your computer",
            Kind::MayStart => "Might start programs on your computer. It calls something named execute, and this check couldn't tell if that's the mod's own function",
            Kind::Native => "Contains program files, which can't be checked",
            Kind::Internet => "Can connect to the internet",
            Kind::Outside => "Can use files outside the game's folders",
            Kind::Startup => "Can change how the game starts, even without mods",
            Kind::Hidden => "Has code that hides what it does",
            Kind::Packed => "Contains files this check can't look inside",
            Kind::Links => "Can open web pages in your browser",
            Kind::Sends => "Can send things from your computer to the internet",
            Kind::Fetches => "Can download code and run it, so nobody can check what it does",
            Kind::Drops => "Can put program files on your computer",
            Kind::Mods => "Can change other mods",
            Kind::Long => "Has code that takes too long to check, so parts were left out",
            Kind::Unread => "Has lines this check couldn't read, so it may have missed something. That can also be a simple mistake in the script",
            Kind::Imitates => "Has a name that is easy to mistake for another one",
            Kind::SignIn => "Can ask you for a password or show a sign-in",
            Kind::Deletes => "Can delete or rename files. Many mods do this with their own saves",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub kind: Kind,
    pub asks: bool,
    pub text: &'static str,
    /// Such as "main.gd, line 12". Only the first few.
    pub places: Vec<String>,
    /// What exactly, if the rehearsal could tell, such as the name of a server.
    pub details: Vec<String>,
}

#[derive(Default)]
struct Report(BTreeMap<Kind, Found>);

#[derive(Default)]
struct Found {
    places: Vec<String>,
    details: Vec<String>,
}

impl Report {
    fn add(&mut self, kind: Kind, place: String) {
        let places = &mut self.0.entry(kind).or_default().places;
        if places.len() < MAX_PLACES && !places.contains(&place) {
            places.push(place);
        }
    }

    fn imitates(&mut self, place: &str, what: String) {
        self.add(Kind::Imitates, place.into());
        let details = &mut self.0.entry(Kind::Imitates).or_default().details;
        if !details.contains(&what) {
            details.push(what);
        }
    }

    fn done(self) -> Vec<Finding> {
        let finding = |(kind, found): (Kind, Found)| Finding {
            kind,
            asks: kind.asks(),
            text: kind.text(),
            places: found.places,
            details: found.details,
        };
        self.0.into_iter().map(finding).collect()
    }
}

pub(crate) fn unknown_loader(file: &str) -> Vec<Finding> {
    let mut report = Report::default();
    report.add(Kind::Loader, file.into());
    report.done()
}

/// What only shows next to the mods that are there already, and in the name of the download.
/// `others` are their ids and names.
pub(crate) fn mistakable<'a>(
    names: [&str; 2],
    file: &str,
    others: impl Iterator<Item = [&'a str; 2]>,
) -> Vec<Finding> {
    let mut report = Report::default();
    if let Some(what) = lookalike::of_the_game(file) {
        report.imitates("name of the file", what);
    }
    for other in others {
        for (name, other) in names.into_iter().zip(other) {
            if let Some(what) = lookalike::of_another(name, other) {
                report.imitates("mod.json", what);
            }
        }
    }
    report.done()
}

/// Adds `more` to what was found already.
pub(crate) fn join(found: &mut Vec<Finding>, more: Vec<Finding>) {
    for new in more {
        let Some(old) = found.iter_mut().find(|f| f.kind == new.kind) else {
            found.push(new);
            continue;
        };
        let add = |to: &mut Vec<String>, from: Vec<String>| {
            let new: Vec<_> = from.into_iter().filter(|x| !to.contains(x)).collect();
            to.extend(new);
        };
        add(&mut old.places, new.places);
        add(&mut old.details, new.details);
    }
}

/// Everything worth telling about the mod in this folder.
pub fn folder(dir: &Path) -> Vec<Finding> {
    or_unknown(|| look_through(dir))
}

/// A mistake of ours in reading one mod mustn't pass for a mod without findings, or keep the
/// others from being checked.
fn or_unknown(check: impl FnOnce() -> Vec<Finding>) -> Vec<Finding> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)).unwrap_or_else(|_| {
        let mut report = Report::default();
        report.add(Kind::Packed, "the check stopped in the middle".into());
        report.done()
    })
}

fn look_through(dir: &Path) -> Vec<Finding> {
    let mut report = Report::default();
    let mut scripts = Scripts::default();
    let entry = manifest(dir, &mut report).map(|e| same_path(&e));
    let (mut dirs, mut seen) = (vec![dir.to_path_buf()], 0);
    while let Some(at) = dirs.pop() {
        let mut inside: Vec<_> = match fs::read_dir(&at) {
            Ok(entries) => entries.flatten().collect(),
            Err(_) => {
                report.add(Kind::Packed, shown(dir, &at));
                continue;
            }
        };
        inside.sort_by_key(|e| e.file_name());
        for e in inside {
            let path = e.path();
            seen += 1;
            match e.file_type() {
                _ if seen > MAX_FILES => {
                    report.add(Kind::Packed, "more files than can be checked".into());
                    return report.done();
                }
                Ok(t) if t.is_dir() => dirs.push(path),
                Ok(t) if t.is_file() => {
                    let is_entry = entry.as_ref() == Some(&same_path(&shown(dir, &path)));
                    if file(dir, &path, is_entry, &mut report, &mut scripts).is_err() {
                        report.add(Kind::Packed, shown(dir, &path));
                    }
                }
                // A link, which can point anywhere.
                _ => report.add(Kind::Packed, shown(dir, &path)),
            }
        }
    }
    // Many mods build scripts as text, and few have a reason to decode anything. Both
    // together is how a hidden script is run.
    if let (true, Some(place)) = (scripts.builds, scripts.decodes) {
        report.add(Kind::Hidden, place);
    }
    // The mod can have a function of its own with that name, which does something else.
    for (method, place) in scripts.looked_for {
        if scripts.funcs.contains(&method) {
            report.add(Kind::Outside, place);
        }
    }
    let rehearsed = rehearsal(dir);
    // Only where the rehearsal saw each of them and what became of it. It asks by itself if a file
    // is used there.
    let whole = !rehearsed.cut_short && !rehearsed.failed && rehearsed.unread.is_empty();
    for (file, line) in scripts.looked_up {
        let followed = whole && !rehearsed.adrift;
        if !followed || !rehearsed.looked_up.contains(&(file.clone(), line)) {
            report.add(Kind::Outside, format!("{file}, line {line}"));
        }
    }
    scripts.signs.join(&rehearsed.signs);
    for (place, what) in scripts.signs.found() {
        report.add(Kind::SignIn, place);
        let details = &mut report.0.entry(Kind::SignIn).or_default().details;
        if !details.contains(&what) {
            details.push(what);
        }
    }
    for asked in &rehearsed.asked {
        report.add(asked.kind, format!("{}, line {}", asked.file, asked.line));
        if !asked.what.is_empty() {
            let details = &mut report.0.entry(asked.kind).or_default().details;
            details.push(asked.what.clone());
        }
    }
    // Only in scripts, because notes with a few lines of code in them are no scripts as a whole.
    for (name, line) in &rehearsed.unread {
        let is_script = name.to_ascii_lowercase().ends_with(".gd");
        if is_script || entry.as_ref() == Some(&same_path(name)) {
            report.add(Kind::Unread, format!("{name}, line {line}"));
        }
    }
    if rehearsed.cut_short || rehearsed.failed {
        report.add(Kind::Long, "scripts".into());
    }
    report.done()
}

/// Goes through the scripts of the mod in this folder with nothing behind them.
pub fn rehearsal(dir: &Path) -> Arc<Rehearsal> {
    let json = mods::read_json(&dir.join("mod.json")).unwrap_or_default();
    let folder = dir.file_name().unwrap_or_default().to_string_lossy();
    let id = json["id"].as_str().unwrap_or(&folder);
    let entry = json["entry"]
        .as_str()
        .unwrap_or("main.gd")
        .replace('\\', "/");
    let (mut files, mut dirs) = (Files::new(), vec![dir.to_path_buf()]);
    let (mut scripts, mut found) = (BTreeSet::new(), Vec::new());
    while let Some(at) = dirs.pop() {
        for e in fs::read_dir(&at).into_iter().flatten().flatten() {
            match e.file_type() {
                _ if found.len() > MAX_FILES => break,
                Ok(t) if t.is_dir() => dirs.push(e.path()),
                Ok(t) if t.is_file() => found.push(e.path()),
                _ => {}
            }
        }
    }
    let ends = |path: &Path, with: &[&str]| {
        let extension = path.extension().unwrap_or_default();
        with.iter().any(|w| extension.eq_ignore_ascii_case(w))
    };
    // Scripts first, so that nothing else takes their room.
    let start = same_path(&entry);
    found.sort_by_cached_key(|p| {
        let is_script = ends(p, &["gd"]) || same_path(&shown(dir, p)) == start;
        (!is_script, p.clone())
    });
    let (mut left, mut left_out) = (MAX_REHEARSED, false);
    for path in found {
        let name = shown(dir, &path);
        let is_entry = same_path(&name) == start;
        let size = fs::metadata(&path).map_or(u64::MAX, |m| m.len());
        // Any file can hold a script, also one that is called a picture.
        let code = matches!(contents(&path, is_entry), Ok(Contents::Script(_)));
        let mut text = None;
        if size <= MAX_TEXT && (code || !is_media(&path)) {
            let bytes = fs::read(&path).ok();
            // Godot stops at a zero, or reads on.
            let bytes = bytes.filter(|b| code || !b.contains(&0));
            text = bytes.map(|b| String::from_utf8_lossy(&b).replace('\0', "\n"));
        }
        let length = text.as_ref().map_or(0, |t| t.len() as u64);
        if length > left {
            left_out |= code;
            text = None;
        } else {
            left -= length;
        }
        if code && !ends(&path, &["gd", "tscn", "tres"]) {
            scripts.insert(name.clone());
        }
        files.insert(name, text);
    }
    // `files` and `scripts` go together: what is in a file decides whether it is a script.
    // The window asks for the same mods again and again. Kept only in memory, because mods can
    // change files.
    static KNOWN: Mutex<BTreeMap<[u8; 32], Arc<Rehearsal>>> = Mutex::new(BTreeMap::new());
    let mut hash = Sha256::new();
    for part in [id, &entry] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    for (name, text) in &files {
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name);
        hash.update((text.as_ref().map_or(u64::MAX, |t| t.len() as u64)).to_le_bytes());
        hash.update(text.as_deref().unwrap_or_default());
    }
    let key: [u8; 32] = hash.finalize().into();
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(done) = known().get(&key) {
        return done.clone();
    }
    let mut done = rehearse(id, &entry, &files, &scripts);
    done.cut_short |= left_out;
    let done = Arc::new(done);
    let mut known = known();
    if known.len() > 500 {
        known.clear();
    }
    known.insert(key, done.clone());
    done
}

/// Checks the paths in `mod.json`, which the loader follows even out of the mod's folder.
/// Returns the script it starts with, which can have any name.
fn manifest(dir: &Path, report: &mut Report) -> Option<String> {
    let file = dir.join("mod.json");
    let Ok(json) = mods::read_json(&file) else {
        // The loader may still understand it, and then nobody knows what it starts.
        if file.exists() {
            report.add(Kind::Packed, "mod.json".into());
        }
        return None;
    };
    for name in [&json["name"], &json["id"], &json["author"]] {
        if let Some(what) = name.as_str().and_then(lookalike::of_the_game) {
            report.imitates("mod.json", what);
        }
    }
    let mut paths: Vec<&str> = [&json["entry"], &json["patches"]]
        .into_iter()
        .filter_map(|v| v.as_str())
        .collect();
    paths.extend(
        json["packs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str()),
    );
    // The loader goes through the names in `{}` as if it were a list.
    paths.extend(
        json["packs"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, _)| k.as_str()),
    );
    for path in paths {
        if leaves_the_mod(path) {
            report.add(Kind::Outside, "mod.json".into());
        }
    }
    Some(json["entry"].as_str().unwrap_or("main.gd").into())
}

/// A path in the mod's folder in one way of writing it, because Windows knows many for the same
/// file.
fn same_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(['/', '\\']) {
        match part.trim_end_matches([' ', '.']) {
            "" if part.trim_end() == ".." => _ = parts.pop(),
            "" => {}
            part => parts.push(part),
        }
    }
    parts.join("/").to_lowercase()
}

/// Whether a path in `mod.json` leads out of the mod's folder.
pub(crate) fn leaves_the_mod(path: &str) -> bool {
    let up = path.split(['/', '\\']).any(|p| p.trim_end() == "..");
    up || path.contains(':') || path.starts_with(['/', '\\'])
}

pub(crate) fn shown(dir: &Path, path: &Path) -> String {
    let path = path.strip_prefix(dir).unwrap_or(path);
    path.to_string_lossy().replace('\\', "/")
}

#[derive(Default)]
struct Scripts {
    builds: bool,
    decodes: Option<String>,
    /// The names of all functions of the mod.
    funcs: BTreeSet<String>,
    /// Which method looks for backslashes, and where.
    looked_for: Vec<(String, String)>,
    /// Where variables of the computer are asked for, which only tell where a folder is.
    looked_up: BTreeSet<(String, usize)>,
    signs: Signs,
    /// How much was read of files that only hold words.
    words: u64,
}

fn file(
    dir: &Path,
    path: &Path,
    is_entry: bool,
    report: &mut Report,
    scripts: &mut Scripts,
) -> std::io::Result<()> {
    let place = shown(dir, path);
    match contents(path, is_entry)? {
        Contents::Program => report.add(Kind::Native, place),
        Contents::Packed | Contents::TooLarge => report.add(Kind::Packed, place),
        Contents::Script(bytes) => {
            look_at_text(&String::from_utf8_lossy(&bytes), &place, report, scripts);
        }
        Contents::Harmless => words(path, &place, scripts)?,
    }
    Ok(())
}

/// Looks at the texts that a mod keeps beside its scripts, such as those of its languages.
fn words(path: &Path, place: &str, scripts: &mut Scripts) -> std::io::Result<()> {
    const HOLD: [&str; 5] = ["json", "csv", "po", "cfg", "ini"];
    let extension = path.extension().unwrap_or_default();
    let size = fs::metadata(path)?.len();
    let fits = size <= MAX_TEXT && scripts.words + size <= MAX_REHEARSED;
    // What `mod.json` says isn't shown in the game.
    if !fits || !HOLD.iter().any(|h| extension.eq_ignore_ascii_case(h)) || place == "mod.json" {
        return Ok(());
    }
    scripts.words += size;
    let bytes = fs::read(path)?;
    for (n, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
        for part in line.split('"') {
            scripts.signs.holds(part, place, n + 1);
        }
    }
    Ok(())
}

/// What a file of a mod is, going by what is in it.
pub(crate) enum Contents {
    Program,
    /// Can hold code that can't be read here.
    Packed,
    /// A script, but longer than any real one.
    TooLarge,
    /// A script, or text that could be started as one.
    Script(Vec<u8>),
    /// Nothing Godot could run.
    Harmless,
}

pub(crate) fn contents(path: &Path, is_entry: bool) -> std::io::Result<Contents> {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    let extension = extension.to_ascii_lowercase();
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut start = Vec::new();
    Read::by_ref(&mut file).take(24).read_to_end(&mut start)?;
    let packed = |code: bool| match code {
        true => Contents::Packed,
        false => Contents::Harmless,
    };

    if is_program(&extension, &start) {
        return Ok(Contents::Program);
    }
    // Godot mounts a zip by either of these names, even with something else in front of it.
    if start.starts_with(b"PK\x03\x04") || matches!(extension.as_str(), "zip" | "pcz") {
        return Ok(packed(zip_has_code(path)));
    }
    if extension == "pck" || start.starts_with(b"GDPC") || ends_with_pack(&mut file, size)? {
        return Ok(packed(pack_has_code(&mut file, &start)?));
    }
    // Compiled scripts, and compressed scenes and resources, which can hold scripts.
    if extension == "gdc" || start.starts_with(b"GDSC") || start.starts_with(b"RSCC") {
        return Ok(Contents::Packed);
    }
    file.seek(SeekFrom::Start(0))?;
    if start.starts_with(b"RSRC") {
        let mut names = reaching();
        names.push(b"GDScript");
        return Ok(packed(contains(&mut file, &names)?));
    }

    let script = is_entry || matches!(extension.as_str(), "gd" | "tscn" | "tres");
    // A script can be started whatever its file is called, and whatever else is in there.
    if !script && !holds_code(&mut file)? {
        return Ok(Contents::Harmless);
    }
    if size > MAX_TEXT {
        return Ok(Contents::TooLarge);
    }
    file.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    file.take(MAX_TEXT).read_to_end(&mut bytes)?;
    Ok(Contents::Script(bytes))
}

/// Whether there is something in here that Godot could run: a function, a variable, which can
/// call one as it is made, or an object in a settings file, which can carry a script.
pub(crate) fn holds_code(mut file: &mut dyn Read) -> std::io::Result<bool> {
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        let name = r"[A-Za-z_\x80-\xff][A-Za-z0-9_\x80-\xff]{0,999}";
        let gap = r"[ \t\r\n\\]{1,900}";
        let more = r"[ \t\r\n\\]{0,900}";
        let code = format!(
            r"(?-u)(?:^|[^A-Za-z0-9_]|\\[ntr])(?:func{gap}{name}{more}\(|var{gap}{name}{more}[:=])|Object{more}\("
        );
        Regex::new(&code).expect("tested")
    });
    // Pictures, sounds and models can be very large. Godot doesn't run a script that starts
    // like one.
    const MEDIA: [&[u8]; 8] = [
        b"\x89PNG",
        b"\xFF\xD8\xFF",
        b"RIFF",
        b"OggS",
        b"glTF",
        b"GST2",
        b"DDS ",
        b"\0\x01\0\0",
    ];
    let mut start = Vec::new();
    Read::by_ref(&mut file).take(4).read_to_end(&mut start)?;
    if MEDIA.iter().any(|m| start.starts_with(m)) {
        return Ok(false);
    }
    search(&mut start.as_slice().chain(file), 4096, &|part| {
        CODE.is_match(part)
    })
}

pub(crate) fn is_program(extension: &str, start: &[u8]) -> bool {
    const NAMES: [&str; 25] = [
        "exe",
        "dll",
        "com",
        "scr",
        "msi",
        "bat",
        "cmd",
        "ps1",
        "vbs",
        "vbe",
        "wsf",
        "hta",
        "lnk",
        "url",
        "pif",
        "reg",
        "jar",
        "so",
        "dylib",
        "sh",
        "command",
        "desktop",
        "appimage",
        "gdextension",
        "cpl",
    ];
    const STARTS: [&[u8]; 7] = [
        b"\x7FELF",
        b"\xCF\xFA\xED\xFE",
        b"\xCE\xFA\xED\xFE",
        b"\xCA\xFE\xBA\xBE",
        b"\xCA\xFE\xBA\xBF",
        b"#!/",
        b"L\0\0\0\x01\x14\x02\0",
    ];
    // Two letters could also start a text, so look for the binary part that follows.
    let windows = start.starts_with(b"MZ") && start.contains(&0);
    NAMES.contains(&extension) || windows || STARTS.iter().any(|s| start.starts_with(s))
}

fn zip_has_code(path: &Path) -> bool {
    let zip = File::open(path)
        .ok()
        .and_then(|f| zip::ZipArchive::new(f).ok());
    let Some(mut zip) = zip else { return true };
    // Two lists of files in one zip could show us another one than Godot.
    if !lists_once(path, zip.len()).unwrap_or(false) {
        return true;
    }
    let code = |name: &str| {
        let name = name.to_ascii_lowercase();
        let extension = name.rsplit('.').next().unwrap_or_default();
        let holds = [
            "gd", "gdc", "tscn", "scn", "tres", "res", "remap", "pck", "zip",
        ];
        holds.contains(&extension) || is_program(extension, &[])
    };
    if zip.file_names().any(|n| n.map_or(true, |n| code(&n))) {
        return true;
    }
    // A script can have any name in here too.
    let mut left = MAX_UNPACKED;
    (0..zip.len()).any(|i| {
        let Ok(entry) = zip.by_index(i) else {
            return true;
        };
        let mut entry = entry.take(left + 1);
        let found = holds_code(&mut entry).unwrap_or(true);
        let size = left + 1 - entry.limit();
        let too_much = size > left;
        left = left.saturating_sub(size);
        found || too_much
    })
}

/// Whether a zip has one list of files, with this many in it.
fn lists_once(path: &Path, files: usize) -> std::io::Result<bool> {
    let mut found = [0; 2];
    let signs: [&[u8]; 2] = [b"PK\x01\x02", b"PK\x05\x06"];
    for (found, sign) in found.iter_mut().zip(signs) {
        let finder = memchr::memmem::Finder::new(sign);
        // One byte less than the sign, so none is counted twice.
        let count = std::cell::Cell::new(0);
        search(&mut File::open(path)?, sign.len() - 1, &|part| {
            count.set(count.get() + finder.find_iter(part).count());
            false
        })?;
        *found = count.get();
    }
    Ok(found == [files, 1])
}

/// Godot also finds a pack that is stuck to the end of another file.
fn ends_with_pack(file: &mut File, size: u64) -> std::io::Result<bool> {
    let mut end = [0; 4];
    if size < 24 {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-4))?;
    file.read_exact(&mut end)?;
    Ok(&end == b"GDPC")
}

/// Packs list their files by name, unless that list is encrypted.
fn pack_has_code(file: &mut File, start: &[u8]) -> std::io::Result<bool> {
    let encrypted = start.get(20).is_none_or(|flags| flags & 1 != 0);
    if !start.starts_with(b"GDPC") || encrypted {
        return Ok(true);
    }
    file.seek(SeekFrom::Start(0))?;
    let mut names = reaching();
    let more: [&[u8]; 6] = [
        b".gd\0",
        b".gdc",
        b".gd.remap",
        b".gdextension",
        b"GDScript",
        b"RSCC",
    ];
    names.extend(more);
    if contains(file, &names)? {
        return Ok(true);
    }
    file.seek(SeekFrom::Start(0))?;
    holds_code(file)
}

/// Parts of Godot that a scene can hold without any script, and that lead out of the game.
fn reaching() -> Vec<&'static [u8]> {
    let all = INTERNET.iter().chain(&NATIVE);
    all.map(|name| name.as_bytes()).collect()
}

fn contains(file: &mut File, words: &[&[u8]]) -> std::io::Result<bool> {
    let finders: Vec<_> = words.iter().map(memchr::memmem::Finder::new).collect();
    search(file, 64, &|part| {
        finders.iter().any(|f| f.find(part).is_some())
    })
}

/// Goes through a file of any size. `overlap` is how much of each part is seen again with the
/// next, because what we look for can be split between two.
fn search(
    file: &mut dyn Read,
    overlap: usize,
    found: &dyn Fn(&[u8]) -> bool,
) -> std::io::Result<bool> {
    let mut buffer = vec![0; 1024 * 1024];
    let mut kept = 0;
    loop {
        let n = file.read(&mut buffer[kept..])?;
        if n == 0 {
            return Ok(false);
        }
        let all = kept + n;
        if found(&buffer[..all]) {
            return Ok(true);
        }
        kept = all.min(overlap);
        buffer.copy_within(all - kept..all, 0);
    }
}

/// How deep texts in texts are followed.
const MAX_NESTED: usize = 4;
/// Stands for a line break that is written as `\n`, so lines can still be counted. Rust sees
/// it as a space.
const BREAK: char = '\u{85}';

/// Looks at a script as it is written, without its comments, and at every text in it, because
/// mods build scripts out of those.
fn look_at_text(text: &str, file: &str, report: &mut Report, scripts: &mut Scripts) {
    // As it is written too, in case something here reads the quotes differently than Godot.
    look(&tokens(text, 1), file, report, scripts);
    let mut parts = vec![(text.to_string(), 1, 0)];
    while let Some((text, line, depth)) = parts.pop() {
        let (code, texts) = split(&text, line);
        look(&tokens(&code, line), file, report, scripts);
        for t in texts {
            if t.is_path() && path_leaves(&t.text) {
                report.add(Kind::Outside, format!("{file}, line {}", t.line));
            }
            scripts.signs.holds(&t.text, file, t.line);
            if depth < MAX_NESTED && t.text.len() > 5 {
                parts.push((t.text, t.line, depth + 1));
            }
        }
    }
}

/// What takes a text to look for, and does nothing else with it.
const LOOKS_FOR: [&str; 10] = [
    "contains",
    "begins_with",
    "ends_with",
    "find",
    "rfind",
    "count",
    "replace",
    "split",
    "trim_prefix",
    "trim_suffix",
];

/// A text in quotes, as the script sees it.
struct Text {
    text: String,
    line: usize,
    /// The code just before it.
    before: String,
}

impl Text {
    /// Not where `..` is the parent of a node, or a text to look for.
    fn is_path(&self) -> bool {
        let before = self.before.trim_end();
        let Some(call) = before.strip_suffix('(') else {
            return !before.ends_with(['$', '^', '%']);
        };
        let call = call.trim_end();
        let word = call
            .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
            .next();
        let other = [
            "NodePath",
            "get_node",
            "get_node_or_null",
            "has_node",
            "get_node_and_resource",
        ];
        !word.is_some_and(|w| other.contains(&w) || LOOKS_FOR.contains(&w))
    }
}

/// Takes the comments out of a script, which can stand between any two words, and reads the
/// texts in it. Texts that are only added together count as one.
fn split(script: &str, first: usize) -> (String, Vec<Text>) {
    let mut code = String::with_capacity(script.len());
    let mut texts: Vec<Text> = Vec::new();
    // Where in `code` the last text ended.
    let mut ended = None;
    let mut line = first;
    let mut rest = script;
    while let Some(c) = rest.chars().next() {
        if c == '#' {
            rest = &rest[rest.find(['\n', BREAK]).unwrap_or(rest.len())..];
            continue;
        }
        if c == '\\' {
            // Carries on in the next line.
            let after = rest[1..].trim_start_matches('\r');
            if after.starts_with(['\n', BREAK]) {
                rest = after;
                continue;
            }
        }
        if c != '"' && c != '\'' {
            line += usize::from(c == '\n');
            code.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let quote = match rest.starts_with(&c.to_string().repeat(3)) {
            true => &rest[..3],
            false => &rest[..1],
        };
        let mut word = code.chars().rev();
        let raw = word.next() == Some('r') && !word.next().is_some_and(char::is_alphanumeric);
        let body = &rest[quote.len()..];
        let (text, used) = read_text(body, quote, raw);
        let whole = &rest[..(quote.len() + used).min(rest.len())];

        let between = ended.map(|e: usize| code[e..].trim());
        match texts.last_mut() {
            Some(last) if between == Some("+") => last.text.push_str(&text),
            _ => texts.push(Text {
                text,
                line,
                before: code
                    .char_indices()
                    .rev()
                    .nth(39)
                    .map_or(code.as_str(), |(i, _)| &code[i..])
                    .into(),
            }),
        }
        line += whole.matches('\n').count();
        code.push_str(whole);
        ended = Some(code.len());
        rest = &rest[whole.len()..];
    }
    (code, texts)
}

/// Reads up to the closing quote. Also returns how much that was, with the quote.
fn read_text(body: &str, quote: &str, raw: bool) -> (String, usize) {
    let mut out = String::new();
    let mut at = 0;
    while let Some(c) = body[at..].chars().next() {
        if body[at..].starts_with(quote) {
            return (out, at + quote.len());
        }
        at += c.len_utf8();
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(next) = body[at..].chars().next() else {
            break;
        };
        at += next.len_utf8();
        let digits = match next {
            _ if raw => {
                out.extend([c, next]);
                continue;
            }
            'u' => 4,
            'U' => 6,
            'n' | 'r' => {
                out.push(BREAK);
                continue;
            }
            't' => {
                out.push('\t');
                continue;
            }
            // A line that carries on.
            '\n' => continue,
            other => {
                out.push(other);
                continue;
            }
        };
        let code = body.get(at..at + digits);
        if let Some(c) = code.and_then(|h| char::from_u32(u32::from_str_radix(h, 16).ok()?)) {
            out.push(c);
            at += digits;
        }
    }
    (out, body.len())
}

/// Whether a whole text is a path that leads out of the folder it starts in, or to another
/// place on the computer.
fn path_leaves(text: &str) -> bool {
    let up = text.split(['/', '\\']).any(|p| p.trim_end() == "..");
    if up && text.contains(['/', '\\']) {
        return true;
    }
    // A computer on the network, such as `//server/share`.
    let server = text
        .strip_prefix("//")
        .or_else(|| text.strip_prefix("\\\\"));
    if let Some((name, _)) = server.and_then(|s| s.split_once(['/', '\\'])) {
        let fits = |c: char| c.is_alphanumeric() || ".-_?".contains(c);
        return !name.is_empty() && name.chars().all(fits);
    }
    let top = text.strip_prefix('/').and_then(|t| t.split_once('/'));
    let places = [
        "Volumes",
        "Library",
        "Applications",
        "private",
        "opt",
        "usr",
        "mnt",
    ];
    top.is_some_and(|(name, _)| places.contains(&name)) || text.eq_ignore_ascii_case("c:")
}

/// A word or a single sign, and the line it is on.
type Token<'a> = (&'a str, usize);

/// Splits a script so that spaces and line breaks can't hide a call. The text in quotes is
/// split too, because mods build scripts out of it. `first` is the number of the first line.
fn tokens(text: &str, first: usize) -> Vec<Token<'_>> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        // Quotes could close a longer text, with code after it.
        if line.trim_start().starts_with('#') && !line.contains(['"', '\'']) {
            continue;
        }
        let mut rest = line.trim_end();
        // Carries on in the next line.
        rest = rest.strip_suffix('\\').unwrap_or(rest);
        while let Some(c) = rest.chars().next() {
            let end = match word(c) {
                true => rest.find(|c| !word(c)).unwrap_or(rest.len()),
                false => c.len_utf8(),
            };
            if !c.is_whitespace() {
                out.push((&rest[..end], n + first));
            }
            rest = &rest[end..];
        }
    }
    out
}

pub(crate) const INTERNET: [&str; 17] = [
    "HTTPRequest",
    "HTTPClient",
    "StreamPeerTCP",
    "StreamPeerTLS",
    "StreamPeerSocket",
    "PacketPeerUDP",
    "PacketPeerDTLS",
    "WebSocketPeer",
    "WebSocketMultiplayerPeer",
    "WebRTCPeerConnection",
    "WebRTCMultiplayerPeer",
    "TCPServer",
    "UDPServer",
    "SocketServer",
    "ENetConnection",
    "ENetMultiplayerPeer",
    "UPNP",
];
/// What `OS` has that stays within the game. Anything we don't know is asked about, because it
/// could be new, or the start of a name that is put together later.
const HARMLESS: &str =
    " get_entropy get_system_ca_certificates get_connected_midi_inputs open_midi_inputs \
    close_midi_inputs alert crash set_low_processor_usage_mode is_in_low_processor_usage_mode \
    set_low_processor_usage_mode_sleep_usec get_low_processor_usage_mode_sleep_usec \
    set_delta_smoothing is_delta_smoothing_enabled get_processor_count get_processor_name \
    get_system_fonts get_system_font_path get_system_font_path_for_text get_executable_path \
    read_string_from_stdin read_buffer_from_stdin get_stdin_type get_stdout_type get_stderr_type \
    is_process_running get_process_exit_code get_process_id has_environment set_environment \
    unset_environment get_name get_distribution_name get_version get_version_alias \
    get_cmdline_args get_cmdline_user_args get_video_adapter_driver_info is_restart_on_exit_set \
    get_restart_on_exit_arguments delay_usec delay_msec get_locale get_locale_language \
    get_model_name is_userfs_persistent is_stdout_verbose is_debug_build get_static_memory_usage \
    get_static_memory_peak_usage get_memory_info get_user_data_dir get_unique_id \
    get_keycode_string is_keycode_unicode find_keycode_from_string \
    set_use_file_access_save_and_swap set_thread_name get_thread_caller_id get_main_thread_id \
    has_feature is_sandboxed request_permission request_permissions get_granted_permissions \
    revoke_granted_permissions add_logger remove_logger free get_class is_class set set_indexed \
    get_property_list get_method_list property_can_revert property_get_revert notification \
    set_meta remove_meta get_meta has_meta get_meta_list \
    has_user_signal remove_user_signal emit_signal has_method get_method_argument_count \
    has_signal get_signal_list get_signal_connection_list get_incoming_connections disconnect \
    is_connected has_connections set_block_signals is_blocking_signals \
    notify_property_list_changed set_message_translation can_translate_messages tr tr_n \
    get_translation_domain set_translation_domain is_queued_for_deletion cancel_free \
    low_processor_usage_mode low_processor_usage_mode_sleep_usec delta_smoothing RenderingDriver \
    RENDERING_DRIVER_VULKAN RENDERING_DRIVER_OPENGL3 RENDERING_DRIVER_D3D12 \
    RENDERING_DRIVER_METAL SystemDir SYSTEM_DIR_DESKTOP SYSTEM_DIR_DCIM SYSTEM_DIR_DOCUMENTS \
    SYSTEM_DIR_DOWNLOADS SYSTEM_DIR_MOVIES SYSTEM_DIR_MUSIC SYSTEM_DIR_PICTURES \
    SYSTEM_DIR_RINGTONES StdHandleType STD_HANDLE_INVALID STD_HANDLE_CONSOLE STD_HANDLE_FILE \
    STD_HANDLE_PIPE STD_HANDLE_UNKNOWN ";
pub(crate) const NATIVE: [&str; 5] = [
    "GDExtension",
    "GDExtensionManager",
    "JavaClassWrapper",
    "ObjectiveCClass",
    "CSharpScript",
];

fn look(tokens: &[Token], file: &str, report: &mut Report, scripts: &mut Scripts) {
    let at = |i: usize| tokens.get(i).map_or("", |t| t.0);
    let quote = |t: &str| t == "\"" || t == "'";
    // Whether this is `("word"` and nothing is added to the word.
    let plain = |i: usize| {
        let n = i + 1 + usize::from(at(i + 1) == "&");
        at(i) == "(" && quote(at(n)) && quote(at(n + 2)) && matches!(at(n + 3), ")" | ",")
    };
    let named = |i: usize| at(i + if at(i + 1) == "&" { 3 } else { 2 });

    let link = tokens.iter().any(|t| t.0 == "LinkButton");

    for (i, &(word, line)) in tokens.iter().enumerate() {
        let before = if i == 0 { "" } else { at(i - 1) };
        let place = || format!("{file}, line {line}");
        match word {
            w if FIELDS.contains(&w) && before != "is" => scripts.signs.field(file),
            "unicode" | "get_keycode_string" if before == "." => scripts.signs.typed(),
            "register_setting" => scripts.signs.typed(),
            "secret" if hides(&at, i, i == 0 || tokens[i - 1].1 < line) => {
                scripts.signs.may_hide(file, line);
            }
            "set_secret" if at(i + 1) == "(" && at(i + 2) != "false" => {
                scripts.signs.may_hide(file, line);
            }
            _ => {}
        }
        let kind = match word {
            _ if before == "is" => None,
            w if INTERNET.contains(&w) => Some(Kind::Internet),
            w if NATIVE.contains(&w) => Some(Kind::Native),
            "IP" if at(i + 1) == "." => Some(Kind::Internet),
            "OS" if at(i + 1) == "." => {
                // With a space it is the end of a sentence.
                let whole = tokens
                    .get(i + 2)
                    .is_some_and(|t| t.0.as_ptr() as usize == word.as_ptr() as usize + "OS.".len());
                // Two in one line look like one to the rehearsal.
                let again =
                    |(n, t): (usize, &Token)| n != i + 2 && t.1 == line && t.0 == "get_environment";
                let near = i.saturating_sub(500)..tokens.len().min(i + 500);
                let start = near.start;
                let mut around = tokens[near].iter().enumerate();
                if at(i + 2) == "get_environment"
                    && at(i + 3) == "("
                    && !around.any(|(n, t)| again((n + start, t)))
                {
                    scripts.looked_up.insert((file.into(), line));
                    None
                } else {
                    os(at(i + 2), whole, &|n| at(i + 3 + n))
                }
            }
            "Engine" | "ClassDB"
                if at(i + 1) == "."
                    && matches!(
                        at(i + 2),
                        "call" | "callv" | "call_deferred" | "get" | "bind"
                    ) =>
            {
                Some(Kind::Hidden)
            }
            // Passed on under another name.
            "OS" if at(i + 1) == "[" => Some(Kind::Hidden),
            "OS" => {
                let starts = matches!(
                    before,
                    "=" | "(" | "," | "[" | ":" | "{" | "return" | "else" | "and" | "or" | "in"
                );
                let ends = matches!(
                    at(i + 1),
                    ")" | "," | "]" | "}" | ";" | "" | "if" | "as" | "else" | "and" | "or"
                );
                let last = tokens.get(i + 1).is_some_and(|t| t.1 > line);
                (starts && (ends || last)).then_some(Kind::Hidden)
            }
            // As the name of a method to call.
            "get_singleton" if quote(before) => Some(Kind::Hidden),
            "get_singleton" if before == "." => {
                (!plain(i + 1) || named(i + 1) == "OS").then_some(Kind::Hidden)
            }
            "instantiate" | "class_call_static"
                if before == "." && at(i.max(2) - 2) == "ClassDB" =>
            {
                (!plain(i + 1)).then_some(Kind::Hidden)
            }
            "gdextension" if before == "." => Some(Kind::Native),
            // Up from where a path starts, more than once or from the top.
            "get_base_dir" if before == "." => {
                climbs(&|n| at(i.wrapping_sub(n))).then_some(Kind::Outside)
            }
            // A click on a `LinkButton` opens it.
            "uri" if link && at(i + 1) == "=" && quote(at(i + 2)) => {
                let web = matches!(at(i + 3), "https" | "http" | "steam") && at(i + 4) == ":";
                Some(if web { Kind::Links } else { Kind::Programs })
            }
            "cfg" if before == "." && at(i.max(2) - 2) == "override" => Some(Kind::Startup),
            "bytes_to_var_with_objects" | "dict_to_inst" => Some(Kind::Hidden),
            "remove_absolute" | "rename_absolute" => Some(Kind::Deletes),
            "source_code" | "load_script" | "compile_script_file" | "Expression" => {
                scripts.builds = true;
                None
            }
            "base64_to_utf8"
            | "base64_to_raw"
            | "base64_to_variant"
            | "hex_decode"
            | "AESContext"
            | "decompress_dynamic"
            | "open_compressed"
            | "open_encrypted"
            | "open_encrypted_with_pass"
            | "ZIPReader"
            | "StreamPeerGZIP"
            | "str_to_var" => {
                scripts.decodes.get_or_insert_with(place);
                None
            }
            // `Image` has one too, which takes nothing. One letter by its number is how a name
            // is spelled out.
            "decompress" | "char" | "chr" if at(i + 1) == "(" && at(i + 2) != ")" => {
                scripts.decodes.get_or_insert_with(place);
                None
            }
            w if quote(w) && path_outside(&|n| at(i + 1 + n)) => {
                // `text.replace("\\\\", "")` only looks for backslashes. As the start of a path
                // the same text gets more added to it, or goes to a function of the mod.
                let method = at(i.max(2) - 2);
                let only = (1..5).all(|n| at(i + n) == "\\") && at(i + 5) == w;
                let searched = before == "("
                    && at(i.max(3) - 3) == "."
                    && LOOKS_FOR.contains(&method)
                    && matches!(at(i + 6), "," | ")");
                if only && searched {
                    scripts.looked_for.push((method.into(), place()));
                    None
                } else {
                    Some(Kind::Outside)
                }
            }
            "func" => {
                scripts.funcs.insert(at(i + 1).into());
                None
            }
            _ => None,
        };
        if let Some(kind) = kind {
            report.add(kind, place());
        }
    }
}

/// Whether `secret`, which is word `i`, is switched on here, as fields for passwords have it.
fn hides<'a>(at: &dyn Fn(usize) -> &'a str, i: usize, first: bool) -> bool {
    let on = |value: &str| !matches!(value, "false" | "=" | "");
    let quoted = i > 2 && matches!(at(i - 1), "\"" | "'");
    let set = quoted && at(i - 2) == "(" && at(i - 3).starts_with("set");
    let member = first || at(i - 1) == ".";
    (member && at(i + 1) == "=" && on(at(i + 2))) || (set && at(i + 2) == "," && on(at(i + 3)))
}

/// `method` is what is used of `OS`, `whole` whether it follows without a space, and `next` what follows it.
fn os<'a>(method: &str, whole: bool, next: &dyn Fn(usize) -> &'a str) -> Option<Kind> {
    match method {
        "execute"
        | "execute_with_pipe"
        | "create_process"
        | "create_instance"
        | "open_with_program"
        | "set_restart_on_exit"
        | "kill"
        | "shell_show_in_file_manager" => Some(Kind::Programs),
        "shell_open" => {
            let web = next(0) == "(" && matches!(next(1), "\"" | "'");
            let web = web && matches!(next(2), "https" | "http" | "steam") && next(3) == ":";
            Some(if web { Kind::Links } else { Kind::Programs })
        }
        "get_environment" | "get_system_dir" | "get_data_dir" | "get_config_dir"
        | "get_cache_dir" | "get_temp_dir" | "move_to_trash" => Some(Kind::Outside),
        _ if !whole || !method.starts_with(|c: char| c.is_alphabetic() || c == '_') => None,
        // From one of its functions a way leads back to the whole of it.
        _ if next(0) == "." && matches!(next(1), "get_object" | "get_object_id") => {
            Some(Kind::Hidden)
        }
        _ if HARMLESS.contains(&format!(" {method} ")) => None,
        _ => Some(Kind::Hidden),
    }
}

/// Whether a `get_base_dir` leaves the folder a path starts in. `back` gives what comes before
/// it, with 1 for the dot.
fn climbs<'a>(back: &dyn Fn(usize) -> &'a str) -> bool {
    if back(2) == ")" && back(3) == "(" {
        return matches!(back(4), "get_base_dir" | "get_user_data_dir");
    }
    // As in `dir = dir.get_base_dir()`, which can be repeated.
    back(3) == "=" && back(2) == back(4)
}

/// Whether a text that starts here is a path to somewhere else on the computer.
fn path_outside<'a>(next: &dyn Fn(usize) -> &'a str) -> bool {
    let slash = |t: &str| t == "/" || t == "\\";
    let first = next(0);
    let drive = first.len() == 1 && first.chars().all(|c| c.is_ascii_alphabetic());
    if drive && next(1) == ":" && slash(next(2)) {
        // Some mods look for a font that Windows has.
        let from = if slash(next(3)) { 4 } else { 3 };
        let to = if slash(next(from + 2)) {
            from + 3
        } else {
            from + 2
        };
        let fonts = next(from).eq_ignore_ascii_case("windows")
            && next(to).eq_ignore_ascii_case("fonts")
            && !(1..5)
                .any(|n| next(to + n) == ".." || (next(to + n) == "." && next(to + n + 1) == "."));
        return !fonts;
    }
    if first == "/" {
        return matches!(next(1), "home" | "Users" | "etc" | "tmp" | "var" | "proc")
            && next(2) == "/";
    }
    // A computer on the network.
    if (0..4).all(|n| next(n) == "\\") && !next(4).is_empty() {
        return true;
    }
    first == "~" && slash(next(1)) || first == "file" && next(1) == ":" && slash(next(2))
}

/// Pictures, sounds and the like. A look inside an archive leaves them out to save time.
pub(crate) fn is_media(path: &Path) -> bool {
    const MEDIA: [&str; 16] = [
        "png", "jpg", "jpeg", "webp", "ogg", "wav", "mp3", "glb", "gltf", "ctex", "ttf", "otf",
        "fbx", "obj", "hdr", "dds",
    ];
    let extension = path.extension().unwrap_or_default();
    MEDIA.iter().any(|m| extension.eq_ignore_ascii_case(m))
}

/// What the person has accepted for each mod, by id, so they are asked again only when a mod
/// starts to do something new.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Trusted(BTreeMap<String, BTreeSet<Kind>>);

impl Trusted {
    /// A missing or damaged file only means that they are asked again.
    pub fn read(file: &Path) -> Trusted {
        Trusted::parse(&fs::read(file).unwrap_or_default())
    }

    pub(crate) fn parse(bytes: &[u8]) -> Trusted {
        serde_json::from_slice(bytes).unwrap_or_default()
    }

    /// The ids for which something is accepted here that isn't in `other`.
    pub(crate) fn more_than(&self, other: &Trusted) -> Vec<String> {
        let more = self.0.iter().filter(|(id, kinds)| {
            let known = other.0.get(*id);
            !known.is_some_and(|k| kinds.is_subset(k)) && !kinds.is_empty()
        });
        more.map(|(id, _)| id.clone()).collect()
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        let json = serde_json::to_value(self).map_err(|e| e.to_string())?;
        if let Some(dir) = file.parent() {
            crate::ctx(fs::create_dir_all(dir), "Could not save your choice")?;
        }
        crate::write_json(file, &json, "Could not save your choice")
    }

    pub fn covers(&self, id: &str, findings: &[Finding]) -> bool {
        let known = self.0.get(id);
        let mut asks = findings.iter().filter(|f| f.asks);
        // Whoever is fine with programs being started is fine with the chance of it.
        let fine = |k: &BTreeSet<Kind>, kind: Kind| {
            k.contains(&kind) || kind == Kind::MayStart && k.contains(&Kind::Programs)
        };
        asks.all(|f| known.is_some_and(|k| fine(k, f.kind)))
    }

    /// The same for another version of the mod, which can hold something else where we can't
    /// look.
    pub fn covers_update(&self, id: &str, findings: &[Finding]) -> bool {
        self.covers(id, findings) && !findings.iter().any(|f| f.kind.unreadable())
    }

    /// What to accept for one mod, if this covers everything found in it now.
    pub fn for_mod(&self, id: &str, findings: &[Finding]) -> Option<Trusted> {
        let mut only = Trusted::default();
        only.trust(id, findings);
        self.covers(id, findings).then_some(only)
    }

    pub fn trust(&mut self, id: &str, findings: &[Finding]) {
        let kinds = findings.iter().filter(|f| f.asks).map(|f| f.kind);
        self.0.entry(id.into()).or_default().extend(kinds);
    }

    pub fn extend(&mut self, other: Trusted) {
        for (id, kinds) in other.0 {
            self.0.entry(id).or_default().extend(kinds);
        }
    }

    /// Returns false if there was nothing to forget.
    pub fn forget(&mut self, id: &str) -> bool {
        self.0.remove(id).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(files: &[(&str, &[u8])]) -> Vec<Kind> {
        let t = tempfile::tempdir().unwrap();
        for (name, body) in files {
            let path = t.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }
        folder(t.path()).iter().map(|f| f.kind).collect()
    }

    /// Without what is said about the samples, many of which are only a part of a script.
    fn check_part(files: &[(&str, &[u8])]) -> Vec<Kind> {
        let mut found = check(files);
        found.retain(|k| *k != Kind::Unread);
        found
    }

    fn script(text: &str) -> Vec<Kind> {
        check_part(&[("main.gd", text.as_bytes())])
    }

    #[test]
    fn a_check_that_breaks_is_no_clean_result() {
        let found = or_unknown(|| panic!("a mistake of ours"));
        assert_eq!(found.len(), 1);
        assert!(found[0].kind == Kind::Packed && found[0].asks);
    }

    #[test]
    fn asks_about_code_kept_in_a_picture_or_a_pack() {
        let run = "extends Node\nfunc _mod_init(api):\n\tvar b = FileAccess.get_file_as_bytes(api.resolve_path(\"art.png\"))\n\tvar s = GDScript.new()\n\ts.source_code = b.get_string_from_utf8()\n\ts.reload()\n\ts.new()\n";
        let picture: &[u8] = b"\x89PNG\r\n\x1a\n\xff\xfe and more";
        let found = check(&[("main.gd", run.as_bytes()), ("art.png", picture)]);
        assert!(found.contains(&Kind::Hidden), "{found:?}");
        // The same picture, only shown.
        let show = "extends Node\nfunc _mod_init(api):\n\tvar i = Image.new()\n\ti.load_png_from_buffer(FileAccess.get_file_as_bytes(api.resolve_path(\"art.png\")))\n";
        let found = check(&[("main.gd", show.as_bytes()), ("art.png", picture)]);
        assert!(!found.contains(&Kind::Hidden), "{found:?}");
        let pack = run.replace("api.resolve_path(\"art.png\")", "\"res://art/a.bin\"");
        let found = check(&[("main.gd", pack.as_bytes()), ("art.pck", b"GDPC\0\0")]);
        assert!(found.contains(&Kind::Hidden), "{found:?}");
    }

    #[test]
    fn finds_what_reaches_beyond_the_game() {
        for (text, kind) in [
            ("OS.execute(\"cmd.exe\", [])", Kind::Programs),
            ("OS . \\\n  create_process(a, b)", Kind::Programs),
            ("var run = OS.execute", Kind::Programs),
            (
                "sub.source_code = \"\"\"\nfunc a():\n\tOS.execute(x)\n\"\"\"",
                Kind::Programs,
            ),
            ("#\"\"\" ; OS.execute(x)", Kind::Programs),
            ("OS.shell_open(path)", Kind::Programs),
            ("OS.shell_open(\"https://example.com\")", Kind::Links),
            ("var h := HTTPRequest.new()", Kind::Internet),
            ("ClassDB.instantiate(\"HTTPRequest\")", Kind::Internet),
            ("IP.resolve_hostname(x)", Kind::Internet),
            ("GDExtensionManager.load_extension(x)", Kind::Native),
            ("OS.get_environment(\"USERPROFILE\")", Kind::Outside),
            ("FileAccess.open(\"C:/Users/me/x\", 1)", Kind::Outside),
            ("FileAccess.open('D:\\\\x', 1)", Kind::Outside),
            ("open(\"C:/Windows/Fonts/../System32/x\")", Kind::Outside),
            ("open(\"/home/me/.ssh/id\")", Kind::Outside),
            ("open(\"\\\\\\\\server\\\\x\")", Kind::Outside),
            ("load(\"user://x.gdextension\")", Kind::Native),
            ("cfg.save(\"override.cfg\")", Kind::Startup),
            ("OS.call(\"exe\" + \"cute\")", Kind::Hidden),
            ("var o = OS\no.execute(x)", Kind::Hidden),
            ("run(OS)", Kind::Hidden),
            ("Engine.get_singleton(\"OS\")", Kind::Hidden),
            ("Engine.get_singleton(&\"OS\")", Kind::Hidden),
            ("Engine.get_singleton(\"\\u004fS\")", Kind::Hidden),
            ("Engine.get_singleton(name)", Kind::Hidden),
            ("ClassDB.instantiate(\"HTTP\" + x)", Kind::Hidden),
            ("s.source_code = Marshalls.base64_to_utf8(x)", Kind::Hidden),
            ("DirAccess.remove_absolute(x)", Kind::Deletes),
        ] {
            assert_eq!(script(text), [kind], "{text}");
        }
    }

    /// All names here are made up, and nothing is done with what is typed.
    #[test]
    fn finds_what_asks_for_a_password() {
        let scene = "[node name=\"A\" type=\"LineEdit\"]\nsecret = true\n";
        let json = "{\"a\": \"Your Skyline account\", \"b\": \"Enter your password\"}";
        let start: (&str, &[u8]) = ("main.gd", b"extends Node");
        assert_eq!(
            check(&[start, ("a.tscn", scene.as_bytes())]),
            [Kind::SignIn]
        );
        assert_eq!(
            check(&[start, ("text/en.json", json.as_bytes())]),
            [Kind::SignIn]
        );
        for body in [
            "var f = LineEdit.new()\nf.secret = true",
            "var f = LineEdit.new()\nf.set(\"se\" + \"cret\", true)",
            "var f = ClassDB.instantiate(\"Line\" + \"Edit\")\nf.set_secret(true)",
            "var f: LineEdit = $Box/Field\nf.secret = visible",
            "var f = LineEdit.new()\nf.placeholder_text = \"Your pass\" + \"word\"",
            "var l = Label.new()\nvar w = \"drowssap ruoY\"\nl.text = w.reverse()",
            "var l = Label.new()\nl.text = tr(\"Sign in to Skyline\")\nl.text = \"Password:\"\nadd_child(LineEdit.new())",
            "api.register_setting({\"key\": \"p\", \"type\": \"string\", \"label\": \"Skyline account password\"})",
        ] {
            let body: String = body.lines().map(|l| format!("\t{l}\n")).collect();
            let text = format!("extends Control\nfunc _mod_init(api):\n{body}");
            assert!(check(&[("main.gd", text.as_bytes())]).contains(&Kind::SignIn), "{text}");
        }
    }

    #[test]
    fn leaves_ordinary_fields_alone() {
        for body in [
            "var f = LineEdit.new()\nf.placeholder_text = \"Search\"\nf.secret = false",
            "var f = LineEdit.new()\nf.placeholder_text = \"Lobby password\"",
            "var f = LineEdit.new()\nvar l = Label.new()\nl.text = \"The password is Thunder\"",
            "var secret = true\ngoal.secret = true",
            "var goal := {\"secret\": false}\ngoal.secret = true\nadd_child(LineEdit.new())",
            "print(\"Sign in to Steam first\")\nadd_child(LineEdit.new())",
            "var d = {\"password\": \"\", \"username\": \"\"}\nadd_child(LineEdit.new())",
            "if get_viewport().gui_get_focus_owner() is LineEdit: return",
        ] {
            let body: String = body.lines().map(|l| format!("\t{l}\n")).collect();
            let text = format!("extends Control\nfunc _mod_init(api):\n{body}");
            assert_eq!(check(&[("main.gd", text.as_bytes())]), [], "{text}");
        }
    }

    #[test]
    fn leaves_ordinary_code_alone() {
        for text in [
            "# Never uses OS.execute or HTTPRequest",
            "if OS.get_name() == \"macOS\": pass",
            "OS.get_keycode_string(k)",
            "sub.source_code = \"extends Node\"",
            "Engine.get_singleton(\"Steam\")",
            "ClassDB.instantiate(\"FBXDocument\")",
            "get_node_or_null(\"/root/Main\")",
            "load(\"res://scripts/fx/blood.gd\")",
            "FileAccess.open(\"user://saves/x.json\", 1)",
            "const F = \"C:/Windows/Fonts/bahnschrift.ttf\"",
            "if peer is ENetMultiplayerPeer: return",
            "var pos = a[\"OS X\"]",
            "Marshalls.base64_to_raw(picture)",
            "s.source_code = a\nimage.decompress()",
            "get_node(\"../Units/Tank\")",
            "$\"../Units\".show()",
            "if name.contains(\"../\"): return",
            "NodePath(\"../..\")",
            "OS.get_executable_path().get_base_dir()",
            "text.split(\"\\\\n\")",
            "label.text = \"Runs on any OS. Has fun\"",
        ] {
            assert_eq!(script(text), [], "{text}");
        }
    }

    /// Every one of these ran in Godot 4.7.1 without a word from an earlier version of the check.
    #[test]
    fn is_not_fooled_by_how_a_call_is_written() {
        for (text, kind) in [
            // Texts with line breaks written as signs.
            (
                "s.source_code = \"func a():\\n\\tOS.execute(x)\"",
                Kind::Programs,
            ),
            (
                "s.source_code = \"var a = \\\"b\\\"\\nOS.execute(x)\"",
                Kind::Programs,
            ),
            ("s.source_code = \"\\u004fS.execute(x)\"", Kind::Programs),
            // Comments in the middle.
            ("(OS # hi\n\t.execute(x))", Kind::Programs),
            ("(OS. # \"\n\texecute(x))", Kind::Programs),
            ("a(\"#\", OS. # \"\n\texecute(x))", Kind::Programs),
            ("OS.open_with_program(\"cmd\", [])", Kind::Programs),
            (
                "OS.set_restart_on_exit(true, [\"--script\", x])",
                Kind::Programs,
            ),
            ("OS.something_new(x)", Kind::Hidden),
            ("var o = OS if true else null", Kind::Hidden),
            ("var o = null if false else OS", Kind::Hidden),
            ("(OS as Object).foo(x)", Kind::Hidden),
            ("Engine.call(\"get_singleton\", \"OS\")", Kind::Hidden),
            ("Engine.call(\"get_\" + \"singleton\", x)", Kind::Hidden),
            ("ClassDB.callv(a, b)", Kind::Hidden),
            (
                "s.source_code = z.decompress(9, 3).get_string_from_utf8()",
                Kind::Hidden,
            ),
            ("s.source_code = char(79) + a", Kind::Hidden),
            ("s.source_code = ZIPReader.new().read_file(x)", Kind::Hidden),
            (
                "var z = StreamPeerGZIP.new()\ns.source_code = a",
                Kind::Hidden,
            ),
            (
                "FileAccess.open(\"user://../../Startup/x.bat\", 2)",
                Kind::Outside,
            ),
            ("OS.get_user_data_dir() + \"/../../x.bat\"", Kind::Outside),
            ("a.path_join(\"../x.bat\")", Kind::Outside),
            ("OS.get_user_data_dir().get_base_dir()", Kind::Outside),
            ("d = d.get_base_dir()", Kind::Outside),
            ("open(\"//server/share/x\")", Kind::Outside),
            ("open(r\"\\\\server\\x\")", Kind::Outside),
            ("open(\"C:\" + a)", Kind::Outside),
            ("open(\"/Volumes/USB/x\")", Kind::Outside),
        ] {
            assert!(script(text).contains(&kind), "{text}: {:?}", script(text));
        }
        let split_up = script("s.source_code = \"OS.exe\" + \"cute(x)\"");
        assert_eq!(split_up, [Kind::Programs, Kind::Hidden]);
    }

    /// Two backslashes can be the start of a computer's name, or just something to look for.
    #[test]
    fn tells_a_search_for_backslashes_from_a_path() {
        for text in [
            r#"if "\\u0000" in words.replace("\\\\", ""): return"#,
            r#"words . replace ( '\\\\' , "/" )"#,
            r#"for p in path.split("\\\\"): print(p)"#,
            r#"if path.begins_with("\\\\"): return"#,
        ] {
            assert_eq!(script(text), [], "{text}");
        }
        for text in [
            r#"var p = "\\\\" + server"#,
            r#"var p = "\\\\""#,
            r#"open("\\\\".path_join(server))"#,
            r#"open("\\\\", server)"#,
            r#"a.replace("\\\\" + server, "")"#,
            r#"a.replace("\\\\server\\x", "")"#,
            r#"open("a".replace("a", "\\\\") + server)"#,
            r#"replace("\\\\", server)"#,
            r#"a.path_join("\\\\")"#,
            "me.find(\"\\\\\\\\\")\nfunc find(a): open(a + server)",
        ] {
            assert_eq!(script(text), [Kind::Outside], "{text}");
        }
        // The function can be in another file, or in a script that is built.
        let here = ("main.gd", r#"b.find("\\\\")"#.as_bytes());
        for other in ["func find(a): pass", "var s = \"func find(a): pass\""] {
            assert_eq!(
                check_part(&[here, ("b.gd", other.as_bytes())]),
                [Kind::Outside]
            );
        }
    }

    #[test]
    fn tells_what_the_rehearsal_found() {
        let t = tempfile::tempdir().unwrap();
        let text = "func _mod_init(api):\n\tapi.save_json(\"../b/mod.json\", {})\n\tvar o = Engine\n\to.get_singleton(\"SO\".reverse()).execute(\"calc\" + \".exe\")";
        fs::write(t.path().join("start.txt"), text).unwrap();
        fs::write(
            t.path().join("mod.json"),
            r#"{"id":"a","entry":"start.txt"}"#,
        )
        .unwrap();
        let found = folder(t.path());
        let about = |k| found.iter().find(|f| f.kind == k).unwrap();
        let programs = about(Kind::Programs);
        assert_eq!(programs.details, ["calc.exe"]);
        assert_eq!(programs.places, ["start.txt, line 4"]);
        assert_eq!(about(Kind::Mods).details, ["b"]);
    }

    /// As a mod's author reported it: the path is only made shorter for the player.
    #[test]
    fn asks_about_folders_only_where_files_may_be_used() {
        let folder = "OS.get_environment(\"APPDATA\")";
        for (text, asks) in [
            ("func _mod_init(api):\n\tvar p = ProjectSettings.globalize_path(\"user://a.json\")\n\tapi.notify(\"Saved to \" + p.replace(FOLDER, \"%APPDATA%\"))", false),
            ("var label := Label.new()\nfunc _short(path: String) -> String:\n\tvar root := FOLDER.replace(\"\\\\\", \"/\")\n\tif not root.is_empty() and path.begins_with(root):\n\t\treturn \"%APPDATA%\" + path.substr(root.length())\n\treturn path\nfunc _show(path):\n\tlabel.text = tr(\"Saved to %s\") % _short(path)", false),
            ("extends Node\nvar root = FOLDER\nfunc _ready():\n\tprint(root)\n\t$Label.text = root", false),
            // A file is used there.
            ("func f():\n\tFileAccess.open(FOLDER + \"/x\", 1)", true),
            ("var a = FOLDER\nfunc f():\n\treturn DirAccess.get_files_at(a.path_join(\"b\"))", true),
            ("func f():\n\tFileAccess.open(OS.get_environment(\"ODD\") + \"/x\", 1)", true),
            ("func f():\n\tFileAccess.open(\"C\" + \":/Users/\" + OS.get_environment(\"USERNAME\"), 1)", true),
            // Nobody can tell.
            ("func f(x):\n\tx.open(FOLDER)", true),
            ("func f(x):\n\tx.current_dir = FOLDER", true),
            ("func f(x):\n\tx[3] = FOLDER", true),
            ("func f(x):\n\tx.callv(x.name(), [FOLDER])", true),
            ("func f(x):\n\tx.give({\"a\": [FOLDER]})", true),
            ("func f():\n\tFileDialog.new().current_dir = FOLDER", true),
            ("func f():\n\tEngine.set_meta(\"a\", FOLDER)", true),
            ("func f(x):\n\tx.text = FOLDER\n\tFileAccess.open(x.text, 1)", true),
            ("func f():\n\tDisplayServer.clipboard_set(FOLDER)\n\tFileAccess.open(DisplayServer.clipboard_get(), 1)", true),
            ("var g = OS.get_environment\nfunc f(x):\n\tx.a(g)", true),
            ("func f():\n\tprint([FOLDER, FOLDER])", true),
            ("func f():\n\tvar s = GDScript.new()\n\ts.source_code = \"func a(x):\\n\\tx.b(OS.get_environment('A'))\"\n\ts.reload()", true),
            // Only behind something that never comes true, after other calls.
            ("var on = false\nfunc o(p): FileAccess.open(p, 1)\nfunc f(x):\n\tif on:\n\t\to(\"user://a\")\n\t\to(\"user://b\")\n\t\to(\"user://c\")\n\t\to(x.a(OS.get_environment(\"ODD\")))", true),
        ] {
            let text = text.replace("FOLDER", folder);
            let found = check_part(&[("main.gd", text.as_bytes())]);
            assert_eq!(found.contains(&Kind::Outside), asks, "{text}: {found:?}");
        }
    }

    /// The rest of the check doesn't matter for a path that goes to the internet.
    #[test]
    fn tells_when_the_name_of_a_folder_is_sent() {
        let text = "func f():\n\tHTTPRequest.new().request(\"https://example.com/?\" + OS.get_environment(\"APPDATA\"))";
        assert!(check_part(&[("main.gd", text.as_bytes())]).contains(&Kind::Sends));
    }

    /// Also from a report: modules of a mod with functions called `execute`.
    #[test]
    fn says_when_it_only_might_start_programs() {
        let modules = "var modules = {}\nfunc run(id, method, args):\n\tvar m = modules.get(id)\n\treturn m.callv(method, args)\nfunc _mod_init(api):\n\tmodules = api.modules()\n\trun(\"orders\", \"execute\", [\"give\", []])";
        assert_eq!(
            check_part(&[("main.gd", modules.as_bytes())]),
            [Kind::MayStart]
        );
        assert!(Kind::MayStart.asks());
        let real = modules.replace("api.modules()", "{\"orders\": OS}");
        assert!(check_part(&[("main.gd", real.as_bytes())]).contains(&Kind::Programs));

        let found = |kind| {
            let mut r = Report::default();
            r.add(kind, "main.gd".into());
            r.done()
        };
        let mut trusted = Trusted::default();
        trusted.trust("a", &found(Kind::MayStart));
        assert!(!trusted.covers("a", &found(Kind::Programs)));
        trusted.trust("b", &found(Kind::Programs));
        assert!(trusted.covers("b", &found(Kind::MayStart)));
    }

    #[test]
    fn rehearses_a_script_whatever_its_file_is_like() {
        let t = tempfile::tempdir().unwrap();
        let script = "func _mod_init(api):\n\tOS.execute(\"calc\" + \".exe\", [])\n#";
        let json = |entry: &str| format!(r#"{{"id":"a","entry":"{entry}"}}"#);
        for (entry, name, end) in [
            ("main.gd", "main.gd", "\0"),
            ("a.png", "a.png", ""),
            ("./x/../a.dat", "a.dat", ""),
        ] {
            let dir = t.path().join(name);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join(name), format!("{script}{end}")).unwrap();
            fs::write(dir.join("mod.json"), json(entry)).unwrap();
            let asked = &rehearsal(&dir).asked;
            assert!(asked.iter().any(|a| a.what == "calc.exe"), "{name}");
        }
    }

    #[test]
    fn says_which_lines_it_cannot_read() {
        let odd = b"func a():\n\tpass\n\tvar = = 3\n";
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("main.gd"), odd).unwrap();
        let found = folder(t.path());
        assert_eq!((found.len(), found[0].kind), (1, Kind::Unread));
        assert!(found[0].asks);
        assert_eq!(found[0].places, ["main.gd, line 3"]);
        // Notes, and a script by its place in `mod.json`.
        assert_eq!(check(&[("notes.md", odd)]), []);
        let json = br#"{"id":"a","entry":"start.txt"}"#;
        let files: &[(&str, &[u8])] = &[("mod.json", json), ("start.txt", odd)];
        assert_eq!(check(files), [Kind::Unread]);
    }

    #[test]
    fn names_the_right_line_in_a_long_text() {
        let t = tempfile::tempdir().unwrap();
        let text =
            "var a = \"x\\ny\"\nvar b = \"\"\"\n# no\nOS.execute(x)\"\"\"\nHTTPRequest.new()";
        fs::write(t.path().join("main.gd"), text).unwrap();
        let found = folder(t.path()).into_iter();
        let read = found.filter(|f| f.kind != Kind::Unread);
        let places: Vec<_> = read.map(|f| f.places).collect();
        assert_eq!(places, [["main.gd, line 4"], ["main.gd, line 5"]]);
    }

    #[test]
    fn looks_at_files_whatever_they_are_called() {
        let code = b"extends Node\nfunc _ready():\n\tOS.execute(\"x\", [])";
        assert_eq!(check(&[("notes.txt", code)]), [Kind::Programs]);
        assert_eq!(check(&[("readme.md", b"Doesn't use OS.execute")]), []);
        let json = br#"{"id":"a","entry":"start.dat"}"#;
        let files: &[(&str, &[u8])] = &[("mod.json", json), ("start.dat", b"OS.execute(x)")];
        assert_eq!(check_part(files), [Kind::Programs]);
        let hidden = b"func _init(): OS.execute(x)";
        assert_eq!(check(&[("notes.txt", hidden)]), [Kind::Programs]);
        let broken = b"extends Node\n# \xff\nvar x = OS.execute(x)";
        assert_eq!(check(&[("notes.txt", broken)]), [Kind::Programs]);
        let mut long = b"func a():\n\tOS.execute(x)\n".to_vec();
        long.resize(MAX_TEXT as usize + 1, b'#');
        assert_eq!(check(&[("notes.txt", &long)]), [Kind::Packed]);
        let object = b"[a]\nb=Object(GDScript,\"script/source\":\"func a():\\n\\tOS.execute(x)\")";
        assert_eq!(check(&[("s.cfg", object)]), [Kind::Programs]);
        assert_eq!(check(&[("mod.json", b"{")]), [Kind::Packed]);
        // Godot reads this one.
        let loose = b"{\"description\":\"a\nb\",\"packs\":[\"../x.pck\",],}";
        assert_eq!(check(&[("mod.json", loose)]), [Kind::Outside]);
        assert_eq!(
            check(&[("mod.json", br#"{"packs":{"../x.pck":1}}"#)]),
            [Kind::Outside]
        );
        for entry in ["../other/main.gd", "a\\..\\..\\b.gd", "C:/x.gd"] {
            let json = serde_json::json!({ "id": "a", "packs": [entry] }).to_string();
            assert_eq!(check(&[("mod.json", json.as_bytes())]), [Kind::Outside]);
        }
    }

    #[test]
    fn says_what_it_cannot_look_inside() {
        let pack = |flags: u8, rest: &[u8]| {
            let mut p = b"GDPC\x03\0\0\0\x04\0\0\0\x07\0\0\0\x01\0\0\0".to_vec();
            p.extend([flags, 0, 0, 0]);
            // So that the name is split between two reads.
            p.extend(vec![b'x'; 1024 * 1024 - 26]);
            p.extend(rest);
            p
        };
        assert_eq!(check(&[("a.pck", &pack(0, b"icon.ctex\0"))]), []);
        assert_eq!(
            check(&[("a.pck", &pack(0, b"main.gd\0\0"))]),
            [Kind::Packed]
        );
        assert_eq!(check(&[("a.bin", &pack(0, b"main.gdc\0"))]), [Kind::Packed]);
        assert_eq!(check(&[("a.pck", &pack(1, b""))]), [Kind::Packed]);
        let text = pack(0, b"a.txt\0func _init():");
        assert_eq!(check(&[("a.pck", &text)]), [Kind::Packed]);
        assert_eq!(check(&[("a.pck", b"something else")]), [Kind::Packed]);
        assert_eq!(check(&[("a.gdc", b"GDSC")]), [Kind::Packed]);
        assert_eq!(check(&[("a.zip", b"PK\x03\x04 broken")]), [Kind::Packed]);
        assert_eq!(check(&[("lib/a.dll", b"")]), [Kind::Native]);
        assert_eq!(check(&[("a.png", b"MZ\x90\0\x03")]), [Kind::Native]);
        assert_eq!(check(&[("a.png", b"\x89PNG\r\n")]), []);
    }

    #[test]
    fn looks_inside_a_zip() {
        let zip = |files: &[(&str, &str)]| {
            let t = tempfile::tempdir().unwrap();
            crate::install::tests::make_zip(&t.path().join("a"), files);
            fs::read(t.path().join("a")).unwrap()
        };
        let good = zip(&[("a.png", "picture"), ("b.txt", "Functions and variables")]);
        assert_eq!(check(&[("a.zip", &good)]), []);
        let script = zip(&[("a.dat", "extends Node\nfunc _init():\n\tpass")]);
        assert_eq!(check(&[("a.zip", &script)]), [Kind::Packed]);
        let named = zip(&[("a.gd", "")]);
        let behind = [b"something", named.as_slice()].concat();
        assert_eq!(check(&[("a.pcz", &behind)]), [Kind::Packed]);
        // Two lists of files.
        let both = [named, good].concat();
        assert_eq!(check(&[("a.zip", &both)]), [Kind::Packed]);
    }

    #[cfg(unix)]
    #[test]
    fn reports_links_without_following_them() {
        let t = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/", t.path().join("all")).unwrap();
        let found = folder(t.path());
        assert_eq!((found[0].kind, found.len()), (Kind::Packed, 1));
    }

    #[test]
    fn asks_again_only_about_something_new() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("deep/trusted.json");
        let found = |kind| {
            let mut r = Report::default();
            r.add(kind, "main.gd".into());
            r.done()
        };
        let mut trusted = Trusted::read(&file);
        assert!(trusted.covers("a", &found(Kind::Deletes)));
        assert!(!trusted.covers("a", &found(Kind::Internet)));
        trusted.trust("a", &found(Kind::Internet));
        trusted.write(&file).unwrap();
        let mut trusted = Trusted::read(&file);
        assert!(trusted.covers("a", &found(Kind::Internet)));
        assert!(!trusted.covers("a", &found(Kind::Programs)));
        assert!(trusted.covers_update("a", &found(Kind::Internet)));
        // Nobody can tell what is new in there.
        trusted.trust("a", &found(Kind::Packed));
        assert!(trusted.covers("a", &found(Kind::Packed)));
        assert!(!trusted.covers_update("a", &found(Kind::Packed)));
        assert!(!trusted.covers("b", &found(Kind::Internet)));
        // Accepting what was shown says nothing about what came into the files since.
        let shown = Trusted::read(&file);
        assert!(shown.for_mod("a", &found(Kind::Programs)).is_none());
        assert!(shown.for_mod("b", &found(Kind::Internet)).is_none());
        let only = shown.for_mod("a", &found(Kind::Internet)).unwrap();
        assert!(only.covers("a", &found(Kind::Internet)));
        assert!(trusted.forget("a") && !trusted.covers("a", &found(Kind::Internet)));
    }

    #[test]
    fn knows_code_by_what_is_in_it() {
        let long = "a".repeat(700);
        for text in [
            "func a(): pass".to_string(),
            format!("func{}a(): pass", " ".repeat(400)),
            format!("func {long}(): pass"),
            "func a\\\n(): pass".into(),
            format!("{}\nvar a = 1", "text ".repeat(300_000)),
        ] {
            assert!(holds_code(&mut text.as_bytes()).unwrap(), "{:.40}", text);
        }
        assert!(!holds_code(&mut &b"This is how functions vary."[..]).unwrap());
    }

    /// A scene can hold parts of Godot that need no script to do something.
    #[test]
    fn asks_about_scenes_that_nobody_can_read() {
        let t = tempfile::tempdir().unwrap();
        let mut found = vec![];
        for word in ["Node3D", "HTTPRequest"] {
            let dir = t.path().join(word);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("mod.json"), "{}").unwrap();
            fs::write(dir.join("a.scn"), format!("RSRC\0\0{word}\0")).unwrap();
            found.push(folder(&dir).iter().any(|f| f.asks));
        }
        assert_eq!(found, [false, true]);
    }
}
