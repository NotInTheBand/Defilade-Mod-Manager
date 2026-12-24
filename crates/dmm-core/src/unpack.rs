//! Unpacks .zip, .7z and .rar files. Archives come from strangers, so every name goes through
//! `safe_path` whatever the format, links are refused, and sizes and memory are capped.

use crate::{ctx, Result};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Says which files to write, by their path inside the archive.
type Want<'a> = &'a dyn Fn(&Path) -> bool;

pub(crate) const MAX_FILES: usize = 50_000;
/// Folders in folders, and letters in a whole name. Real mods stay far below both, and Windows
/// has trouble with longer ones anyway.
const MAX_DEPTH: usize = 32;
const MAX_NAME: usize = 1000;
pub(crate) const MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// 7z and RAR files choose how much memory unpacking takes.
const MAX_MEMORY: u64 = 1024 * 1024 * 1024;

const TOO_MANY: &str = "The archive has too many files";
const TOO_LARGE: &str = "The archive is too large when unpacked";
const LINKS: &str = "The archive contains links, which are not supported";
const PASSWORD: &str =
    "The archive has a password. Unpack it yourself, then zip the mod's folder without one.";

/// Goes by the file's first bytes, because downloads are sometimes misnamed.
pub(crate) fn unpack(archive: &Path, to: &Path) -> Result<()> {
    unpack_some(archive, to, &|_| true, MAX_BYTES)
}

/// Makes every folder, but only writes the files that `want` picks, up to `max` bytes. For a
/// look inside.
pub(crate) fn unpack_some(archive: &Path, to: &Path, want: Want, max: u64) -> Result<()> {
    match format(archive)? {
        Format::SevenZ => unpack_7z(archive, to, want, max),
        Format::Rar => unpack_rar(archive, to, want, max),
        Format::Zip => unpack_zip(archive, to, want, max),
    }
}

enum Format {
    Zip,
    SevenZ,
    Rar,
}

fn open(archive: &Path) -> Result<File> {
    use std::io::ErrorKind::{NotFound, PermissionDenied};
    File::open(archive).map_err(|e| match e.kind() {
        NotFound => "This file isn't there any more. Was it moved or deleted?".into(),
        // Windows says 32 while another program holds it, such as a virus scanner.
        PermissionDenied => {
            "Another program may still be using this file. Try again in a moment.".into()
        }
        _ if cfg!(windows) && e.raw_os_error() == Some(32) => {
            "Another program is still using this file. Try again in a moment.".into()
        }
        _ => format!("Could not open the file: {e}"),
    })
}

fn format(archive: &Path) -> Result<Format> {
    let mut start = Vec::new();
    let file = open(archive)?;
    ctx(
        file.take(8).read_to_end(&mut start),
        "Could not read the file",
    )?;
    Ok(if start.starts_with(b"7z\xBC\xAF\x27\x1C") {
        Format::SevenZ
    } else if start.starts_with(b"Rar!\x1A\x07") {
        Format::Rar
    } else {
        Format::Zip
    })
}

/// Whether an archive has a file with such a name, without unpacking anything. For telling mods
/// from other downloads, so whatever can't be read counts as no.
pub(crate) fn has_file(archive: &Path, wanted: &dyn Fn(&str) -> bool) -> bool {
    let is_wanted = |path: &str| wanted(path.rsplit(['/', '\\']).next().unwrap_or_default());
    match format(archive) {
        Ok(Format::Zip) => {
            let zip = File::open(archive).ok();
            let zip = zip.and_then(|f| zip::ZipArchive::new(f).ok());
            zip.is_some_and(|z| z.file_names().any(|n| n.is_ok_and(|n| is_wanted(&n))))
        }
        Ok(Format::SevenZ) => {
            use sevenz_rust2::{ArchiveReader, Password};
            let memory = (MAX_MEMORY / 1024) as usize;
            let file = File::open(archive).ok();
            let reader = file.and_then(|f| {
                ArchiveReader::new_with_memory_limit(f, Password::empty(), memory).ok()
            });
            reader.is_some_and(|r| r.archive().files.iter().any(|f| is_wanted(f.name())))
        }
        Ok(Format::Rar) => {
            let rar = rars::ArchiveReader::read_path_with_options(archive, rar_options());
            rar.is_ok_and(|rar| {
                let encoding = rar.detect_legacy_name_encoding();
                rar.members().any(|m| {
                    let name = m.decoded_name(encoding);
                    name.is_ok_and(|n| is_wanted(&String::from_utf8_lossy(&n)))
                })
            })
        }
        Err(_) => false,
    }
}

