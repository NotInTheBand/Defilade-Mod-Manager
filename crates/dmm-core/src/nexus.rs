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
    updates::{ask, Failed, Upload},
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
/// Far more than anybody downloads by hand for one lobby.
const MOST_PAGES: usize = 100;
/// Requests on top, for finding the mods that Nexus can't answer for.
const EXTRA: usize = 40;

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

/// The part of a mod's page with its downloads.
pub fn files(mod_id: u32) -> String {
    format!("{PAGE}{mod_id}?tab=files")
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
    pub trouble: Option<Trouble>,
}

/// Why the installed file can't be downloaded any more. None of these say that a mod is
/// harmful: staff also remove mods for breaking a rule, and the scan flags harmless ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    /// Nexus Mods staff removed the page.
    Staff,
    /// Staff are looking at the page.
    Review,
    /// The virus scan flagged this file.
    Quarantined,
    /// The author removed or hid the page.
    Gone,
}

impl Trouble {
    /// `status` is the page's. Checked in December 2026 against what Nexus's v3 interface
    /// says about the same pages: `wastebinned` is by staff, and `removed` by the author.
    fn of(status: &str, mine: Option<&Upload>) -> Option<Trouble> {
        match status {
            "wastebinned" => Some(Trouble::Staff),
            "under_moderation" => Some(Trouble::Review),
            _ if mine.is_some_and(Upload::is_quarantined) => Some(Trouble::Quarantined),
            "removed" | "hidden" | "not_published" => Some(Trouble::Gone),
            _ => None,
        }
    }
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
    status: Option<String>,
}

/// Looks up every mod whose page is known. Mods that Nexus doesn't recognise are left out.
pub fn check(game: &Game, app_version: &str) -> Result<Vec<Found>> {
    let mods = mods::list(game).into_iter();
    let mods: Vec<(Key, Source)> = mods
        .filter_map(|m| Some((Key::of(&m), m.source?)))
        .collect();
    let ids: BTreeSet<u32> = mods.iter().map(|(_, s)| s.mod_id).collect();
    let ids: Vec<u32> = ids.into_iter().collect();
    let pages = look_up(&ids, |query| ask(query, app_version))?;
    let found = mods.into_iter().filter_map(|(key, source)| {
        let (author, status, files) = pages.get(&source.mod_id)?;
        let details = judge(author, status, files, source.size)?;
        Some(Found { key, details })
    });
    Ok(found.collect())
}

/// Which of these pages can't be downloaded from any more, and why. For mods on a pasted list, so
/// that nobody looks for a page that is closed.
pub fn closed(ids: &[u32], app_version: &str) -> Result<HashMap<u32, Trouble>> {
    let ids: BTreeSet<u32> = ids.iter().copied().filter(|id| *id > 0).collect();
    let ids: Vec<u32> = ids.into_iter().take(MOST_PAGES).collect();
    let pages = look_up(&ids, |query| ask(query, app_version))?;
    Ok(closed_of(&pages))
}

fn closed_of(pages: &Pages) -> HashMap<u32, Trouble> {
    let why =
        |(id, (_, status, _)): (&u32, &(_, String, _))| Some((*id, Trouble::of(status, None)?));
    pages.iter().filter_map(why).collect()
}

/// Author, status and files of each page.
type Pages = HashMap<u32, (String, String, Vec<Upload>)>;

type Answer = HashMap<String, serde_json::Value>;

/// Asks about all of them. One number that Nexus stumbles over must not cost the others their
/// answer, so a request that gets none is asked again in halves.
fn look_up(
    ids: &[u32],
    mut ask: impl FnMut(&str) -> std::result::Result<Answer, Failed>,
) -> Result<Pages> {
    let mut pages = Pages::new();
    let mut waiting: Vec<&[u32]> = ids.chunks(AT_ONCE).rev().collect();
    let (mut extra, mut refused) = (EXTRA, None);
    while let Some(ids) = waiting.pop() {
        match ask(&query(ids)) {
            Ok(mut data) => read(&mut data, ids, &mut pages),
            Err(Failed::Refused(problem)) => {
                refused = Some(problem);
                if ids.len() > 1 && extra >= 2 {
                    extra -= 2;
                    let (first, second) = ids.split_at(ids.len() / 2);
                    waiting.extend([second, first]);
                }
            }
            Err(down) => return Err(down.into()),
        }
    }
    match refused {
        Some(problem) if pages.is_empty() => Err(problem),
        _ => Ok(pages),
    }
}

