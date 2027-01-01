//! Installs mods, or DefiladeSE itself, from a .zip, .7z or .rar file or an unpacked folder.

use crate::{
    check::{self, Finding, Trusted},
    closing, ctx, developer, extender,
    extender::EXTENDER_FOLDER,
    game::{own_folder_name, Build, Game},
    inspector, keys, live,
    mods::{self, is_plain_name, Manifest},
    names,
    nexus::{self, Source},
    numbers, order, pages, snapshots,
    unpack::{copy_in, is_safe_name, unpack, unpack_some, MAX_BYTES},
    Result,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the working folder's name starts with. The number of this process follows.
pub(crate) const STAGING: &str = ".dmm-staging-";
/// After this long, a working folder is a leftover from a crash or a power cut.
const LEFT_BEHIND: Duration = Duration::from_secs(24 * 60 * 60);

/// Deletes the unpacked files however the install ends.
struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Staging {
    /// Next to `mods`, so the finished mod can be moved into place in one step.
    fn new(game: &Game) -> Result<Staging> {
        let root = game.mod_roots.first().ok_or("No mod folder found")?;
        clear_left_behind(root);
        let name = format!("{STAGING}{}", std::process::id());
        let staging = Staging(mods::sibling(root, &name));
        let _ = fs::remove_dir_all(&staging.0);
        // Fails if something of an earlier archive is still there, so the two can't mix.
        let made = staging.0.parent().map_or(Ok(()), fs::create_dir_all);
        ctx(
            made.and_then(|()| fs::create_dir(&staging.0)),
            "Could not create a working folder",
        )?;
        Ok(staging)
    }
}

/// Removes working folders that nothing uses any more. Each can take gigabytes.
fn clear_left_behind(root: &Path) {
    let entries = root.parent().and_then(|p| fs::read_dir(p).ok());
    for e in entries.into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let number = name.strip_prefix(STAGING).unwrap_or_default();
        let ours = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
        // Of a link itself, so one never counts as a folder.
        let Some(about) = e.metadata().ok().filter(|m| ours && m.is_dir()) else {
            continue;
        };
        let age = about.modified().ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a > LEFT_BEHIND) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

/// What an archive or a folder holds, once checked.
pub(crate) struct Contents {
    pub mods: Vec<(PathBuf, Manifest)>,
    /// DefiladeSE's loader and folder. An archive with these is only installed as DefiladeSE.
    pub extender: Option<(PathBuf, PathBuf)>,
}

/// Reads what is in an archive or an unpacked mod, and gives it to `then` before the working
/// files are deleted again. An archive may unpack to at most `max` bytes.
pub(crate) fn look<T>(
    game: &Game,
    item: &Path,
    max: u64,
    then: impl FnOnce(&Contents) -> Result<T>,
) -> Result<T> {
    if item.is_dir() {
        return then(&contents(game, item, None)?);
    }
    let staging = Staging::new(game)?;
    unpack_some(item, &staging.0, &|path| !check::is_media(path), max)?;
    then(&contents(game, &staging.0, Some(&staging.0))?)
}

/// Id and version of the mods in an archive. Quick, because nothing but their `mod.json` is
/// unpacked.
pub(crate) fn names_in(game: &Game, archive: &Path) -> Result<Vec<(String, String)>> {
    const MAX: u64 = 16 * 1024 * 1024;
    let staging = Staging::new(game)?;
    let wanted = |path: &Path| path.file_name().is_some_and(|n| n == "mod.json");
    unpack_some(archive, &staging.0, &wanted, MAX)?;
    let found = contents(game, &staging.0, Some(&staging.0))?;
    Ok(found
        .mods
        .into_iter()
        .map(|(_, m)| (m.id, m.version))
        .collect())
}

/// The same, with every file unpacked, for comparing them.
pub(crate) fn look_at_all<T>(
    game: &Game,
    archive: &Path,
    then: impl FnOnce(&Contents) -> Result<T>,
) -> Result<T> {
    let staging = Staging::new(game)?;
    unpack(archive, &staging.0)?;
    then(&contents(game, &staging.0, Some(&staging.0))?)
}

/// `nameless` is a folder whose name says nothing about the mod in it.
fn contents(game: &Game, dir: &Path, nameless: Option<&Path>) -> Result<Contents> {
    let mut found = Found::default();
    search(dir, 0, game.build, &mut found)?;

    let mut mods = Vec::new();
    for dir in found.mods {
        let mut m = Manifest::read(&dir)?;
        if m.id.is_empty() && Some(dir.as_path()) != nameless {
            // Like the loader, fall back to the folder's name.
            m.id = own_folder_name(&dir);
        }
        if !is_usable(&m.id) {
            return Err(format!("mod.json has an unusable id: \"{}\"", m.id));
        }
        // Windows and Mac would put both in one folder.
        let same = |(_, p): &(PathBuf, Manifest)| p.id.eq_ignore_ascii_case(&m.id);
        if mods.iter().any(same) {
            return Err(format!("The archive contains \"{}\" twice", m.id));
        }
        mods.push((dir, m));
    }
    if let (None, Some(build)) = (&found.loader, found.other_build) {
        let (this, needed) = match build {
            Build::Windows => ("Windows", "Mac"),
            Build::Mac => ("Mac", "Windows"),
        };
        return Err(format!("This is the {this} version of DefiladeSE. Download the {needed} version from its Nexus Mods page."));
    }
    match (found.loader, found.extender) {
        (Some(loader), Some(folder)) => Ok(Contents {
            // The download also carries an example mod for modders. Leave it out.
            mods: vec![],
            extender: Some((loader, folder)),
        }),
        (None, None) if mods.is_empty() => {
            Err("No mod.json found in this archive, so it can't be installed automatically. Check the mod's page for its own instructions.".into())
        }
        (None, None) => Ok(Contents {
            mods,
            extender: None,
        }),
        _ => Err("This looks like DefiladeSE, but part of it is missing from the archive.".into()),
    }
}

/// The folders of our helper mods, which are also their ids.
pub(crate) const HELPERS: &[&str] = &[
    keys::FOLDER,
    developer::FOLDER,
    closing::FOLDER,
    live::FOLDER,
    inspector::FOLDER,
    names::FOLDER,
    numbers::FOLDER,
    snapshots::HELPER_FOLDER,
    #[cfg(feature = "lobby-mods")]
    crate::lobby::FOLDER,
];

/// In bytes. A folder's name can have 255 on most systems, and `mods_removed` puts the time in front.
const MAX_ID: usize = 200;

/// Whether a mod can have this id. The ones of DefiladeSE and our helpers are taken.
pub(crate) fn is_usable(id: &str) -> bool {
    let mut taken = HELPERS.iter().chain([&EXTENDER_FOLDER]);
    id.len() <= MAX_ID
        && is_plain_name(id)
        && is_safe_name(id)
        && !taken.any(|t| id.eq_ignore_ascii_case(t))
}

impl Contents {
    /// What there is to tell about DefiladeSE, if this is that.
    pub fn check_extender(&self) -> Vec<Finding> {
        match &self.extender {
            Some((loader, folder)) if !extender::is_known(loader, folder) => {
                let name = loader.file_name().unwrap_or_default();
                check::unknown_loader(&name.to_string_lossy())
            }
            _ => vec![],
        }
    }
}

/// Stops anything that the person hasn't been told about.
pub(crate) fn refuse_unless(
    trusted: &Trusted,
    id: &str,
    name: &str,
    findings: &[Finding],
) -> Result<()> {
    if trusted.covers(id, findings) {
        return Ok(());
    }
    let asks = findings.iter().filter(|f| f.asks);
    let asks: Vec<_> = asks
        .map(|f| format!("{} ({})", f.text, f.places.join("; ")))
        .collect();
    Err(format!(
        "\"{name}\" wasn't added, because you haven't approved this yet: {}",
        asks.join(". ")
    ))
}

/// For tests and trying things out: takes everything in any format `unpack` knows, and
/// doesn't ask about what the check finds.
pub fn from_zip(game: &Game, archive: &Path) -> Result<Vec<String>> {
    let trusted = look(game, archive, MAX_BYTES, |found| {
        let mut trusted = Trusted::default();
        trusted.trust(EXTENDER_FOLDER, &found.check_extender());
        for (dir, m) in &found.mods {
            trusted.trust(&m.id, &check::folder(dir));
        }
        Ok(trusted)
    })?;
    add(game, archive, None, &trusted)
}

/// Installs from an archive or an unpacked mod. `only` picks mods in it by id. Returns the
/// names of what was installed. `trusted` is what the person has approved. Nothing in the game changes until everything has been
/// unpacked and checked.
pub fn add(
    game: &Game,
    item: &Path,
    only: Option<&[String]>,
    trusted: &Trusted,
) -> Result<Vec<String>> {
    install(game, item, only, trusted, false)
}

/// The same while the game runs, for what it doesn't use: new mods, and newer versions of mods
/// that are off.
pub fn add_beside_game(
    game: &Game,
    item: &Path,
    only: Option<&[String]>,
    trusted: &Trusted,
) -> Result<Vec<String>> {
    install(game, item, only, trusted, true)
}

fn install(
    game: &Game,
    item: &Path,
    only: Option<&[String]>,
    trusted: &Trusted,
    running: bool,
) -> Result<Vec<String>> {
    let root = game.mod_roots.first().ok_or("No mod folder found")?;
    let staging = Staging::new(game)?;
    let is_archive = !item.is_dir();
    if is_archive {
        unpack(item, &staging.0)?;
    } else {
        // A copy, so the person's own folder stays as it was.
        let name = item.file_name().ok_or("That folder can't be installed")?;
        copy_in(item, &staging.0.join(name))?;
    }
    let found = contents(game, &staging.0, Some(&staging.0))?;

    refuse_unless(
        trusted,
        EXTENDER_FOLDER,
        extender::NAME,
        &found.check_extender(),
    )?;

    let mut done = Vec::new();
    if running && found.extender.is_some() {
        return Err("Close Defilade first. It is using DefiladeSE.".into());
    }
    if let Some((loader, folder)) = found.extender {
        let size = match is_archive {
            true => ctx(fs::metadata(item), "Could not read the file")?.len(),
            false => 0,
        };
        extender::install(game, &loader, &folder, size)?;
        done.push(extender::NAME.to_string());
    }
    let mut plan = found.mods;
    plan.retain(|(_, m)| only.is_none_or(|ids| ids.contains(&m.id)));
    if done.is_empty() && plan.is_empty() {
        return Err("The mods in it changed since you chose them. Add it again.".into());
    }

    let installed = mods::list(game);
    let off = mods::disabled_dir(root);
    let same = |id: &str, m: &Manifest| id.eq_ignore_ascii_case(&m.id);
    for (dir, m) in &plan {
        let name = if m.name.is_empty() { &m.id } else { &m.name };
        refuse_unless(trusted, &m.id, name, &check::folder(dir))?;
        // Also one that is switched off under F9: the game may have loaded it before that.
        let used = |o: &&mods::Mod| same(&o.id, m) && o.active_folder;
        if let Some(old) = installed.iter().find(used).filter(|_| running) {
            return Err(match old.enabled {
                true => format!(
                    "Close Defilade to update \"{name}\", or take it out of the game first."
                ),
                false => format!("Close Defilade to update \"{name}\". The game may be using it."),
            });
        }
        // Two mods in one folder would both break. It needs a free place to be turned on, too.
        let taken = root.join(&m.id).exists() || off.join(&m.id).exists();
        if taken && !installed.iter().any(|o| same(&o.id, m)) {
            return Err(format!("The folder \"{}\" in your mods folder belongs to another mod. Remove or rename that one first.", m.id));
        }
    }

    let old_of = |m: &Manifest| mods::copy_of(&installed, &m.id);
    // Everything that can still go wrong because of what is in a mod comes first.
    for (dir, m) in &plan {
        if let Some(old) = old_of(m).map(|o| mods::path_of(game, o)) {
            keep_settings(&old, dir)?;
            order::carry_over(&old, dir)?;
        }
        let source = is_archive.then(|| Source::of(item, &m.version)).flatten();
        nexus::record(dir, source)?;
    }

    ctx(fs::create_dir_all(&off), "Could not create the mods folder")?;
    for (dir, m) in plan {
        // A new mod starts turned off. An update keeps the mod on or off as it was; the old
        // version goes to mods_removed.
        let old = old_of(&m);
        let target = match old {
            Some(o) => mods::path_of(game, o),
            None => off.join(&m.id),
        };
        let kept = match old {
            Some(o) => Some(mods::retire(&game.mod_roots[o.root], &target)?),
            None => None,
        };
        if let Err(e) = move_or_undo(&dir, &target, kept.as_deref()) {
            return Err(format!("Could not install \"{}\": {e}", m.id));
        }
        done.push(if m.name.is_empty() { m.id } else { m.name });
    }
    Ok(done)
}

/// Moves a mod into its place. If that fails, the version `kept` from there comes back.
pub(crate) fn move_or_undo(from: &Path, to: &Path, kept: Option<&Path>) -> Result<()> {
    let moved = move_dir(from, to);
    if let (Err(_), Some(kept)) = (&moved, kept) {
        let _ = fs::remove_dir_all(to);
        let _ = fs::rename(kept, to);
    }
    moved
}

/// The per-user mods folder can be on another drive, where a rename isn't possible.
fn move_dir(from: &Path, to: &Path) -> Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => extender::copy_over(from, to),
    }
}

