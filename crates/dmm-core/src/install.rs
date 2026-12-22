//! Installs mods, or DefiladeSE itself, from a .zip file.

use crate::{
    ctx, extender,
    extender::EXTENDER_FOLDER,
    game::{Build, Game},
    mods::{self, is_plain_name, Manifest},
    nexus::{self, Source},
    order, Result,
};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

const MAX_FILES: usize = 50_000;
const MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// Deletes the unpacked files however the install ends.
struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Returns the names of what was installed. Nothing in the game changes until the whole
/// archive has been unpacked and checked.
pub fn from_zip(game: &Game, archive: &Path) -> Result<Vec<String>> {
    let root = game.mod_roots.first().ok_or("No mod folder found")?;
    // Next to `mods`, so the finished mod can be moved into place in one step.
    let staging = Staging(mods::sibling(
        root,
        &format!(".dmm-staging-{}", std::process::id()),
    ));
    let _ = fs::remove_dir_all(&staging.0);
    ctx(
        fs::create_dir_all(&staging.0),
        "Could not create a working folder",
    )?;
    unpack(archive, &staging.0)?;

    let mut found = Found::default();
    search(&staging.0, 0, game.build, &mut found)?;

    let mut plan = Vec::new();
    for dir in found.mods {
        let mut m = Manifest::read(&dir)?;
        if m.id.is_empty() && dir != staging.0 {
            // Like the loader, fall back to the folder's name.
            m.id = dir.file_name().unwrap_or_default().to_string_lossy().into();
        }
        if !is_plain_name(&m.id) || m.id.eq_ignore_ascii_case(EXTENDER_FOLDER) {
            return Err(format!("mod.json has an unusable id: \"{}\"", m.id));
        }
        if plan.iter().any(|(_, p): &(PathBuf, Manifest)| p.id == m.id) {
            return Err(format!("The archive contains \"{}\" twice", m.id));
        }
        plan.push((dir, m));
    }

    let mut done = Vec::new();
    if let (None, Some(build)) = (&found.loader, found.other_build) {
        let (this, needed) = match build {
            Build::Windows => ("Windows", "Mac"),
            Build::Mac => ("Mac", "Windows"),
        };
        return Err(format!("This is the {this} version of DefiladeSE. Download the {needed} version from its Nexus Mods page."));
    }
    match (found.loader, found.extender) {
        (Some(loader), Some(folder)) => {
            let size = ctx(fs::metadata(archive), "Could not read the file")?.len();
            extender::install(game, &loader, &folder, size)?;
            done.push("Defilade Script Extender".to_string());
            // The download also carries an example mod for modders. Leave it out.
            plan.clear();
        }
        (None, None) if plan.is_empty() => {
            return Err("No mod.json found in this archive, so it can't be installed automatically. Check the mod's page for its own instructions.".into())
        }
        (None, None) => {}
        _ => return Err("This looks like DefiladeSE, but part of it is missing from the archive.".into()),
    }

    ctx(fs::create_dir_all(root), "Could not create the mods folder")?;
    for (dir, m) in plan {
        // An update keeps the mod on or off as it was; the old version goes to mods_removed.
        let old = mods::list(game).into_iter().find(|o| o.id == m.id);
        let target = match &old {
            Some(o) => mods::path_of(game, o),
            None => root.join(&m.id),
        };
        let kept = match &old {
            Some(o) => Some(mods::retire(&game.mod_roots[o.root], &target)?),
            None => None,
        };
        if let Err(e) = move_dir(&dir, &target) {
            // Put the old version back.
            if let Some(kept) = &kept {
                let _ = fs::remove_dir_all(&target);
                let _ = fs::rename(kept, &target);
            }
            return Err(format!("Could not install \"{}\": {e}", m.id));
        }
        if let Some(kept) = &kept {
            keep_settings(kept, &target)?;
            order::carry_over(kept, &target)?;
        }
        nexus::record(&target, Source::of(archive, &m.version))?;
        done.push(if m.name.is_empty() { m.id } else { m.name });
    }
    Ok(done)
}

/// The per-user mods folder can be on another drive, where a rename isn't possible.
fn move_dir(from: &Path, to: &Path) -> Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => extender::copy_over(from, to),
    }
}

/// Mods can save data files in their own folder. Carry over those the new version lacks.
fn keep_settings(old: &Path, new: &Path) -> Result<()> {
    for e in ctx(fs::read_dir(old), "Could not read the old version")?.flatten() {
        let (path, target) = (e.path(), new.join(e.file_name()));
        let is_data = path.extension().is_some_and(|x| {
            ["json", "cfg", "ini"]
                .iter()
                .any(|k| x.eq_ignore_ascii_case(k))
        });
        let ours = e.file_name() == nexus::RECORD;
        if path.is_file() && is_data && !ours && !target.exists() {
            ctx(
                fs::copy(&path, &target),
                "Could not keep the mod's settings",
            )?;
        }
    }
    Ok(())
}

fn unpack(archive: &Path, to: &Path) -> Result<()> {
    let bad = |e: zip::result::ZipError| format!("Could not read the .zip file: {e}");
    let file = ctx(File::open(archive), "Could not open the file")?;
    let mut zip = ZipArchive::new(file).map_err(bad)?;
    if zip.len() > MAX_FILES {
        return Err("The archive has too many files".into());
    }
    let mut left = MAX_BYTES;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(bad)?;
        let rel = entry
            .enclosed_name()
            .ok_or("The archive has a file that would unpack outside its folder")?;
        let out = to.join(rel);
        if entry.is_dir() {
            ctx(fs::create_dir_all(&out), "Could not unpack")?;
            continue;
        }
        if entry.is_symlink() {
            return Err("The archive contains links, which are not supported".into());
        }
        if let Some(p) = out.parent() {
            ctx(fs::create_dir_all(p), "Could not unpack")?;
        }
        let mut f = ctx(File::create(&out), "Could not unpack")?;
        // Count real bytes; the size an archive states can be false.
        let n = ctx(
            std::io::copy(&mut (&mut entry).take(left + 1), &mut f),
            "Could not unpack",
        )?;
        ctx(f.flush(), "Could not unpack")?;
        left = left
            .checked_sub(n)
            .ok_or("The archive is too large when unpacked")?;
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
        if path.is_dir() {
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
mod tests {
    use super::*;
    use crate::extender::{status, Status, DLL, MAC_DYLIB, MAC_FRAMEWORKS};
    use crate::mods::tests::{add, game, mac_game};
    use zip::{write::SimpleFileOptions, ZipWriter};

    const LOADER: &str = "DefiladeSE -> libsentry_orig";

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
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
            assert!(g.mod_roots[0].join("cool/lib/main.gd").is_file());
            no_staging_left(t.path());
        }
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
        let json = g.mod_roots[0].join("cool/mod.json");
        fs::write(json, r#"{"id":"cool","version":"3"}"#).unwrap();
        assert_eq!(page(&g), None);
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
}
