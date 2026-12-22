//! A trial of packing a mod for Nexus Mods: says what its author should look at first, writes
//! the zip, and installs that zip into an empty game to see that it works:
//!
//! cargo run -p dmm-core --example pack_mod -- <folder for the zips> <mod folder>...

use dmm_core::{check, game::Game, install, mistakes, mods::Manifest};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use zip::{write::SimpleFileOptions, ZipWriter};

/// Left out of the zip: things tools and the game leave in a mod's folder.
fn is_leftover(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with('.')
        || ["dmm-source.json", "thumbs.db", "desktop.ini", "__macosx"].contains(&name.as_str())
        || [".bak", ".log", ".tmp", ".import", ".uid", "~"]
            .iter()
            .any(|end| name.ends_with(end))
}

fn files(dir: &Path, at: &Path, take: &mut Vec<PathBuf>, leave: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir.join(at)).unwrap().flatten() {
        let path = at.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if is_leftover(&entry.file_name().to_string_lossy()) || kind.is_symlink() {
            leave.push(path);
        } else if kind.is_dir() {
            files(dir, &path, take, leave);
        } else {
            take.push(path);
        }
    }
}

/// What the author should look at before other people get this.
fn remarks(dir: &Path, m: &Manifest) -> Vec<String> {
    let mut out = vec![];
    if ["", "you", "local", "project", "yourname", "unknown"]
        .contains(&m.author.to_lowercase().as_str())
    {
        out.push(format!("the author is {:?}", m.author));
    }
    if m.version.is_empty() || m.description.is_empty() {
        out.push("the version or description is missing".into());
    }
    for f in check::folder(dir).iter().filter(|f| f.asks) {
        out.push(format!(
            "players will be asked: {} ({})",
            f.text,
            f.places.join(", ")
        ));
    }
    out
}

fn pack(dir: &Path, m: &Manifest, zip: &Path) -> (usize, Vec<PathBuf>) {
    let (mut take, mut leave) = (vec![], vec![]);
    files(dir, Path::new(""), &mut take, &mut leave);
    take.sort();
    let mut out = ZipWriter::new(File::create(zip).unwrap());
    for file in &take {
        // `mods/<id>/` works by hand as well: unpack it into the game's folder.
        let inside = file.to_string_lossy().replace('\\', "/");
        out.start_file(
            format!("mods/{}/{inside}", m.id),
            SimpleFileOptions::default(),
        )
        .unwrap();
        std::io::copy(&mut File::open(dir.join(file)).unwrap(), &mut out).unwrap();
    }
    out.finish().unwrap();
    (take.len(), leave)
}

/// Installs the zip the way a player would, and checks the scripts that arrive.
fn arrives(zip: &Path, dir: &Path, m: &Manifest) -> Result<String, String> {
    let game_dir = tempfile::tempdir().unwrap();
    for name in ["Defilade.exe", "Defilade.pck"] {
        File::create(game_dir.path().join(name)).unwrap();
    }
    fs::create_dir(game_dir.path().join("mods")).unwrap();
    let game = Game::at(game_dir.path()).ok_or("no game")?;
    install::from_zip(&game, zip)?;
    let there = game_dir.path().join("mods").join(&m.id);
    let (mut take, mut leave) = (vec![], vec![]);
    files(dir, Path::new(""), &mut take, &mut leave);
    for file in &take {
        if fs::read(dir.join(file)).ok() != fs::read(there.join(file)).ok() {
            return Err(format!("{} arrived changed", file.display()));
        }
    }
    let config = dmm_core::developer::Config {
        mods: vec![m.id.clone()],
        ..Default::default()
    };
    let checked = mistakes::check(&game, &config);
    let mistakes: Vec<_> = checked
        .mistakes
        .iter()
        .map(|m| format!("\n    look at: {} {}", m.file, m.text))
        .collect();
    Ok(format!(
        "installs, {} scripts{}",
        checked.scripts,
        mistakes.concat()
    ))
}

fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let (out, dirs) = args.split_first().expect("give a folder for the zips");
    fs::create_dir_all(out).unwrap();
    for dir in dirs {
        let m = match Manifest::read(dir) {
            Ok(m) => m,
            Err(e) => {
                println!("{}: {e}", dir.display());
                continue;
            }
        };
        // The id and version become a file name, so only plain characters stay.
        let plain = |s: &str| {
            s.replace(
                |c: char| !c.is_ascii_alphanumeric() && !"._-".contains(c),
                "_",
            )
        };
        let zip = out.join(format!("{}-{}.zip", plain(&m.id), plain(&m.version)));
        let (count, left_out) = pack(dir, &m, &zip);
        println!(
            "{} {}: {count} files, left out {left_out:?}",
            m.id, m.version
        );
        println!(
            "    {}",
            arrives(&zip, dir, &m).unwrap_or_else(|e| format!("FAILS: {e}"))
        );
        for remark in remarks(dir, &m) {
            println!("    look at: {remark}");
        }
    }
}
