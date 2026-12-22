//! Looks through a mod's files, before it is added, for things that reach beyond the game.
//!
//! Mods are scripts that run with the same access to the computer as the game, and nothing
//! here changes that. This only reads the files, so the person can decide with open eyes. It
//! finds what careless mods and simple malware do. Someone who sets out to hide a call can
//! still get past it, so finding nothing must never be shown as "safe".

use crate::{mods, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAX_TEXT: u64 = 4 * 1024 * 1024;
const MAX_FILES: usize = 50_000;
/// Places named for one finding.
const MAX_PLACES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Loader,
    Programs,
    Native,
    Internet,
    Outside,
    Startup,
    Hidden,
    Packed,
    Links,
    Deletes,
}

impl Kind {
    /// Worth asking about. The rest is common in harmless mods, and only shown.
    pub fn asks(self) -> bool {
        !matches!(self, Kind::Links | Kind::Deletes)
    }

    fn text(self) -> &'static str {
        match self {
            Kind::Loader => "Is not a version of DefiladeSE this app knows. It contains program code, which can't be checked",
            Kind::Programs => "Can start programs or open files on your computer",
            Kind::Native => "Contains program files, which can't be checked",
            Kind::Internet => "Can connect to the internet",
            Kind::Outside => "Can use files outside the game's folders",
            Kind::Startup => "Can change how the game starts, even without mods",
            Kind::Hidden => "Has code that hides what it does",
            Kind::Packed => "Contains files this check can't look inside",
            Kind::Links => "Can open web pages in your browser",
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
}

#[derive(Default)]
struct Report(BTreeMap<Kind, Vec<String>>);

impl Report {
    fn add(&mut self, kind: Kind, place: String) {
        let places = self.0.entry(kind).or_default();
        if places.len() < MAX_PLACES && !places.contains(&place) {
            places.push(place);
        }
    }

    fn done(self) -> Vec<Finding> {
        let finding = |(kind, places): (Kind, _)| Finding {
            kind,
            asks: kind.asks(),
            text: kind.text(),
            places,
        };
        self.0.into_iter().map(finding).collect()
    }
}

pub(crate) fn unknown_loader(file: &str) -> Vec<Finding> {
    let mut report = Report::default();
    report.add(Kind::Loader, file.into());
    report.done()
}

/// Everything worth telling about the mod in this folder.
pub fn folder(dir: &Path) -> Vec<Finding> {
    let mut report = Report::default();
    let mut scripts = Scripts::default();
    let entry = manifest(dir, &mut report);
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
                    let is_entry = entry.as_ref() == Some(&path);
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
    report.done()
}

/// Checks the paths in `mod.json`, which the loader follows even out of the mod's folder.
/// Returns the script it starts with, which can have any name.
fn manifest(dir: &Path, report: &mut Report) -> Option<std::path::PathBuf> {
    let json = mods::read_json(&dir.join("mod.json")).ok()?;
    let packs = json["packs"].as_array().into_iter().flatten();
    for path in packs
        .chain([&json["entry"], &json["patches"]])
        .filter_map(|v| v.as_str())
    {
        let up = path.split(['/', '\\']).any(|p| p.trim_end() == "..");
        if up || path.contains(':') || path.starts_with(['/', '\\']) {
            report.add(Kind::Outside, "mod.json".into());
        }
    }
    Some(dir.join(json["entry"].as_str().unwrap_or("main.gd")))
}

fn shown(dir: &Path, path: &Path) -> String {
    let path = path.strip_prefix(dir).unwrap_or(path);
    path.to_string_lossy().replace('\\', "/")
}

#[derive(Default)]
struct Scripts {
    builds: bool,
    decodes: Option<String>,
}

fn file(
    dir: &Path,
    path: &Path,
    is_entry: bool,
    report: &mut Report,
    scripts: &mut Scripts,
) -> std::io::Result<()> {
    let place = shown(dir, path);
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    let extension = extension.to_ascii_lowercase();
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut start = Vec::new();
    Read::by_ref(&mut file).take(24).read_to_end(&mut start)?;

    if is_program(&extension, &start) {
        report.add(Kind::Native, place);
        return Ok(());
    }
    if start.starts_with(b"PK\x03\x04") || extension == "zip" {
        if zip_has_code(path) {
            report.add(Kind::Packed, place);
        }
        return Ok(());
    }
    if extension == "pck" || start.starts_with(b"GDPC") || ends_with_pack(&mut file, size)? {
        if pack_has_code(&mut file, &start)? {
            report.add(Kind::Packed, place);
        }
        return Ok(());
    }
    // Compiled scripts, and compressed scenes and resources, which can hold scripts.
    if extension == "gdc" || start.starts_with(b"GDSC") || start.starts_with(b"RSCC") {
        report.add(Kind::Packed, place);
        return Ok(());
    }
    file.seek(SeekFrom::Start(0))?;
    if start.starts_with(b"RSRC") {
        if contains(&mut file, &[b"GDScript"])? {
            report.add(Kind::Packed, place);
        }
        return Ok(());
    }

    let script = is_entry || matches!(extension.as_str(), "gd" | "tscn" | "tres");
    if size > MAX_TEXT {
        // Pictures, sounds and models are often this large.
        if script {
            report.add(Kind::Packed, place);
        }
        return Ok(());
    }
    let mut bytes = Vec::new();
    file.take(MAX_TEXT).read_to_end(&mut bytes)?;
    if !script && std::str::from_utf8(&bytes).is_err() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&bytes);
    let tokens = tokens(&text);
    // A script can be started whatever its file is called.
    let has = |word: &str| tokens.iter().any(|t| t.0 == word);
    if script || (has("func") && (has("extends") || has("var"))) {
        look(&tokens, &place, report, scripts);
    }
    Ok(())
}