fn rar_options<'a>() -> rars::ArchiveReadOptions<'a> {
    rars::ArchiveReadOptions::new()
        // Allow for the few headers that aren't files.
        .with_max_header_count(MAX_FILES as u64 + 100)
        .with_max_header_bytes(64 * 1024 * 1024)
        .with_max_rar50_dictionary_bytes(MAX_MEMORY)
        .with_max_total_output_bytes(MAX_BYTES)
}

/// Counts what an archive puts on the disk, before it does. A single name can stand for
/// thousands of folders, so those count too.
#[derive(Default)]
struct Names(HashSet<PathBuf>);

impl Names {
    fn add(&mut self, path: &Path) -> Result<()> {
        for p in path.ancestors() {
            if !self.0.insert(p.into()) {
                break;
            }
        }
        match self.0.len() > MAX_FILES {
            true => Err(TOO_MANY.into()),
            false => Ok(()),
        }
    }
}

/// Where an entry goes below the unpacking folder. Applies Windows' rules everywhere, so an
/// archive is treated the same on every system.
pub(crate) fn safe_path(name: &str) -> Result<PathBuf> {
    let bad = || format!("The archive has a file with an unsafe name: {name:?}");
    if name.starts_with(['/', '\\']) {
        return Err(bad());
    }
    if name.len() > MAX_NAME {
        return Err("The archive has a file with a name that is too long".into());
    }
    let mut path = PathBuf::new();
    for part in name.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        // Windows ignores dots and spaces at the end, so ".. " could also mean "..". A colon
        // names a drive or a hidden stream.
        let only_dots = part.trim_end_matches(['.', ' ']).is_empty();
        if only_dots || part.contains(':') || part.contains(char::is_control) || is_device(part) {
            return Err(bad());
        }
        path.push(part);
    }
    if path.components().count() > MAX_DEPTH {
        return Err("The archive has too many folders inside each other".into());
    }
    Ok(path)
}

/// Whether a mod has this file. The name is the mod's own text, so it is never looked for
/// outside the mod: on Windows, only looking for `\\server\file` already signs in there.
pub(crate) fn holds(dir: &Path, file: &str) -> bool {
    safe_path(file).is_ok_and(|p| dir.join(p).is_file())
}

/// Whether every system can make a folder with exactly this name.
pub(crate) fn is_safe_name(name: &str) -> bool {
    safe_path(name).is_ok_and(|p| p == Path::new(name))
        && !name.contains(['/', '\\', '<', '>', '"', '|', '?', '*'])
        && !name.ends_with(['.', ' '])
}

/// Windows opens a device, not a file, for names like `NUL` or `com1.txt`.
fn is_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let port = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || port.is_some_and(|n| {
        let mut n = n.chars();
        matches!(
            (n.next(), n.next()),
            (Some('0'..='9' | '¹' | '²' | '³'), None)
        )
    })
}

fn create(out: &Path) -> std::io::Result<File> {
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    File::create(out)
}

fn make_parent(out: &Path) -> Result<()> {
    let parent = out.parent().map_or(Ok(()), fs::create_dir_all);
    ctx(parent, "Could not unpack")
}

/// Copies a mod that is already unpacked, under the same limits as an archive.
pub(crate) fn copy_in(from: &Path, to: &Path) -> Result<()> {
    copy_some(from, to, &mut { MAX_FILES }, &mut { MAX_BYTES })
}

fn copy_some(from: &Path, to: &Path, files: &mut usize, left: &mut u64) -> Result<()> {
    let read = "Could not read the folder";
    ctx(fs::create_dir_all(to), "Could not copy")?;
    for e in ctx(fs::read_dir(from), read)? {
        let e = ctx(e, read)?;
        *files = files
            .checked_sub(1)
            .ok_or("The folder has too many files")?;
        let (kind, out) = (ctx(e.file_type(), read)?, to.join(e.file_name()));
        if kind.is_dir() {
            copy_some(&e.path(), &out, files, left)?;
        } else if kind.is_file() {
            write(&out, &mut ctx(File::open(e.path()), read)?, left)?;
        } else {
            return Err("The folder contains links, which are not supported".into());
        }
    }
    Ok(())
}

