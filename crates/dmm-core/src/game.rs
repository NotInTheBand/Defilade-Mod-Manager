//! Locates Steam, the game folder and the folders mods are loaded from.

use serde::Serialize;
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "5246700";
const GAME_FOLDER: &str = "Defilade";
/// Beside each mods folder. Holds what was removed or replaced, with the time in front.
pub(crate) const REMOVED_FOLDER: &str = "mods_removed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Build {
    /// Defilade.exe, run natively or through Proton.
    Windows,
    /// Defilade.app.
    Mac,
}

#[derive(Debug, Clone, Serialize)]
pub struct Game {
    pub dir: PathBuf,
    pub build: Build,
    /// Folders the game loads mods from. New mods go into the first.
    pub mod_roots: Vec<PathBuf>,
    /// Where DefiladeSE keeps its settings, including mods switched off in its F9 menu.
    pub loader_config: Option<PathBuf>,
}

impl Game {
    /// Accepts the game folder, or a Defilade.app inside it.
    pub fn at(path: &Path) -> Option<Game> {
        let dir = if path.extension().is_some_and(|e| e == "app") {
            path.parent()?
        } else {
            path
        };
        let build = if dir.join("Defilade.exe").is_file() && dir.join("Defilade.pck").is_file() {
            Build::Windows
        } else if dir.join("Defilade.app/Contents/MacOS").is_dir() {
            Build::Mac
        } else {
            return None;
        };
        let user_data = user_data_dir(dir, build);
        let user_mods = user_data.as_ref().map(|d| d.join("mods"));
        let game_mods = std::iter::once(dir.join("mods"));
        // The same folders, in the same order, as DefiladeSE itself searches.
        let mod_roots = match build {
            Build::Windows => game_mods.chain(user_mods).collect(),
            Build::Mac => user_mods.into_iter().chain(game_mods).collect(),
        };
        Some(Game {
            dir: dir.to_path_buf(),
            build,
            mod_roots,
            loader_config: user_data.map(|d| d.join("defiladese_config.json")),
        })
    }

    /// The game in or around a folder the person chose, such as Steam's library or the game's
    /// `mods` folder.
    pub fn near(path: &Path) -> Option<Game> {
        let inside = ["", "common", "steamapps/common"];
        let below = inside.map(|dir| path.join(dir).join(GAME_FOLDER));
        let above = path.ancestors().take(4).map(PathBuf::from);
        above.chain(below).find_map(|dir| Game::at(&dir))
    }

    /// Steam's number for the installed version of the game. It changes with every update.
    pub fn steam_build(&self) -> Option<String> {
        let apps = self.dir.parent()?.parent()?;
        let acf = std::fs::read_to_string(manifest(apps)).ok()?;
        vdf_values(&acf, "buildid").into_iter().next()
    }

    /// When Steam last updated the game, in seconds since 1970.
    pub fn steam_updated(&self) -> Option<u64> {
        let apps = self.dir.parent()?.parent()?;
        let acf = std::fs::read_to_string(manifest(apps)).ok()?;
        vdf_values(&acf, "LastUpdated").first()?.parse().ok()
    }

    /// False while Steam is updating or checking the game.
    pub fn steam_is_done(&self) -> bool {
        let apps = self.dir.parent().and_then(Path::parent);
        let acf = apps.and_then(|apps| std::fs::read_to_string(manifest(apps)).ok());
        // 4 means "fully installed" and nothing else.
        acf.is_none_or(|acf| vdf_values(&acf, "StateFlags") == ["4"])
    }

    pub fn detect() -> Option<Game> {
        steam_roots().iter().find_map(|r| find_in_steam(r))
    }
}

/// The time and the name that `mods::retire` puts together.
pub(crate) fn split_removed(entry: &str) -> Option<(u64, &str)> {
    let (time, name) = entry.split_once('-')?;
    Some((time.parse().ok()?, name))
}

