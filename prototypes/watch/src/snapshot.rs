//! Copies the small files a player would miss, and leaves out what the game can make again.

use std::collections::BTreeMap;
use std::fs;
use std::io::Result;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

/// In Defilade's user folder. `solo_split` is how the menu and the battle, two processes,
/// talk to each other. `mods` belongs to the manager.
const SKIP: [&str; 7] = [
    "logs",
    "mods",
    "play_logs",
    "sentry",
    "shader_cache",
    "solo_split",
    "vulkan",
];

type Files = BTreeMap<PathBuf, (u64, SystemTime)>;

fn list(root: &Path) -> Result<Files> {
    fn walk(root: &Path, at: &Path, out: &mut Files) -> Result<()> {
        for e in fs::read_dir(root.join(at))? {
            let e = e?;
            let path = at.join(e.file_name());
            if at.as_os_str().is_empty() && SKIP.iter().any(|s| e.file_name() == *s) {
                continue;
            }
            // Doesn't follow links, so a mod can't point a restore at some other folder.
            let meta = e.metadata()?;
            if meta.is_dir() {
                walk(root, &path, out)?;
            } else if meta.is_file() {
                out.insert(path, (meta.len(), meta.modified()?));
            }
        }
        Ok(())
    }
    let mut out = Files::new();
    walk(root, Path::new(""), &mut out)?;
    Ok(out)
}

fn copy(from: &Path, to: &Path, files: &Files) -> Result<()> {
    for (path, (_, modified)) in files {
        let target = to.join(path);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::copy(from.join(path), &target)?;
        fs::File::options()
            .write(true)
            .open(&target)?
            .set_modified(*modified)?;
    }
    Ok(())
}

fn changed(from: &Path, before: &Files, now: &Files, copy: &Path) -> Vec<String> {
    let differs = |p: &PathBuf| fs::read(from.join(p)).ok() != fs::read(copy.join(p)).ok();
    let gone = before.keys().filter(|p| !now.contains_key(*p));
    let new = now.keys().filter(|p| !before.contains_key(*p));
    let edited = now.keys().filter(|p| before.contains_key(*p) && differs(p));
    gone.map(|p| format!("deleted {}", p.display()))
        .chain(new.map(|p| format!("new {}", p.display())))
        .chain(edited.map(|p| format!("changed {}", p.display())))
        .collect()
}

pub fn measure(root: &Path) {
    // Something like what a real player has: small settings, one campaign, big recordings.
    let make = |path: &str, size: usize, with: u8| {
        let p = root.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![with; size]).unwrap();
    };
    make("campaigns/front.json", 160_000, 1);
    make("load_progress.cfg", 44_000, 1);
    make("match_sheets.cfg", 24_000, 1);
    for i in 0..12 {
        make(&format!("small{i}.cfg"), 200, 1);
    }
    make("play_logs/rec.jsonl", 50_000_000, 1);
    let kept = root.with_extension("snapshot");
    let _ = fs::remove_dir_all(&kept);

    let t = Instant::now();
    let before = list(root).unwrap();
    copy(root, &kept, &before).unwrap();
    println!("snapshot of {} files: {:?}", before.len(), t.elapsed());

    make("campaigns/front.json", 160_000, 2);
    fs::remove_file(root.join("small3.cfg")).unwrap();
    make("dropped.cfg", 10, 2);

    let t = Instant::now();
    let now = list(root).unwrap();
    let what = changed(root, &before, &now, &kept);
    println!("comparison: {:?}\n  {}", t.elapsed(), what.join("\n  "));
    assert_eq!(what.len(), 3);

    // Keeps the modded versions, so that undoing can itself be undone.
    let t = Instant::now();
    let modded = root.with_extension("modded");
    let _ = fs::remove_dir_all(&modded);
    copy(root, &modded, &now).unwrap();
    for p in now.keys().filter(|p| !before.contains_key(*p)) {
        fs::remove_file(root.join(p)).unwrap();
    }
    copy(&kept, root, &before).unwrap();
    println!("restore: {:?}", t.elapsed());
    assert_eq!(list(root).unwrap(), before);
    assert!(changed(root, &before, &list(root).unwrap(), &kept).is_empty());
    assert!(root.join("play_logs/rec.jsonl").is_file());
}