fn is_program(extension: &str, start: &[u8]) -> bool {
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
    let Some(zip) = zip else { return true };
    let code = |name: &str| {
        let name = name.to_ascii_lowercase();
        let extension = name.rsplit('.').next().unwrap_or_default();
        let holds = [
            "gd", "gdc", "tscn", "scn", "tres", "res", "remap", "pck", "zip",
        ];
        holds.contains(&extension) || is_program(extension, &[])
    };
    let found = zip.file_names().any(|n| n.map_or(true, |n| code(&n)));
    found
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
    contains(
        file,
        &[
            b".gd\0",
            b".gdc",
            b".gd.remap",
            b".gdextension",
            b"GDScript",
            b"RSCC",
        ],
    )
}

fn contains(file: &mut File, words: &[&[u8]]) -> std::io::Result<bool> {
    const OVERLAP: usize = 16;
    let finders: Vec<_> = words.iter().map(memchr::memmem::Finder::new).collect();
    let mut buffer = vec![0; 1024 * 1024];
    let mut kept = 0;
    loop {
        let n = file.read(&mut buffer[kept..])?;
        if n == 0 {
            return Ok(false);
        }
        let all = kept + n;
        if finders.iter().any(|f| f.find(&buffer[..all]).is_some()) {
            return Ok(true);
        }
        // A word can be split between two reads.
        kept = all.min(OVERLAP);
        buffer.copy_within(all - kept..all, 0);
    }
}

/// A word or a single sign, and the line it is on.
type Token<'a> = (&'a str, usize);

/// Splits a script so that spaces and line breaks can't hide a call. The text in quotes is
/// split too, because mods build scripts out of it.
fn tokens(text: &str) -> Vec<Token<'_>> {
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
                out.push((&rest[..end], n + 1));
            }
            rest = &rest[end..];
        }
    }
    out
}

