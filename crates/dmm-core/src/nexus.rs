//! Which Nexus Mods page a mod came from, and whether a newer file is out.
//!
//! A mod's own files don't name its page, but the download's name does. Nexus calls downloads
//! `<name> <mod number> <version> <upload time> <code>`, for example
//! `GlassUI V0.18.1 187 0.18.1 2026-12-21T00-23Z lFH2U6TA0.zip`. The number and the size of
//! the file are saved when it is installed. The page only counts as found if it has an
//! upload of exactly that size, so a misleading file name can't point to the wrong mod.
//!
//! The lookup is public and needs no account. It sends the numbers of the installed mods.

use crate::{
    ctx,
    game::Game,
    mods::{self, read_json, Manifest},
    order::Key,
    updates::{ask, Upload},
    write_json, Result,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

/// Our own file, inside the mod's folder.
pub(crate) const RECORD: &str = "dmm-source.json";
const PAGE: &str = "https://www.nexusmods.com/defilade/mods/";
/// Mods asked about in one request.
const AT_ONCE: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub mod_id: u32,
    /// Size of the file it was installed from.
    pub size: u64,
    /// The mod's version then, to notice when its files were replaced by hand.
    version: String,
}

impl Source {
    /// None if the file doesn't have the name Nexus gave it.
    pub(crate) fn of(archive: &Path, version: &str) -> Option<Source> {
        Some(Source {
            mod_id: name_parts(archive.file_stem()?.to_str()?)?.0,
            size: fs::metadata(archive).ok()?.len(),
            version: version.into(),
        })
    }

    pub(crate) fn read(mod_dir: &Path, m: &Manifest) -> Option<Source> {
        let json = read_json(&mod_dir.join(RECORD)).ok()?;
        let source: Source = serde_json::from_value(json).ok()?;
        (source.version == m.version).then_some(source)
    }

    pub fn page(&self) -> String {
        page(self.mod_id)
    }
}

pub fn page(mod_id: u32) -> String {
    format!("{PAGE}{mod_id}")
}

/// Saves where a mod came from. Without a source, removes what an archive or an older
/// version may have left there.
pub(crate) fn record(mod_dir: &Path, source: Option<Source>) -> Result<()> {
    let path = mod_dir.join(RECORD);
    match source {
        Some(s) => {
            let json = serde_json::to_value(s).map_err(|e| e.to_string())?;
            write_json(&path, &json, "Could not save where the mod came from")
        }
        None if path.exists() => ctx(
            fs::remove_file(&path),
            "Could not clear where the mod came from",
        ),
        None => Ok(()),
    }
}

/// When a download was uploaded, going by its name. Later ones sort last.
pub(crate) fn uploaded(archive: &Path) -> Option<String> {
    Some(name_parts(archive.file_stem()?.to_str()?)?.1.into())
}