/// A download that arrived with holes only shows while it is read.
fn copied(result: std::io::Result<u64>) -> Result<u64> {
    use std::io::ErrorKind::{InvalidData, InvalidInput, Other, UnexpectedEof};
    match result {
        Err(e) if matches!(e.kind(), InvalidData | InvalidInput | Other | UnexpectedEof) => Err(
            format!("The file is damaged. Try downloading it again. ({e})"),
        ),
        result => ctx(result, "Could not unpack"),
    }
}

/// Writes one file and takes its size off `left`. Counts real bytes; the size an archive
/// states can be false.
fn write(out: &Path, from: &mut dyn Read, left: &mut u64) -> Result<()> {
    let mut file = ctx(create(out), "Could not unpack")?;
    let n = copied(std::io::copy(&mut from.take(*left + 1), &mut file))?;
    *left = left.checked_sub(n).ok_or(TOO_LARGE)?;
    Ok(())
}

fn unpack_zip(archive: &Path, to: &Path, want: Want, max: u64) -> Result<()> {
    let bad = |e: zip::result::ZipError| {
        format!("This isn't a complete .zip, .7z or .rar file. Try downloading it again. ({e})")
    };
    let file = open(archive)?;
    let mut zip = zip::ZipArchive::new(file).map_err(bad)?;
    if zip.len() > MAX_FILES {
        return Err(TOO_MANY.into());
    }
    let mut names = Names::default();
    for name in zip.file_names() {
        names.add(&safe_path(&name.map_err(bad)?)?)?;
    }
    let mut left = max;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(bad)?;
        let path = safe_path(&entry.name().map_err(bad)?)?;
        let out = to.join(&path);
        if entry.is_dir() {
            ctx(fs::create_dir_all(&out), "Could not unpack")?;
        } else if entry.is_symlink() {
            return Err(LINKS.into());
        } else if want(&path) {
            write(&out, &mut entry, &mut left)?;
        } else {
            make_parent(&out)?;
        }
    }
    Ok(())
}

fn unpack_7z(archive: &Path, to: &Path, want: Want, max: u64) -> Result<()> {
    use sevenz_rust2::{ArchiveReader, Error, Password};
    let bad = |e: Error| match e {
        Error::PasswordRequired | Error::MaybeBadPassword(_) => PASSWORD.into(),
        Error::UnsupportedCompressionMethod(m) if m.contains("AES") => PASSWORD.into(),
        Error::UnsupportedCompressionMethod(m) => {
            format!("The .7z file uses a compression method that is not supported ({m}). Unpack it yourself, then zip the mod's folder.")
        }
        Error::MaxMemLimited { .. } => "The archive needs too much memory to unpack".into(),
        e => format!("Could not read the .7z file. Try downloading it again. ({e})"),
    };
    let file = open(archive)?;
    let memory = (MAX_MEMORY / 1024) as usize;
    let mut reader =
        ArchiveReader::new_with_memory_limit(file, Password::empty(), memory).map_err(bad)?;

    let files = &reader.archive().files;
    if files.len() > MAX_FILES {
        return Err(TOO_MANY.into());
    }
    let stated = files.iter().fold(0u64, |n, f| n.saturating_add(f.size()));
    if stated > MAX_BYTES {
        return Err(TOO_LARGE.into());
    }
    let mut names = Names::default();
    for (i, entry) in files.iter().enumerate() {
        names.add(&safe_path(entry.name())?)?;
        // Links carry either Windows' reparse flag or a Unix file type in the upper half.
        let attributes = entry.windows_attributes();
        if attributes & 0x400 != 0 || is_unix_link(attributes >> 16) {
            return Err(LINKS.into());
        }
        if reader.archive().is_file_encrypted(i) {
            return Err(PASSWORD.into());
        }
    }

    let mut left = max;
    // The library has its own error type, so keep ours on the side.
    let mut failed = None;
    let result = reader.for_each_entries(|entry, data| {
        let one = safe_path(entry.name()).and_then(|path| {
            let out = to.join(&path);
            if entry.is_directory() {
                ctx(fs::create_dir_all(&out), "Could not unpack")
            } else if want(&path) {
                write(&out, data, &mut left)
            } else {
                // Files are packed together, so the next one only follows after this one.
                copied(std::io::copy(data, &mut std::io::sink()))?;
                make_parent(&out)
            }
        });
        one.map(|()| true).map_err(|e| {
            failed = Some(e);
            Error::Other("stopped".into())
        })
    });
    match failed {
        Some(e) => Err(e),
        None => result.map_err(bad),
    }
}

