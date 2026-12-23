//! What an update changes, so the person sees it before the new files replace theirs.

use crate::{
    check::{self, Finding, Kind},
    game::Game,
    mods::{self, Mod},
    nexus::Source,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 50_000;

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Changes {
    /// How many files are different, new and gone. Pictures, sounds, settings and notes don't
    /// count.
    pub changed: usize,
    pub added: usize,
    pub gone: usize,
    /// What the installed copy can't do, as far as the check sees.
    pub new_kinds: Vec<Kind>,
    /// Where it reaches now and the installed copy doesn't, such as the name of a server. Only
    /// for what the installed copy could do already, but not there.
    pub new_details: Vec<(Kind, String)>,
    /// Set if both Nexus Mods pages are known and differ: that of the installed copy, then
    /// that of this one.
    pub pages: Option<(u32, u32)>,
}

/// Compares the installed copy `old` with the unpacked files in `new`.
pub(crate) fn between(
    game: &Game,
    old: &Mod,
    new: &Path,
    source: Option<Source>,
    findings: &[Finding],
) -> Changes {
    let dir = mods::path_of(game, old);
    let (before, after) = (files(&dir), files(new));
    let had = check::folder(&dir);
    let page = |s: &Option<Source>| s.as_ref().map(|s| s.mod_id);
    let pages = page(&old.source).zip(page(&source));
    let before_of = |kind: Kind| had.iter().find(|h| h.kind == kind);
    let new_details = findings.iter().filter(|f| f.asks).flat_map(|f| {
        let known = before_of(f.kind).map(|h| &h.details);
        let new = f
            .details
            .iter()
            .filter(move |d| known.is_some_and(|k| !k.contains(d)));
        new.map(|d| (f.kind, d.clone()))
    });
    Changes {
        new_details: new_details.collect(),
        changed: after
            .iter()
            .filter(|(name, path)| before.get(*name).is_some_and(|b| !same(b, path)))
            .count(),
        added: after.keys().filter(|n| !before.contains_key(*n)).count(),
        gone: before.keys().filter(|n| !after.contains_key(*n)).count(),
        new_kinds: findings
            .iter()
            .map(|f| f.kind)
            .filter(|k| had.iter().all(|h| h.kind != *k))
            .collect(),
        pages: pages.filter(|(a, b)| a != b),
    }
}

/// The files that count, by their path in the mod. Links aren't followed.
fn files(dir: &Path) -> BTreeMap<String, PathBuf> {
    let (mut found, mut dirs) = (BTreeMap::new(), vec![dir.to_path_buf()]);
    while let Some(at) = dirs.pop() {
        for e in fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push(path),
                Ok(t) if t.is_file() && counts(&path) && found.len() < MAX_FILES => {
                    let name = path.strip_prefix(dir).unwrap_or(&path).to_string_lossy();
                    found.insert(name.replace('\\', "/").to_lowercase(), path);
                }
                _ => {}
            }
        }
    }
    found
}

/// Mods save settings and logs in their own folder, and a look inside an archive leaves
/// pictures and sounds out.
fn counts(path: &Path) -> bool {
    const LEFT_OUT: [&str; 6] = ["json", "cfg", "ini", "txt", "md", "log"];
    let extension = path.extension().unwrap_or_default();
    !check::is_media(path) && !LEFT_OUT.iter().any(|x| extension.eq_ignore_ascii_case(x))
}

/// A file that can't be read counts as different.
fn same(a: &Path, b: &Path) -> bool {
    let compare = || -> std::io::Result<bool> {
        let (mut a, mut b) = (File::open(a)?, File::open(b)?);
        let size = a.metadata()?.len();
        if size != b.metadata()?.len() {
            return Ok(false);
        }
        let (mut x, mut y) = (vec![0; 256 * 1024], vec![0; 256 * 1024]);
        let mut left = size;
        while left > 0 {
            let n = left.min(x.len() as u64) as usize;
            a.read_exact(&mut x[..n])?;
            b.read_exact(&mut y[..n])?;
            if x[..n] != y[..n] {
                return Ok(false);
            }
            left -= n as u64;
        }
        Ok(true)
    };
    compare().unwrap_or(false)
}
