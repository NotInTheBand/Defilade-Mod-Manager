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
    let tmp = unfinished(to);
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    // A new file, so nothing is written through a link left at this name.
    let _ = fs::remove_file(&tmp);
    let written = fs::File::create_new(&tmp).and_then(|mut file| {
        fill(&mut file)?;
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