fn unpack_rar(archive: &Path, to: &Path, want: Want, max: u64) -> Result<()> {
    use rars::{ArchiveReader, ErrorKind, ExtractionDecision};
    let bad = |e: rars::Error| match e.kind() {
        ErrorKind::PasswordRequired | ErrorKind::BadPassword => PASSWORD.into(),
        // Decryption is left out of our build, and it's the only such feature reading needs.
        _ if matches!(e.root_cause(), rars::Error::FeatureDisabled { .. }) => PASSWORD.into(),
        ErrorKind::ResourceLimit => "The archive is too large, or needs too much memory".into(),
        _ => format!("Could not read the .rar file. Try downloading it again. ({e})"),
    };
    let options = rar_options().with_max_total_output_bytes(max);
    let rar = ArchiveReader::read_path_with_options(archive, options).map_err(bad)?;
    if rar.is_volume() {
        return Err("This .rar is one part of a set, which is not supported. Unpack the set yourself, then zip the mod's folder.".into());
    }

    let encoding = rar.detect_legacy_name_encoding();
    let (mut paths, mut names) = (Vec::new(), Names::default());
    for member in rar.members() {
        let meta = &member.meta;
        let name = member.decoded_name(encoding).map_err(bad)?;
        let path = safe_path(&String::from_utf8_lossy(&name))?;
        names.add(&path)?;
        let (out, wanted) = (to.join(&path), want(&path));
        // Newer archives mark links. Older ones only have the Unix file type.
        if meta.is_redirection || (meta.host_os == Some(3) && is_unix_link(meta.file_attr as u32)) {
            return Err(LINKS.into());
        }
        if meta.is_encrypted {
            return Err(PASSWORD.into());
        }
        if meta.is_directory {
            ctx(fs::create_dir_all(&out), "Could not unpack")?;
        } else if !wanted {
            make_parent(&out)?;
        }
        paths.push((out, wanted));
    }

    let mut paths = paths.iter();
    rar.extract_with_control(options, |member| {
        // Called once for each member, in the same order as above.
        let (out, wanted) = paths.next().ok_or(rars::Error::EntryNotFound)?;
        if member.meta.is_directory || !wanted {
            return Ok(ExtractionDecision::Skip);
        }
        Ok(ExtractionDecision::Extract(Box::new(create(out)?)))
    })
    .map_err(bad)?;
    Ok(())
}

