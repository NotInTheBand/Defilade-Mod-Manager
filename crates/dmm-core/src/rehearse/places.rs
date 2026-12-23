//! The made-up computer that a rehearsal plays on.

use super::read::GAP;

pub const GAME: &str = "C:/Steam/steamapps/common/Defilade";
pub const HOME: &str = "C:/Users/you";
pub const USER: &str = "C:/Users/you/AppData/Roaming/Godot/app_userdata/Defilade";

#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// In the mod's own folder, by its path in there.
    Own(String),
    /// In another mod's folder. A gap if any of them.
    Mod(String),
    /// Beside the game's program, or in the folder with the player's data.
    Game(String),
    User(String),
    /// Inside the game's pack, or something every program may look at.
    Harmless,
    Outside(String),
    Unknown,
}

/// The whole path, without `..` and the like. `None` if nobody can tell where it starts.
pub fn whole(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    if path.starts_with(GAP) || path.is_empty() {
        return None;
    }
    let path = match path.strip_prefix("user://") {
        Some(rest) => format!("{USER}/{rest}"),
        None if path.starts_with('/') || path.contains(':') => path,
        None => format!("{GAME}/{path}"),
    };
    let server = path.starts_with("//");
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part.trim_end_matches(' ') {
            "" | "." => {}
            ".." if parts.len() > 1 => _ = parts.pop(),
            ".." => {}
            _ => parts.push(part),
        }
    }
    let start = match path.starts_with('/') {
        true if server => "//",
        true => "/",
        false => "",
    };
    Some(start.to_string() + &parts.join("/"))
}

pub fn place(path: &str, id: &str) -> Place {
    if path.starts_with("res://") || path.starts_with("uid://") {
        return Place::Harmless;
    }
    let Some(path) = whole(path) else {
        return Place::Unknown;
    };
    for root in [GAME, USER] {
        let Some(rest) = inside(&path, root) else {
            continue;
        };
        let (top, more) = rest.split_once('/').unwrap_or((rest, ""));
        let mods = ["mods", "mods_disabled", "mods_removed"];
        if mods.iter().any(|m| top.eq_ignore_ascii_case(m)) {
            let (name, more) = more.split_once('/').unwrap_or((more, ""));
            return match name {
                "" => Place::Harmless,
                n if n.eq_ignore_ascii_case(id) => Place::Own(more.into()),
                n => Place::Mod(n.into()),
            };
        }
        return match root {
            GAME => Place::Game(rest.into()),
            _ => Place::User(rest.into()),
        };
    }
    // Some mods look for a font that Windows has.
    if inside(&path, "C:/Windows/Fonts").is_some() {
        return Place::Harmless;
    }
    Place::Outside(match inside(&path, HOME) {
        Some("") => "your user folder".into(),
        Some(rest) => rest.into(),
        None => path,
    })
}

fn inside<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    let start = path.get(..root.len())?;
    let rest = &path[root.len()..];
    if !start.eq_ignore_ascii_case(root) {
        return None;
    }
    if rest.is_empty() {
        return Some("");
    }
    rest.strip_prefix('/')
}

/// The folder a path is in, as Godot's `get_base_dir` gives it.
pub fn base_dir(path: &str) -> &str {
    let top = path.find("://").map_or(0, |i| i + 3);
    let top = if path.get(1..3) == Some(":/") { 3 } else { top };
    match path[top..].rfind(['/', '\\']) {
        Some(i) => &path[..top + i],
        None => &path[..top],
    }
}

pub fn extension(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let end = name.rsplit_once('.').map_or("", |(_, e)| e);
    end.trim_end_matches([' ', '.']).to_ascii_lowercase()
}

/// The server in an address. `None` if it isn't known.
pub fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].rsplit('@').next().unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    let known = host.replace(GAP, "…");
    (!known.trim_matches(['…', '.']).is_empty()).then(|| known.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_where_a_path_leads() {
        let at = |p: &str| place(p, "me");
        assert_eq!(at("user://x.json"), Place::User("x.json".into()));
        assert_eq!(at("mods/me/a/../b.gd"), Place::Own("b.gd".into()));
        assert_eq!(at("mods\\other\\main.gd"), Place::Mod("other".into()));
        assert_eq!(
            at("user://../../../discord/x"),
            Place::Outside("AppData/Roaming/discord/x".into())
        );
        assert_eq!(at("override.cfg"), Place::Game("override.cfg".into()));
        assert_eq!(at("res://a.gd"), Place::Harmless);
        assert_eq!(at("c:/windows/fonts/arial.ttf"), Place::Harmless);
        assert_eq!(at("/etc/passwd"), Place::Outside("/etc/passwd".into()));
        assert_eq!(at(&format!("{GAP}/x")), Place::Unknown);
        assert_eq!(
            at(&format!("mods/{GAP}/main.gd")),
            Place::Mod(GAP.to_string())
        );
        assert_eq!(base_dir("C:/a"), "C:/");
        assert_eq!(base_dir("user://a/b"), "user://a");
        assert_eq!(host("https://a@Example.com:80/x?y").unwrap(), "example.com");
        assert_eq!(host(&format!("https://{GAP}/x")), None);
    }
}
