//! Replacing files so that neither a crash nor anything left in the way spoils them.

use std::path::{Path, PathBuf};
use std::{fs, io};

/// What a file is called while it is being written.
pub(crate) fn unfinished(to: &Path) -> PathBuf {
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".dmm-tmp");
    to.with_file_name(name)
}

/// Writes one file in a single step, so neither a crash nor a power cut leaves half of it.
pub(crate) fn replace(
    to: &Path,
    fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    replace_through(unfinished(to), to, fill)
}

/// The same, with `tmp` as the name it has while it is being written.
pub(crate) fn replace_through(
    tmp: PathBuf,
    to: &Path,
    fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let (tmp, mut file) = new_file(tmp)?;
    let written = fill(&mut file).and_then(|()| {
        file.sync_all()?;
        drop(file);
        writable(to);
        fs::rename(&tmp, to)
    });
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// How many other names are tried while something is in the way.
const MAX_TRIES: usize = 100;

/// Always a new file, so nothing is written through a link left at this name. What can't be
/// removed, such as a folder, gets a name beside it.
fn new_file(wanted: PathBuf) -> io::Result<(PathBuf, fs::File)> {
    let name = wanted.file_name().unwrap_or_default().to_os_string();
    let mut path = wanted.clone();
    let mut n = 0;
    loop {
        writable(&path);
        let _ = fs::remove_file(&path);
        match fs::File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(_) if n < MAX_TRIES && path.symlink_metadata().is_ok() => {
                n += 1;
                let mut other = std::ffi::OsString::from(format!("{n}-"));
                other.push(&name);
                path = wanted.with_file_name(other);
            }
            Err(e) => return Err(e),
        }
    }
}

/// Gives a folder another name if it is where a file of ours belongs. True if there was one.
pub(crate) fn make_way(file: &Path) -> io::Result<bool> {
    let is_folder = file.symlink_metadata().is_ok_and(|m| {
        // Windows doesn't replace a link to a folder either.
        #[cfg(windows)]
        let link = std::os::windows::fs::FileTypeExt::is_symlink_dir(&m.file_type());
        #[cfg(not(windows))]
        let link = false;
        m.is_dir() || link
    });
    if is_folder {
        put_aside(file)?;
    }
    Ok(is_folder)
}

/// Renames something to a free name beside it that nothing looks for.
pub(crate) fn put_aside(path: &Path) -> io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let names = (1..).map(|n| path.with_file_name(format!("{name}.{n}.dmm-old")));
    let mut free = names.filter(|p| p.symlink_metadata().is_err());
    fs::rename(path, free.next().unwrap_or_default())
}

/// Whether a file holds exactly this. Doesn't read one of another size, which could be huge.
pub(crate) fn holds(file: &Path, bytes: &[u8]) -> bool {
    let fits = fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64);
    fits && fs::read(file).is_ok_and(|b| b == bytes)
}

/// Windows doesn't replace a file that is marked read-only. Other systems don't mind.
pub(crate) fn writable(file: &Path) {
    #[cfg(windows)]
    if let Ok(meta) = fs::symlink_metadata(file) {
        let mut permissions = meta.permissions();
        if meta.is_file() && permissions.readonly() {
            #[allow(clippy::permissions_set_readonly_false)] // Only harmful on Unix.
            permissions.set_readonly(false);
            let _ = fs::set_permissions(file, permissions);
        }
    }
    #[cfg(not(windows))]
    let _ = file;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Puts folders at every name that would be tried, so that nothing can be written.
    pub(crate) fn block(tmp: &Path) -> Vec<PathBuf> {
        let name = tmp.file_name().unwrap().to_string_lossy();
        let others = (1..=MAX_TRIES).map(|n| tmp.with_file_name(format!("{n}-{name}")));
        let all: Vec<_> = std::iter::once(tmp.into()).chain(others).collect();
        all.iter().for_each(|p| fs::create_dir(p).unwrap());
        all
    }

    #[test]
    fn writes_past_whatever_is_in_the_way() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("a.json");
        fs::create_dir_all(unfinished(&file).join("x")).unwrap();
        for text in ["one", "two"] {
            replace(&file, |f| io::Write::write_all(f, text.as_bytes())).unwrap();
            assert!(holds(&file, text.as_bytes()) && !holds(&file, b"on"));
        }
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), 2);

        fs::remove_file(&file).unwrap();
        fs::create_dir_all(file.join("x")).unwrap();
        assert!(replace(&file, |_| Ok(())).is_err());
        assert!(make_way(&file).unwrap() && !make_way(&file).unwrap());
        replace(&file, |_| Ok(())).unwrap();
        assert!(t.path().join("a.json.1.dmm-old/x").is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn never_writes_json_through_a_link() {
        let t = tempfile::tempdir().unwrap();
        let (file, other) = (t.path().join("a.json"), t.path().join("other"));
        fs::write(&other, "private").unwrap();
        std::os::unix::fs::symlink(&other, t.path().join("a.json.tmp")).unwrap();
        crate::write_json(&file, &serde_json::json!({}), "").unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "private");
        assert_eq!(fs::read_to_string(&file).unwrap(), "{}");
    }
}