/// Takes the answer to `query` apart.
fn read(data: &mut Answer, ids: &[u32], pages: &mut Pages) {
    for id in ids {
        let mut take = |part: &str| data.remove(&format!("{part}{id}")).unwrap_or_default();
        // A page that Nexus doesn't know gives nothing useful. The others still count.
        let page = serde_json::from_value::<Nodes>(take("page")).ok();
        let files = serde_json::from_value::<Vec<Upload>>(take("files")).ok();
        if let (Some(page), Some(files)) = (page, files) {
            let page = page.nodes.into_iter().next();
            let (author, status) = page.map_or((None, None), |p| (p.author, p.status));
            let (author, status) = (author.unwrap_or_default(), status.unwrap_or_default());
            pages.insert(*id, (author, status, files));
        }
    }
}

fn query(ids: &[u32]) -> String {
    let parts = ids.iter().map(|id| {
        format!(
            "page{id}: legacyMods(ids: [{{ gameId: 11349, modId: {id} }}]) {{ nodes {{ author status }} }} \
             files{id}: modFiles(modId: {id}, gameId: 11349) {{ name version category date sizeInBytes scannedV2 }} "
        )
    });
    format!("{{ {}}}", parts.collect::<String>())
}

fn judge(author: &str, status: &str, files: &[Upload], size: u64) -> Option<Details> {
    if files.is_empty() {
        // A removed page can lose its files too, and then only its number is left to go by.
        return Some(Details {
            author: author.into(),
            version: String::new(),
            update: None,
            trouble: Some(Trouble::of(status, None)?),
        });
    }
    let size = size.to_string();
    let ours = files
        .iter()
        .filter(|f| f.size_in_bytes.as_deref() == Some(&size));
    let mine = ours.max_by_key(|f| (f.is_live(), f.date))?;
    // A page can offer several files side by side, such as two editions. While ours is still
    // offered, only a newer one of the same name replaces it.
    let replaces = |f: &&Upload| {
        f.is_live()
            && !f.is_quarantined()
            && f.date > mine.date
            && (!mine.is_live() || plain_name(&f.name) == plain_name(&mine.name))
    };
    let trouble = Trouble::of(status, Some(mine));
    // Nothing can be downloaded from a page that is closed.
    let open = Trouble::of(status, None).is_none();
    let newer = files.iter().filter(replaces).filter(|_| open);
    let best = newer.max_by_key(|f| (plain_name(&f.name) == plain_name(&mine.name), f.date));
    Some(Details {
        author: author.into(),
        version: mine.version.clone().unwrap_or_default(),
        update: best.map(|f| Update {
            version: f.version.clone().unwrap_or_default(),
            published: f.date,
        }),
        trouble,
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
            scan: Some("VERIFIED".into()),
        }
    }

    #[test]
    fn tells_who_took_a_mod_down() {
        let mut files = [
            file("Mod V1", "OLD_VERSION", 1, 10),
            file("Mod V2", "MAIN", 2, 20),
        ];
        let look = |status, files: &[Upload]| {
            let d = judge("A", status, files, 10)?;
            Some((d.trouble, d.update.is_some()))
        };
        assert_eq!(look("published", &files), Some((None, true)));
        for (status, trouble) in [
            ("wastebinned", Trouble::Staff),
            ("under_moderation", Trouble::Review),
            ("removed", Trouble::Gone),
            ("hidden", Trouble::Gone),
        ] {
            assert_eq!(look(status, &files), Some((Some(trouble), false)));
            assert_eq!(look(status, &[]), Some((Some(trouble), false)));
        }
        assert_eq!(look("published", &[]), None);
        // The number in the file's name was misleading.
        assert!(judge("A", "wastebinned", &files, 99).is_none());

        // Only our own file counts, and a flagged one is never offered as an update.
        files[1].scan = Some("QUARANTINED".into());
        assert_eq!(look("published", &files), Some((None, false)));
        files.swap(0, 1);
        files[0].size_in_bytes = Some("10".into());
        files[1].size_in_bytes = Some("20".into());
        assert_eq!(
            look("published", &files),
            Some((Some(Trouble::Quarantined), false))
        );
    }

    #[test]
    fn reads_what_nexus_answers() {
        // Real answers from December 2026, without the names.
        let answer = serde_json::json!({
            "page168": { "nodes": [{ "author": "a", "status": "wastebinned" }] },
            "files168": [{ "name": "Menu", "version": "1", "category": "REMOVED", "date": 1797670719, "sizeInBytes": "11931356", "scannedV2": "QUARANTINED" }],
            "page207": { "nodes": [{ "author": "b", "status": "removed" }] },
            "files207": [],
            "page187": { "nodes": [{ "author": "c", "status": "published" }] },
            "files187": [{ "name": "GlassUI V0.18.1", "version": "0.18.1", "category": "MAIN", "date": 1797812601, "sizeInBytes": "171632", "scannedV2": "VERIFIED" }],
            "page157": { "nodes": [{ "author": "d", "status": "published" }] },
            "files157": [{ "name": "Rail", "version": "2.0.14", "category": "MAIN", "date": 1797604307, "sizeInBytes": "124076", "scannedV2": "QUARANTINED" }],
            "page61": { "nodes": [] },
            "files61": [],
        });
        let mut data = serde_json::from_value(answer).unwrap();
        let mut pages = Pages::new();
        read(&mut data, &[168, 207, 187, 157, 61, 5], &mut pages);
        let trouble = |id, size| {
            let (author, status, files) = pages.get(&id)?;
            judge(author, status, files, size).map(|d| d.trouble)
        };
        assert_eq!(trouble(168, 11_931_356), Some(Some(Trouble::Staff)));
        assert_eq!(trouble(207, 1), Some(Some(Trouble::Gone)));
        assert_eq!(trouble(187, 171_632), Some(None));
        assert_eq!(trouble(157, 124_076), Some(Some(Trouble::Quarantined)));
        assert_eq!(trouble(61, 1), None);
        assert_eq!(trouble(5, 1), None);
    }

    #[test]
    fn one_mod_without_an_answer_does_not_cost_the_others_theirs() {
        let ids: Vec<u32> = (1..=25).collect();
        let answer = |query: &str| -> Answer {
            let asked = ids
                .iter()
                .filter(|id| query.contains(&format!("page{id}:")));
            let parts = asked.flat_map(|id| {
                let page =
                    serde_json::json!({ "nodes": [{ "author": "a", "status": "published" }] });
                [
                    (format!("page{id}"), page),
                    (format!("files{id}"), serde_json::json!([])),
                ]
            });
            parts.collect()
        };
        let mut requests = 0;
        let pages = look_up(&ids, |query| {
            requests += 1;
            match query.contains("page7:") {
                true => Err(Failed::Refused("no".into())),
                false => Ok(answer(query)),
            }
        });
        let pages = pages.unwrap();
        assert!(ids.iter().all(|id| pages.contains_key(id) == (*id != 7)));
        assert!(requests < 15, "{requests}");

        // Something else that answers, such as a hotel's sign-in page, isn't asked for ever.
        let many: Vec<u32> = (1..=500).collect();
        let mut requests = 0;
        let refused = look_up(&many, |_| {
            requests += 1;
            Err(Failed::Refused("no".into()))
        });
        assert_eq!(
            (refused.unwrap_err().as_str(), requests),
            ("no", 50 + EXTRA)
        );
        let mut requests = 0;
        let down = look_up(&many, |_| {
            requests += 1;
            Err(Failed::Down("down".into()))
        });
        assert_eq!((down.unwrap_err().as_str(), requests), ("down", 1));
        assert!(look_up(&[], |_| unreachable!()).unwrap().is_empty());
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
        let update =
            |size| judge("A", "published", &files, size).map(|d| d.update.map(|u| u.published));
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
        assert!(judge("A", "published", &both, 1).unwrap().update.is_some());
    }

    #[test]
    fn tells_which_pages_of_a_list_are_closed() {
        let pages = [
            (1, "published"),
            (2, "wastebinned"),
            (3, "removed"),
            (4, ""),
            (5, "under_moderation"),
        ];
        let pages = pages.map(|(id, status)| (id, (String::new(), status.into(), vec![])));
        let closed = closed_of(&Pages::from(pages));
        assert_eq!(closed.len(), 3);
        assert_eq!(closed[&2], Trouble::Staff);
        assert_eq!(closed[&3], Trouble::Gone);
        assert_eq!(closed[&5], Trouble::Review);
    }
}