/// The mod number and upload time in a download's name.
fn name_parts(name: &str) -> Option<(u32, &str)> {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    // Browsers add "(1)" to a second copy.
    if words.last()?.starts_with('(') {
        words.pop();
    }
    let [_, .., id, _version, time, code] = words.as_slice() else {
        return None;
    };
    let shape: String = time
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect();
    let fits = shape == "0000-00-00T00-00Z" && code.chars().all(|c| c.is_ascii_alphanumeric());
    let id = id.parse().ok().filter(|_| fits)?;
    Some((id, time))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Details {
    pub author: String,
    /// Version Nexus shows for the installed file.
    pub version: String,
    pub update: Option<Update>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Update {
    pub version: String,
    /// In seconds since 1970.
    pub published: i64,
}

#[derive(Debug, Serialize)]
pub struct Found {
    #[serde(flatten)]
    pub key: Key,
    pub details: Details,
}

#[derive(Deserialize)]
struct Nodes {
    nodes: Vec<Page>,
}

#[derive(Deserialize)]
struct Page {
    author: Option<String>,
}

/// Looks up every mod whose page is known. Mods that Nexus doesn't recognise are left out.
pub fn check(game: &Game, app_version: &str) -> Result<Vec<Found>> {
    let mods = mods::list(game).into_iter();
    let mods: Vec<(Key, Source)> = mods
        .filter_map(|m| Some((Key::of(&m), m.source?)))
        .collect();
    let ids: BTreeSet<u32> = mods.iter().map(|(_, s)| s.mod_id).collect();
    let ids: Vec<u32> = ids.into_iter().collect();
    let mut pages = HashMap::new();
    for ids in ids.chunks(AT_ONCE) {
        let mut data: HashMap<String, serde_json::Value> = ask(&query(ids), app_version)?;
        for id in ids {
            let mut take = |part: &str| data.remove(&format!("{part}{id}")).unwrap_or_default();
            // A hidden or deleted page gives nothing useful. The others still count.
            let page = serde_json::from_value::<Nodes>(take("page")).ok();
            let files = serde_json::from_value::<Vec<Upload>>(take("files")).ok();
            if let (Some(page), Some(files)) = (page, files) {
                let author = page.nodes.into_iter().next().and_then(|p| p.author);
                pages.insert(*id, (author.unwrap_or_default(), files));
            }
        }
    }
    let found = mods.into_iter().filter_map(|(key, source)| {
        let (author, files) = pages.get(&source.mod_id)?;
        let details = judge(author, files, source.size)?;
        Some(Found { key, details })
    });
    Ok(found.collect())
}

fn query(ids: &[u32]) -> String {
    let parts = ids.iter().map(|id| {
        format!(
            "page{id}: legacyMods(ids: [{{ gameId: 11349, modId: {id} }}]) {{ nodes {{ author }} }} \
             files{id}: modFiles(modId: {id}, gameId: 11349) {{ name version category date sizeInBytes }} "
        )
    });
    format!("{{ {}}}", parts.collect::<String>())
}

fn judge(author: &str, files: &[Upload], size: u64) -> Option<Details> {
    let size = size.to_string();
    let ours = files
        .iter()
        .filter(|f| f.size_in_bytes.as_deref() == Some(&size));
    let mine = ours.max_by_key(|f| (f.is_live(), f.date))?;
    // A page can offer several files side by side, such as two editions. While ours is still
    // offered, only a newer one of the same name replaces it.
    let replaces = |f: &&Upload| {
        f.is_live()
            && f.date > mine.date
            && (!mine.is_live() || plain_name(&f.name) == plain_name(&mine.name))
    };
    let newer = files.iter().filter(replaces);
    let best = newer.max_by_key(|f| (plain_name(&f.name) == plain_name(&mine.name), f.date));
    Some(Details {
        author: author.into(),
        version: mine.version.clone().unwrap_or_default(),
        update: best.map(|f| Update {
            version: f.version.clone().unwrap_or_default(),
            published: f.date,
        }),
    })
}

/// A file's name without its version, as in "Foot Soldier 0.29.5 ModLoader".
fn plain_name(name: &str) -> String {
    let words = name.split_whitespace();
    let words = words.filter(|w| {
        let rest = w.trim_start_matches(['v', 'V']);
        !rest.starts_with(|c: char| c.is_ascii_digit())
    });
    words.collect::<Vec<_>>().join(" ").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_number_from_a_download() {
        for (name, id) in [
            (
                "GlassUI V0.18.1 187 0.18.1 2026-12-21T00-23Z lFH2U6TA0",
                187,
            ),
            (
                "DefiladeCheatMenu Release 1 24 2026-12-20T20-05Z Xtc0rNFoN",
                1,
            ),
            (
                "Demo Extended Operations 29 2026.12.12.2 2026-12-12T15-37Z Zr21ScUID (1)",
                29,
            ),
        ] {
            assert_eq!(name_parts(name).map(|p| p.0), Some(id), "{name}");
        }
        for name in [
            "",
            "GlassUI",
            "GlassUI 187 0.18.1",
            "187 0.18.1 2026-12-21T00-23Z lFH2U6TA0",
            "GlassUI x 0.18.1 2026-12-21T00-23Z lFH2U6TA0",
            "GlassUI 187 0.18.1 2026-12-21 lFH2U6TA0",
        ] {
            assert_eq!(name_parts(name), None, "{name}");
        }
    }

    fn file(name: &str, category: &str, date: i64, size: u64) -> Upload {
        Upload {
            name: name.into(),
            version: Some(format!("v{date}")),
            category: category.into(),
            date,
            size_in_bytes: Some(size.to_string()),
        }
    }

    #[test]
    fn finds_the_file_that_replaces_ours() {
        let files = [
            file("Foot Soldier 0.1 ModLoader", "OLD_VERSION", 1, 10),
            file("Foot Soldier 0.1 Standalone", "OLD_VERSION", 2, 20),
            file("Foot Soldier 0.2 ModLoader", "MAIN", 3, 30),
            file("Foot Soldier 0.2 Standalone", "MAIN", 4, 40),
            file("Extras", "OLD_VERSION", 5, 50),
        ];
        let update = |size| judge("A", &files, size).map(|d| d.update.map(|u| u.published));
        assert_eq!(update(10), Some(Some(3)));
        assert_eq!(update(20), Some(Some(4)));
        assert_eq!(update(30), Some(None));
        assert_eq!(update(40), Some(None));
        // Withdrawn, with nothing newer to get.
        assert_eq!(update(50), Some(None));
        // Not from this page after all.
        assert_eq!(update(60), None);

        // Not every author marks the old file as old.
        let both = [
            file("Mod V1.0", "MAIN", 1, 1),
            file("Mod V1.1", "MAIN", 2, 2),
        ];
        assert!(judge("A", &both, 1).unwrap().update.is_some());
    }
}