fn is_unix_link(mode: u32) -> bool {
    mode & 0o170000 == 0o120000
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rars::{ArchiveVersion, Builder};
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter};

    pub(crate) type Files<'a> = &'a [(&'a str, &'a [u8])];

    #[test]
    fn says_when_the_file_is_gone() {
        let t = tempfile::tempdir().unwrap();
        for name in ["a.zip", "a.7z", "a.rar"] {
            let said = format(&t.path().join(name)).err().unwrap();
            assert!(said.contains("isn't there any more"), "{said}");
        }
    }

    pub(crate) fn make_7z(path: &Path, files: Files, attributes: u32) {
        let mut w = ArchiveWriter::create(path).unwrap();
        for (name, body) in files {
            let mut entry = ArchiveEntry::new_file(name);
            entry.has_windows_attributes = attributes != 0;
            entry.windows_attributes = attributes;
            w.push_archive_entry(entry, Some(*body)).unwrap();
        }
        w.finish().unwrap();
    }

    pub(crate) fn make_rar(path: &Path, version: ArchiveVersion, files: Files) {
        let mut b = Builder::new(version);
        for (name, body) in files {
            b.add_bytes(name.as_bytes().to_vec(), body.to_vec(), None, None)
                .unwrap();
        }
        fs::write(path, b.to_bytes().unwrap()).unwrap();
    }

    /// Swaps a file's name for one of the same length that the writer would refuse.
    fn rename_in_rar5(path: &Path, from: &str, to: &str) {
        assert_eq!(from.len(), to.len());
        let mut data = fs::read(path).unwrap();
        let at = data
            .windows(from.len())
            .position(|w| w == from.as_bytes())
            .unwrap();
        data[at..at + to.len()].copy_from_slice(to.as_bytes());
        // A header is a CRC-32, its own length, then that many bytes. Find ours by its CRC
        // before the change being the only one that no longer fits.
        let old = fs::read(path).unwrap();
        let (start, end) = (8..at)
            .rev()
            .find_map(|s| {
                let end = s + 5 + *old.get(s + 4)? as usize;
                let crc = u32::from_le_bytes(old.get(s..s + 4)?.try_into().ok()?);
                (end > at && crc == rars::crc32::crc32(old.get(s + 4..end)?)).then_some((s, end))
            })
            .unwrap();
        let crc = rars::crc32::crc32(&data[start + 4..end]);
        data[start..start + 4].copy_from_slice(&crc.to_le_bytes());
        fs::write(path, data).unwrap();
    }

    fn try_unpack(archive: &Path) -> (tempfile::TempDir, Result<()>) {
        let t = tempfile::tempdir().unwrap();
        let to = t.path().join("deep/out");
        fs::create_dir_all(&to).unwrap();
        let result = unpack(archive, &to);
        (t, result)
    }

    #[test]
    fn unpacks_7z_and_every_rar_generation() {
        let t = tempfile::tempdir().unwrap();
        let big: Vec<u8> = (0..50_000u32).flat_map(|n| (n / 7).to_le_bytes()).collect();
        let files: Files = &[
            ("cool/mod.json", b"{}"),
            ("cool/lib/big.bin", &big),
            ("cool/empty.txt", b""),
        ];
        // The names are wrong on purpose: only the contents count.
        let archive = t.path().join("a.zip");
        let check = |what: &str| {
            let (out, result) = try_unpack(&archive);
            result.unwrap_or_else(|e| panic!("{what}: {e}"));
            for (name, body) in files {
                let got = fs::read(out.path().join("deep/out").join(name)).unwrap();
                assert!(got == *body, "{what}: {name}");
            }
        };
        make_7z(&archive, files, 0);
        check("7z");
        for version in [
            ArchiveVersion::Rar29,
            ArchiveVersion::Rar50,
            ArchiveVersion::Rar70,
        ] {
            make_rar(&archive, version, files);
            check(&format!("{version:?}"));
        }
    }

    #[test]
    fn names_cannot_leave_the_folder() {
        for bad in [
            "../evil",
            "a/../../evil",
            "a/..",
            "..\\evil",
            "a\\..\\..\\evil",
            "/evil",
            "\\evil",
            "\\\\server\\share\\evil",
            "C:\\evil",
            "C:evil",
            "a/file.gd:stream",
            ".. /evil",
            ".../evil",
            "a/ /b",
            "nul",
            "a/COM1.txt",
            "aux .gd",
            "lpt¹",
            "a\0b",
            "a\nb",
        ] {
            assert!(safe_path(bad).is_err(), "{bad:?}");
        }
        for (good, path) in [
            ("a/b.gd", "a/b.gd"),
            ("./a//b/", "a/b"),
            ("a\\b.gd", "a/b.gd"),
            ("..a/b..gd", "..a/b..gd"),
            ("Cool Mod v1./コン.gd", "Cool Mod v1./コン.gd"),
            ("console.gd", "console.gd"),
            ("com10", "com10"),
        ] {
            assert_eq!(safe_path(good).unwrap(), Path::new(path), "{good:?}");
        }
    }

    #[test]
    fn refuses_escapes_in_real_archives() {
        let t = tempfile::tempdir().unwrap();
        let archive = t.path().join("a.7z");
        for name in ["../evil.txt", "..\\evil.txt", "/evil.txt", "../../evil.txt"] {
            make_7z(&archive, &[("ok.txt", b"x"), (name, b"x")], 0);
            let (out, result) = try_unpack(&archive);
            assert!(result.unwrap_err().contains("unsafe name"), "{name}");
            assert_eq!(
                fs::read_dir(out.path().join("deep/out")).unwrap().count(),
                0
            );
            assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
        }
        for name in ["../evil.txt", "..\\evil.txt", "C:\\evil.txt", "///evil.txt"] {
            let safe = "x".repeat(name.len());
            make_rar(&archive, ArchiveVersion::Rar50, &[(&safe, b"x")]);
            assert!(try_unpack(&archive).1.is_ok());
            rename_in_rar5(&archive, &safe, name);
            let (out, result) = try_unpack(&archive);
            assert!(result.unwrap_err().contains("unsafe name"), "{name}");
            assert_eq!(
                fs::read_dir(out.path().join("deep/out")).unwrap().count(),
                0
            );
            assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn refuses_names_that_make_endless_folders() {
        let t = tempfile::tempdir().unwrap();
        let archive = t.path().join("a");
        let deep = format!("{}x", "a/".repeat(MAX_DEPTH));
        let long = "x".repeat(MAX_NAME + 1);
        for name in [&deep, &long] {
            crate::install::tests::make_zip(&archive, &[("ok.txt", "x"), (name, "x")]);
            let zip = try_unpack(&archive);
            make_7z(&archive, &[("ok.txt", b"x"), (name, b"x")], 0);
            let seven = try_unpack(&archive);
            make_rar(
                &archive,
                ArchiveVersion::Rar50,
                &[("ok.txt", b"x"), (name, b"x")],
            );
            for (out, result) in [zip, seven, try_unpack(&archive)] {
                assert!(result.unwrap_err().contains("too"));
                let made = fs::read_dir(out.path().join("deep/out")).unwrap();
                assert!(made.count() <= 1);
            }
        }
        let mut names = Names::default();
        let folders = |n: usize| PathBuf::from(format!("{n}/{}", "a/".repeat(30)));
        let refused = (0..MAX_FILES).position(|n| names.add(&folders(n)).is_err());
        assert_eq!(refused, Some(MAX_FILES / 31));
    }

    #[test]
    fn refuses_links() {
        let t = tempfile::tempdir().unwrap();
        let archive = t.path().join("a");
        for attributes in [0x400, 0o120777 << 16 | 0x8000] {
            make_7z(&archive, &[("link", b"/etc")], attributes);
            assert_eq!(try_unpack(&archive).1.unwrap_err(), LINKS);
        }
        for version in [ArchiveVersion::Rar29, ArchiveVersion::Rar50] {
            let mut b = Builder::new(version);
            b.add_unix_symlink(b"link".to_vec(), b"target".to_vec(), false, None, None)
                .unwrap();
            fs::write(&archive, b.to_bytes().unwrap()).unwrap();
            assert_eq!(try_unpack(&archive).1.unwrap_err(), LINKS, "{version:?}");
        }
    }

    #[test]
    fn asks_for_an_archive_without_a_password() {
        let t = tempfile::tempdir().unwrap();
        let archive = t.path().join("a");
        // Made with WinRAR's `rar`, because our build can't encrypt: `-p`, then `-hp`, which
        // hides the names too.
        for hex in [
            "526172211a0701003392b5e50a01050600050101808000d4b299525702033c9000048300a4830272fa66cc800301086d6f642e6a736f6e300100030f25272c9873ad0f2e4487c1359833458e4e95729c1e7a20c2b14ad48318e1f4efc04b5e4eda987b1709eadb380a0313edf4296b5aebad30cf48497c2035a086f8983732af9e06261d77565103050400",
            "526172211a070100e840881b21040000010f4e5da270714444d671107c7eab303a30c4a4621b998cdd8631692326794900dd70170100ee33a699427740ec81d2324c3365c775361b1bc0a5cfa32cbae672dbede9dd49e3ed50e7a09d977d6ed4f342cf87a330e8273c4d72e8effddc907e354e8b006cffe1574720a608d03b9544fa82fe41d2859d7092f18bed512de36323ec1c6108549fd8b92cb35e394307009280b973fac96dfc3faebba61f1472bd4df3da638407f6caf77a346e6ac111427be3aaaac20c30b183b3974379d4f0252a1160dc5ea583a4f259625858a6b16aa46c926de36e9687b3d494efc2",
        ] {
            let data: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            fs::write(&archive, data).unwrap();
            assert_eq!(try_unpack(&archive).1.unwrap_err(), PASSWORD);
        }
    }

    #[test]
    fn damaged_archives_fail_cleanly() {
        let t = tempfile::tempdir().unwrap();
        let archive = t.path().join("a");
        let body: Vec<u8> = (0..20_000u32).flat_map(|n| (n * n).to_le_bytes()).collect();
        let files: Files = &[("cool/a.bin", &body)];
        make_7z(&archive, files, 0);
        let seven = fs::read(&archive).unwrap();
        make_rar(&archive, ArchiveVersion::Rar50, files);
        let rar = fs::read(&archive).unwrap();
        crate::install::tests::make_zip(&archive, &[("cool/a.txt", &"text ".repeat(20_000))]);
        for good in [seven, rar, fs::read(&archive).unwrap()] {
            fs::write(&archive, &good[..good.len() / 2]).unwrap();
            assert!(try_unpack(&archive).1.is_err());
            let mut bad = good;
            let middle = bad.len() / 2;
            bad[middle] ^= 0xFF;
            fs::write(&archive, bad).unwrap();
            let said = try_unpack(&archive).1.unwrap_err();
            assert!(said.contains("Try downloading it again"), "{said}");
        }
    }
}