/// Mods can save data files in their own folder. Carry over those the new version lacks.
pub(crate) fn keep_settings(old: &Path, new: &Path) -> Result<()> {
    for e in ctx(fs::read_dir(old), "Could not read the old version")?.flatten() {
        let (path, target) = (e.path(), new.join(e.file_name()));
        let is_data = path.extension().is_some_and(|x| {
            ["json", "cfg", "ini"]
                .iter()
                .any(|k| x.eq_ignore_ascii_case(k))
        });
        // Our own note, and the old version's page, which the new one may no longer have.
        let ours = [nexus::RECORD, pages::FILE]
            .iter()
            .any(|n| e.file_name() == *n);
        if path.is_file() && is_data && !ours && !target.exists() {
            ctx(
                fs::copy(&path, &target),
                "Could not keep the mod's settings",
            )?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Found {
    mods: Vec<PathBuf>,
    /// DefiladeSE's stand-in library for this build of the game.
    loader: Option<PathBuf>,
    /// Set when there is a stand-in for another build.
    other_build: Option<Build>,
    extender: Option<PathBuf>,
}

fn search(dir: &Path, depth: usize, build: Build, found: &mut Found) -> Result<()> {
    if depth > 6 {
        return Ok(());
    }
    if dir.join("mod.json").is_file() {
        found.mods.push(dir.to_path_buf());
        return Ok(());
    }
    for e in ctx(fs::read_dir(dir), "Could not read the unpacked files")?.flatten() {
        let (path, name) = (e.path(), e.file_name());
        // Without following links, which could go around in circles.
        if ctx(e.file_type(), "Could not read the unpacked files")?.is_dir() {
            // The download's own top folder can have the same name.
            let wraps = ["mods", EXTENDER_FOLDER, extender::library(build)]
                .iter()
                .any(|n| path.join(n).exists());
            if name.eq_ignore_ascii_case(EXTENDER_FOLDER) && !wraps {
                found.extender = Some(path);
            } else if name != "__MACOSX" {
                search(&path, depth + 1, build, found)?;
            }
        } else {
            for b in [Build::Windows, Build::Mac] {
                if !name.eq_ignore_ascii_case(extender::library(b)) {
                    continue;
                }
                if b == build {
                    found.loader = Some(path.clone());
                } else {
                    found.other_build = Some(b);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::extender::{status, Status, DLL, MAC_DYLIB, MAC_FRAMEWORKS};
    use crate::mods::tests::{add, game, mac_game};
    use crate::removed;
    use std::fs::File;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    const LOADER: &str = "DefiladeSE -> libsentry_orig";

    pub fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let mut z = ZipWriter::new(File::create(path).unwrap());
        for (name, body) in files {
            z.start_file(*name, SimpleFileOptions::default()).unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    fn no_staging_left(dir: &Path) {
        assert!(!fs::read_dir(dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with(".dmm")));
    }

    #[test]
    fn installs_every_common_layout() {
        for prefix in ["", "cool/", "mods/cool/", "Cool-1.0/mods/cool/"] {
            let t = tempfile::tempdir().unwrap();
            let (g, z) = (game(t.path()), t.path().join("a.zip"));
            let (json, gd) = (format!("{prefix}mod.json"), format!("{prefix}lib/main.gd"));
            make_zip(&z, &[(&json, r#"{"id":"cool","name":"Cool"}"#), (&gd, "x")]);
            assert_eq!(from_zip(&g, &z).unwrap(), ["Cool"], "{prefix}");
            assert!(t.path().join("mods_disabled/cool/lib/main.gd").is_file());
            no_staging_left(t.path());
        }
    }

    #[test]
    fn remembers_the_page_of_a_7z_or_rar() {
        use crate::unpack::tests::{make_7z, make_rar, Files};
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let files: Files = &[("cool/mod.json", br#"{"id":"cool","name":"Cool"}"#)];
        for (id, kind) in [(12, "7z"), (13, "rar")] {
            let name = format!("Cool {id} 3 2026-12-21T00-23Z lFH2U6TA0.{kind}");
            let archive = t.path().join(name);
            match kind {
                "7z" => make_7z(&archive, files, 0),
                _ => make_rar(&archive, rars::ArchiveVersion::Rar50, files),
            }
            assert_eq!(from_zip(&g, &archive).unwrap(), ["Cool"]);
            let source = mods::list(&g)[0].source.clone().unwrap();
            let size = fs::metadata(&archive).unwrap().len();
            assert_eq!((source.mod_id, source.size), (id, size), "{kind}");
        }
    }

    #[test]
    fn adds_beside_a_running_game_only_what_it_does_not_use() {
        let t = tempfile::tempdir().unwrap();
        let (g, z) = (game(t.path()), t.path().join("a.zip"));
        make_zip(&z, &[("cool/mod.json", r#"{"id":"cool"}"#)]);
        let trusted = Trusted::default();
        let add = || add_beside_game(&g, &z, None, &trusted);
        assert_eq!(add().unwrap(), ["cool"]);
        assert_eq!(add().unwrap(), ["cool"], "an update of a mod that is off");
        mods::set_enabled(&g, 0, "cool", false, true).unwrap();
        assert!(add().unwrap_err().contains("Close Defilade to update"));
        assert!(mods::list(&g)[0].enabled);
        make_zip(&z, &[(DLL, LOADER), ("mods/DefiladeSE/core/x.gd", "x")]);
        assert!(add().is_err());
        no_staging_left(t.path());
    }

    #[test]
    fn a_new_mod_starts_off_and_an_update_leaves_it_as_it_was() {
        let t = tempfile::tempdir().unwrap();
        let (g, z) = (game(t.path()), t.path().join("a.zip"));
        make_zip(&z, &[("cool/mod.json", r#"{"id":"cool"}"#)]);
        from_zip(&g, &z).unwrap();
        assert!(!mods::list(&g)[0].enabled);
        mods::set_enabled(&g, 0, "cool", false, true).unwrap();
        from_zip(&g, &z).unwrap();
        let list = mods::list(&g);
        assert_eq!((list.len(), list[0].enabled), (1, true));
    }

    #[test]
    fn update_keeps_a_disabled_mod_disabled() {
        let t = tempfile::tempdir().unwrap();
        let (g, z) = (game(t.path()), t.path().join("a.zip"));
        add(&g.mod_roots[0], "cool", "");
        fs::write(g.mod_roots[0].join("cool/save.json"), "mine").unwrap();
        mods::set_enabled(&g, 0, "cool", true, false).unwrap();
        make_zip(&z, &[("cool/mod.json", r#"{"id":"cool","version":"2"}"#)]);
        from_zip(&g, &z).unwrap();
        let list = mods::list(&g);
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].version.as_str(), list[0].enabled), ("2", false));
        assert!(t.path().join("mods_disabled/cool/save.json").is_file());
    }

    #[test]
    fn a_mod_that_cannot_be_finished_changes_nothing() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let z = t.path().join("Odd 12 3 2026-12-21T00-23Z lFH2U6TA0.zip");
        add(&g.mod_roots[0], "odd", "");
        let json = r#"{"id":"odd","version":"2"}"#;
        make_zip(
            &z,
            &[("odd/mod.json", json), ("odd/dmm-source.json/x", "x")],
        );
        assert!(from_zip(&g, &z).is_err());
        assert_eq!(mods::list(&g)[0].version, "");
        assert!(!t.path().join("mods_removed").exists());
    }

    #[test]
    fn refuses_two_mods_for_one_folder() {
        let t = tempfile::tempdir().unwrap();
        let (g, z) = (game(t.path()), t.path().join("a.zip"));
        let files = [
            ("a/mod.json", r#"{"id":"Cool"}"#),
            ("b/mod.json", r#"{"id":"cool"}"#),
        ];
        make_zip(&z, &files);
        assert!(from_zip(&g, &z).unwrap_err().contains("twice"));
        assert!(mods::list(&g).is_empty());
    }

    #[test]
    fn remembers_the_download_until_it_is_replaced() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let page = |g: &Game| mods::list(g)[0].source.clone().map(|s| s.page());
        let known = "Cool 12 3 2026-12-21T00-23Z lFH2U6TA0.zip";
        // An archive can't claim to be some other mod.
        let fake = r#"{"mod_id":9,"size":1,"version":"2"}"#;
        for (name, want) in [("cool.zip", None), (known, Some(12)), ("cool.zip", None)] {
            let z = t.path().join(name);
            make_zip(
                &z,
                &[
                    ("cool/mod.json", r#"{"id":"cool","version":"2"}"#),
                    ("cool/dmm-source.json", fake),
                ],
            );
            from_zip(&g, &z).unwrap();
            let want = want.map(|id: u32| format!("https://www.nexusmods.com/defilade/mods/{id}"));
            assert_eq!(page(&g), want, "{name}");
        }
        from_zip(&g, &t.path().join(known)).unwrap();
        let json = t.path().join("mods_disabled/cool/mod.json");
        fs::write(json, r#"{"id":"cool","version":"3"}"#).unwrap();
        assert_eq!(page(&g), None);
    }

    #[test]
    fn adds_nothing_the_person_was_not_told_about() {
        let t = tempfile::tempdir().unwrap();
        let (g, z) = (game(t.path()), t.path().join("a.zip"));
        let files = [
            ("ok/mod.json", r#"{"id":"ok"}"#),
            ("ok/main.gd", "extends Node"),
            ("net/mod.json", r#"{"id":"net","name":"Net"}"#),
            ("net/lib/a.gd", "\nvar h = HTTPRequest.new()"),
        ];
        make_zip(&z, &files);
        let mut trusted = Trusted::default();
        let refused = super::add(&g, &z, None, &trusted).unwrap_err();
        assert!(refused.contains("\"Net\"") && refused.contains("lib/a.gd, line 2"));
        assert!(mods::list(&g).is_empty());
        // The harmless one can still be picked by itself.
        assert_eq!(
            super::add(&g, &z, Some(&["ok".into()]), &trusted).unwrap(),
            ["ok"]
        );
        let found = look(&g, &z, MAX_BYTES, |f| {
            let net = f.mods.iter().find(|m| m.1.id == "net").unwrap();
            Ok(check::folder(&net.0))
        });
        trusted.trust("net", &found.unwrap());
        assert_eq!(super::add(&g, &z, None, &trusted).unwrap().len(), 2);

        // Anything that says it is DefiladeSE brings program code.
        fs::write(t.path().join(DLL), "game").unwrap();
        make_zip(
            &z,
            &[(DLL, LOADER), ("mods/DefiladeSE/core/DefiladeSE.gd", "")],
        );
        assert!(super::add(&g, &z, None, &trusted)
            .unwrap_err()
            .contains(DLL));
        assert_eq!(status(&g), Status::Missing);
        assert_eq!(fs::read(t.path().join(DLL)).unwrap(), b"game");
    }

    #[test]
    fn whatever_is_installed_can_be_removed_and_put_back() {
        let t = tempfile::tempdir().unwrap();
        let (g, z) = (game(t.path()), t.path().join("a.zip"));
        // The longest name a folder can have leaves no room for the time in mods_removed.
        for (length, fits) in [(MAX_ID, true), (MAX_ID + 1, false), (250, false)] {
            let id = "x".repeat(length);
            make_zip(&z, &[("a/mod.json", &format!(r#"{{"id":"{id}"}}"#))]);
            assert_eq!(from_zip(&g, &z).is_ok(), fits, "{length}");
            if fits {
                from_zip(&g, &z).unwrap();
                mods::remove(&g, 0, &id, false).unwrap();
                let place = removed::list(&g).remove(0).place;
                removed::put_back(&g, &place, &Trusted::default()).unwrap();
                assert_eq!(mods::list(&g)[0].id, id);
            }
        }
    }

    #[test]
    fn keeps_out_of_the_folders_of_other_mods() {
        let t = tempfile::tempdir().unwrap();
        let (g, z) = (game(t.path()), t.path().join("a.zip"));
        for id in ["DefiladeSE.", "cool ", "nul", "a?b", "a/b", "x:y"] {
            make_zip(&z, &[("a/mod.json", &format!(r#"{{"id":"{id}"}}"#))]);
            assert!(from_zip(&g, &z).unwrap_err().contains("unusable"), "{id}");
        }
        make_zip(&z, &[("mod.json", r#"{"id":"cool"}"#), ("b.gd", "x")]);
        for folder in ["mods", "mods_disabled"] {
            let taken = t.path().join(folder).join("cool");
            fs::create_dir_all(&taken).unwrap();
            fs::write(taken.join("mod.json"), r#"{"id":"other"}"#).unwrap();
            assert!(from_zip(&g, &z).unwrap_err().contains("another mod"));
            assert_eq!(fs::read_dir(&taken).unwrap().count(), 1);
            fs::remove_dir_all(&taken).unwrap();
        }
    }

    #[test]
    fn rejects_bad_archives_without_touching_mods() {
        let cases: [&[(&str, &str)]; 4] = [
            &[("readme.txt", "hi")],
            &[("a/mod.json", r#"{"id":"../evil"}"#)],
            &[("../evil.txt", "x"), ("a/mod.json", r#"{"id":"a"}"#)],
            &[("libsentry.windows.release.x86_64.dll", "libsentry_orig")],
        ];
        for files in cases {
            let t = tempfile::tempdir().unwrap();
            let (g, z) = (game(t.path()), t.path().join("a.zip"));
            make_zip(&z, files);
            assert!(from_zip(&g, &z).is_err(), "{files:?}");
            assert!(mods::list(&g).is_empty());
            assert!(!t.path().parent().unwrap().join("evil.txt").exists());
            no_staging_left(t.path());
        }
    }

    #[test]
    fn installs_the_mac_extender_and_refuses_the_other_version() {
        let script = "const SE_VERSION := \"1.2\"";
        for prefix in ["", "DefiladeSE/", "DefiladeSE-Mac/"] {
            let t = tempfile::tempdir().unwrap();
            let (g, z) = (mac_game(t.path()), t.path().join("se.zip"));
            let file = |name: &str| format!("{prefix}{name}");
            let gd = file("DefiladeSE/core/DefiladeSE.gd");
            let resource_fork = format!("__MACOSX/{prefix}._{MAC_DYLIB}");

            make_zip(&z, &[(&file(DLL), LOADER), (&gd, script)]);
            assert!(from_zip(&g, &z).unwrap_err().contains("Windows version"));
            assert_eq!(status(&g), Status::Missing);

            make_zip(
                &z,
                &[
                    (&file(MAC_DYLIB), LOADER),
                    (&gd, script),
                    (&resource_fork, "x"),
                ],
            );
            from_zip(&g, &z).unwrap();
            assert_eq!(status(&g), Status::Installed, "{prefix}");
            assert_eq!(extender::version(&g).unwrap(), "1.2");
            let frameworks = t.path().join(MAC_FRAMEWORKS);
            let live = fs::read_to_string(frameworks.join(MAC_DYLIB)).unwrap();
            assert_eq!(live, "game");
            assert_eq!(fs::read_dir(frameworks).unwrap().count(), 1);
        }
        let t = tempfile::tempdir().unwrap();
        let (g, z) = (game(t.path()), t.path().join("se.zip"));
        make_zip(&z, &[(MAC_DYLIB, LOADER), ("DefiladeSE/a.gd", "x")]);
        assert!(from_zip(&g, &z).unwrap_err().contains("Mac version"));
    }

    #[test]
    fn installs_and_updates_the_extender_without_arming_it() {
        let t = tempfile::tempdir().unwrap();
        let (g, z) = (game(t.path()), t.path().join("se.zip"));
        let live = t.path().join(DLL);
        fs::write(&live, "game").unwrap();
        assert_eq!(status(&g), Status::Missing);
        make_zip(
            &z,
            &[
                (DLL, "DefiladeSE -> libsentry_orig.dll"),
                (
                    "mods/DefiladeSE/core/DefiladeSE.gd",
                    "const SE_VERSION := \"1.2\"",
                ),
                ("mods/example/mod.json", r#"{"id":"example"}"#),
            ],
        );
        for _ in 0..2 {
            from_zip(&g, &z).unwrap();
            assert_eq!(status(&g), Status::Installed);
            assert_eq!(fs::read_to_string(&live).unwrap(), "game");
            assert!(mods::list(&g).is_empty());
            fs::write(g.mod_roots[0].join("DefiladeSE/settings.cfg"), "mine").unwrap();
        }
        assert!(g.mod_roots[0].join("DefiladeSE/settings.cfg").is_file());
        assert_eq!(extender::version(&g).unwrap(), "1.2");
        let size = fs::metadata(&z).unwrap().len();
        assert_eq!(extender::installed_zip_size(&g), Some(size));

        // A copy put there by hand no longer matches the record.
        let script = g.mod_roots[0].join("DefiladeSE/core/DefiladeSE.gd");
        fs::write(script, "const SE_VERSION := \"1.3\"").unwrap();
        assert_eq!(extender::installed_zip_size(&g), None);
    }

    #[test]
    fn an_update_goes_to_the_copy_that_is_on() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let put = |dir: &str, priority: i64| {
            let dir = t.path().join(dir);
            fs::create_dir_all(&dir).unwrap();
            let json = format!(r#"{{"id":"cool","version":"1","priority":{priority}}}"#);
            fs::write(dir.join("mod.json"), json).unwrap();
        };
        put("mods_disabled/cool", 1);
        put("mods/cool", 100);
        let z = t.path().join("a.zip");
        make_zip(&z, &[("mod.json", r#"{"id":"cool","version":"2"}"#)]);
        from_zip(&g, &z).unwrap();
        let on = mods::list(&g).into_iter().find(|m| m.enabled).unwrap();
        assert_eq!(on.version, "2");
    }

    #[test]
    fn clears_what_a_crash_left_and_nothing_else() {
        let t = tempfile::tempdir().unwrap();
        let g = game(t.path());
        let dirs = ["1", "2", "2x", ""].map(|n| t.path().join(format!("{STAGING}{n}")));
        for dir in &dirs {
            fs::create_dir_all(dir).unwrap();
        }
        let old = std::time::SystemTime::now() - 2 * LEFT_BEHIND;
        for dir in [&dirs[0], &dirs[2], &dirs[3]] {
            let Ok(dir) = File::open(dir) else {
                return; // Windows doesn't open folders this way.
            };
            dir.set_modified(old).unwrap();
        }
        drop(Staging::new(&g).unwrap());
        assert_eq!(dirs.map(|d| d.exists()), [false, true, true, true]);
    }

    #[test]
    fn an_update_keeps_what_the_mod_saved_but_not_its_old_page() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join("old"), t.path().join("new"));
        fs::create_dir_all(&new).unwrap();
        fs::create_dir_all(&old).unwrap();
        for file in ["saved.json", pages::FILE, nexus::RECORD] {
            fs::write(old.join(file), "{}").unwrap();
        }
        keep_settings(&old, &new).unwrap();
        let there = |file: &str| new.join(file).exists();
        assert!(there("saved.json") && !there(pages::FILE) && !there(nexus::RECORD));
    }
}