const INTERNET: [&str; 17] = [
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
const NATIVE: [&str; 5] = [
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

    for (i, &(word, line)) in tokens.iter().enumerate() {
        let before = if i == 0 { "" } else { at(i - 1) };
        let place = || format!("{file}, line {line}");
        let kind = match word {
            _ if before == "is" => None,
            w if INTERNET.contains(&w) => Some(Kind::Internet),
            w if NATIVE.contains(&w) => Some(Kind::Native),
            "IP" if at(i + 1) == "." => Some(Kind::Internet),
            "OS" if at(i + 1) == "." => os(at(i + 2), &|n| at(i + 3 + n)),
            // Passed on under another name.
            "OS" if at(i + 1) == "[" => Some(Kind::Hidden),
            "OS" if matches!(before, "=" | "(" | "," | "[" | ":" | "return") => {
                let ends = matches!(at(i + 1), ")" | "," | "]" | "}" | ";" | "");
                let last = tokens.get(i + 1).is_some_and(|t| t.1 > line);
                (ends || last).then_some(Kind::Hidden)
            }
            "get_singleton" if before == "." => {
                (!plain(i + 1) || named(i + 1) == "OS").then_some(Kind::Hidden)
            }
            "instantiate" | "class_call_static"
                if before == "." && at(i.max(2) - 2) == "ClassDB" =>
            {
                (!plain(i + 1)).then_some(Kind::Hidden)
            }
            "gdextension" if before == "." => Some(Kind::Native),
            "cfg" if before == "." && at(i.max(2) - 2) == "override" => Some(Kind::Startup),
            "bytes_to_var_with_objects" | "dict_to_inst" => Some(Kind::Hidden),
            "remove_absolute" | "rename_absolute" => Some(Kind::Deletes),
            "source_code" | "load_script" | "compile_script_file" | "Expression" => {
                scripts.builds = true;
                None
            }
            "base64_to_utf8" | "base64_to_raw" | "base64_to_variant" | "hex_decode"
            | "AESContext" => {
                scripts.decodes.get_or_insert_with(place);
                None
            }
            w if quote(w) => path_outside(&|n| at(i + 1 + n)).then_some(Kind::Outside),
            _ => None,
        };
        if let Some(kind) = kind {
            report.add(kind, place());
        }
    }
}

/// `method` is what is used of `OS`, and `next` what follows it.
fn os<'a>(method: &str, next: &dyn Fn(usize) -> &'a str) -> Option<Kind> {
    match method {
        "execute"
        | "execute_with_pipe"
        | "create_process"
        | "create_instance"
        | "kill"
        | "shell_show_in_file_manager" => Some(Kind::Programs),
        "shell_open" => {
            let web = next(0) == "(" && matches!(next(1), "\"" | "'");
            let web = web && matches!(next(2), "https" | "http" | "steam") && next(3) == ":";
            Some(if web { Kind::Links } else { Kind::Programs })
        }
        "get_environment" | "get_system_dir" | "get_data_dir" | "get_config_dir"
        | "get_cache_dir" | "get_temp_dir" | "move_to_trash" => Some(Kind::Outside),
        "call" | "callv" | "call_deferred" | "get" | "bind" => Some(Kind::Hidden),
        _ => None,
    }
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
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Trusted(BTreeMap<String, BTreeSet<Kind>>);

impl Trusted {
    /// A missing or damaged file only means that they are asked again.
    pub fn read(file: &Path) -> Trusted {
        let bytes = fs::read(file).unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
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
        asks.all(|f| known.is_some_and(|k| k.contains(&f.kind)))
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

    fn script(text: &str) -> Vec<Kind> {
        check(&[("main.gd", text.as_bytes())])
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
        ] {
            assert_eq!(script(text), [], "{text}");
        }
    }

    #[test]
    fn looks_at_files_whatever_they_are_called() {
        let code = b"extends Node\nfunc _ready():\n\tOS.execute(\"x\", [])";
        assert_eq!(check(&[("notes.txt", code)]), [Kind::Programs]);
        assert_eq!(check(&[("readme.md", b"Doesn't use OS.execute")]), []);
        let json = br#"{"id":"a","entry":"start.dat"}"#;
        let files: &[(&str, &[u8])] = &[("mod.json", json), ("start.dat", b"OS.execute(x)")];
        assert_eq!(check(files), [Kind::Programs]);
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
        assert_eq!(check(&[("a.pck", b"something else")]), [Kind::Packed]);
        assert_eq!(check(&[("a.gdc", b"GDSC")]), [Kind::Packed]);
        assert_eq!(check(&[("a.zip", b"PK\x03\x04 broken")]), [Kind::Packed]);
        assert_eq!(check(&[("lib/a.dll", b"")]), [Kind::Native]);
        assert_eq!(check(&[("a.png", b"MZ\x90\0\x03")]), [Kind::Native]);
        assert_eq!(check(&[("a.png", b"\x89PNG\r\n")]), []);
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
        assert!(!trusted.covers("b", &found(Kind::Internet)));
        assert!(trusted.forget("a") && !trusted.covers("a", &found(Kind::Internet)));
    }
}