/// A mod folder's name, without the time it was removed.
pub(crate) fn own_folder_name(dir: &Path) -> String {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let is_removed = dir.parent().is_some_and(|p| p.ends_with(REMOVED_FOLDER));
    match split_removed(&name) {
        Some((_, own)) if is_removed => own.into(),
        _ => name.into(),
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Godot's per-user folder for the game (saves, logs and a second mods folder).
fn user_data_dir(game_dir: &Path, build: Build) -> Option<PathBuf> {
    let godot = Path::new("Godot/app_userdata/Defilade");
    match build {
        Build::Mac => Some(
            env_path("HOME")?
                .join("Library/Application Support")
                .join(godot),
        ),
        Build::Windows if cfg!(windows) => Some(env_path("APPDATA")?.join(godot)),
        // Under Proton the Windows user folder lives in the game's prefix.
        Build::Windows => Some(
            game_dir
                .parent()?
                .parent()?
                .join("compatdata")
                .join(APP_ID)
                .join("pfx/drive_c/users/steamuser/AppData/Roaming")
                .join(godot),
        ),
    }
}

fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        if let Ok(p) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Software\\Valve\\Steam")
            .and_then(|k| k.get_value::<String, _>("SteamPath"))
        {
            roots.push(PathBuf::from(p));
        }
        if let Some(p) = env_path("ProgramFiles(x86)") {
            roots.push(p.join("Steam"));
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(h) = env_path("HOME") {
        roots.push(h.join("Library/Application Support/Steam"));
    }
    #[cfg(target_os = "linux")]
    if let Some(h) = env_path("HOME") {
        for p in [
            ".local/share/Steam",
            ".steam/steam",
            ".steam/root",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            "snap/steam/common/.local/share/Steam",
        ] {
            roots.push(h.join(p));
        }
    }
    roots
}

fn find_in_steam(steam: &Path) -> Option<Game> {
    let mut libraries = vec![steam.to_path_buf()];
    if let Ok(vdf) = std::fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")) {
        libraries.extend(vdf_values(&vdf, "path").into_iter().map(PathBuf::from));
    }
    // A copy left behind in another library isn't the one Steam starts.
    libraries.sort_by_key(|lib| !manifest(&lib.join("steamapps")).is_file());
    libraries.iter().find_map(|lib| {
        let apps = lib.join("steamapps");
        let folder = std::fs::read_to_string(manifest(&apps))
            .ok()
            .and_then(|acf| vdf_values(&acf, "installdir").into_iter().next())
            .unwrap_or_else(|| GAME_FOLDER.into());
        Game::at(&apps.join("common").join(folder))
    })
}

/// Steam's own notes about the game, given a library's `steamapps` folder.
fn manifest(apps: &Path) -> PathBuf {
    apps.join(format!("appmanifest_{APP_ID}.acf"))
}

/// Reads every `"key"  "value"` line for one key from a Steam VDF file.
fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let prefix = format!("\"{key}\"");
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix(&prefix)?.trim();
            let value = rest.strip_prefix('"')?.strip_suffix('"')?;
            Some(value.replace("\\\\", "\\"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reads_vdf_paths() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"I:\\\\SteamLibrary\"\n\t\t\"label\"\t\t\"\"\n\t}\n}";
        assert_eq!(vdf_values(vdf, "path"), ["I:\\SteamLibrary"]);
    }

    #[test]
    fn finds_game_in_a_second_library() {
        let t = tempfile::tempdir().unwrap();
        let (steam, lib) = (t.path().join("steam"), t.path().join("my lib"));
        let game = lib.join("steamapps/common/Defilade");
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("Defilade.exe"), "").unwrap();
        fs::write(game.join("Defilade.pck"), "").unwrap();
        let path = lib.to_str().unwrap().replace('\\', "\\\\");
        fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!("\"path\"\t\t\"{path}\""),
        )
        .unwrap();
        let found = find_in_steam(&steam).unwrap();
        assert_eq!(found.build, Build::Windows);
        assert!(found.mod_roots[0].ends_with("Defilade/mods"));
    }

    #[test]
    fn recognises_the_mac_app() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("Defilade.app/Contents/MacOS")).unwrap();
        assert_eq!(Game::at(t.path()).unwrap().build, Build::Mac);
        assert_eq!(
            Game::at(&t.path().join("Defilade.app")).unwrap().dir,
            t.path()
        );
    }

    #[test]
    fn finds_the_game_near_the_chosen_folder() {
        let t = tempfile::tempdir().unwrap();
        let game = t.path().join("steamapps/common/Defilade");
        fs::create_dir_all(game.join("mods/a")).unwrap();
        fs::create_dir_all(t.path().join("steamapps/common/Other")).unwrap();
        fs::write(game.join("Defilade.exe"), "").unwrap();
        fs::write(game.join("Defilade.pck"), "").unwrap();
        for chosen in ["", "steamapps", "steamapps/common"] {
            assert_eq!(Game::near(&t.path().join(chosen)).unwrap().dir, game);
        }
        for chosen in ["", "mods", "mods/a"] {
            let found = Game::near(&game.join(chosen)).unwrap();
            assert!(found.dir.ends_with("steamapps/common/Defilade"));
        }
        assert!(Game::near(&t.path().join("steamapps/common/Other")).is_none());
    }

    #[test]
    fn rejects_other_folders() {
        assert!(Game::at(tempfile::tempdir().unwrap().path()).is_none());
    }
}
