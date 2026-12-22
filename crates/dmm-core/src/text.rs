//! Text from other people's files, made fit to show or to pass on.

use regex::Regex;
use std::path::{Component, Path};
use std::sync::LazyLock;

/// Characters nobody sees. Some also turn the text around them back to front, so a name with
/// one in it could change how the rest of a sentence reads.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}'
            | '\u{17b5}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}'
            | '\u{e0000}'..='\u{e007f}')
}

/// One line of at most `longest` characters, without hidden ones.
pub(crate) fn one_line(text: &str, longest: usize) -> String {
    let space = |c: char| if c.is_whitespace() { ' ' } else { c };
    let text: String = text.chars().map(space).filter(|c| !is_hidden(*c)).collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text.chars().take(longest).collect();
    text.trim_end().into()
}

/// The same, but keeps the lines.
pub(crate) fn paragraphs(text: &str, longest: usize) -> String {
    let keep = |c: &char| *c == '\n' || !is_hidden(*c);
    text.chars().filter(keep).take(longest).collect()
}

/// Home folders are named after the person, and logs and reports get posted in public.
pub(crate) fn without_user_name(text: &str) -> String {
    // The separators can be doubled, as in JSON, or written as in a web address.
    static HOMES: LazyLock<Regex> = LazyLock::new(|| {
        let name =
            r#"(?:[^/\\\r\n"%]|%(?:[013-46-9a-f][0-9a-f]|2[0-9a-e]|5[0-9abd-f]|[^0-9a-f]))+"#;
        let homes = format!(r"(?i)((?:users|[/\\]home|%2fhome)(?:[/\\]|%5c|%2f)+){name}");
        Regex::new(&homes).expect("a valid pattern")
    });
    static OWN: LazyLock<Option<Regex>> =
        LazyLock::new(|| own_home(&std::env::home_dir().unwrap_or_default()));
    let text = match &*OWN {
        Some(own) => own.replace_all(text, "~$1"),
        None => text.into(),
    };
    HOMES.replace_all(&text, "$1…").into_owned()
}

/// Finds this home folder, wherever it is, with either kind of separator.
fn own_home(home: &Path) -> Option<Regex> {
    let parts = home.components().filter_map(|c| match c {
        Component::Normal(p) => Some(regex::escape(&p.to_string_lossy())),
        Component::Prefix(p) => Some(regex::escape(&p.as_os_str().to_string_lossy())),
        _ => None,
    });
    let parts: Vec<String> = parts.collect();
    let start = if home.starts_with("/") { r"[/\\]+" } else { "" };
    let path = parts.join(r"[/\\]+");
    let whole = format!(r#"(?i){start}{path}([/\\"'\s]|$)"#);
    (!parts.is_empty()).then(|| Regex::new(&whole).ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_on_one_line_and_in_order() {
        let name = "Nice\u{202e} mod\n\n\nNothing was\tfound\u{3164}";
        assert_eq!(one_line(name, 80), "Nice mod Nothing was found");
        assert_eq!(one_line("地图 ünï 🎖️", 80), "地图 ünï 🎖️");
        assert_eq!(one_line("abc", 2), "ab");
        assert_eq!(paragraphs("a\n\u{202e}b\r\n", 80), "a\nb\n");
    }

    #[test]
    fn leaves_out_the_user_name_however_a_path_is_written() {
        for path in [
            r"C:\Users\Ann Lee\mods\x.gd",
            r"c:\USERS\Ann Lee\mods",
            r#"{"dir":"C:\\Users\\Ann Lee\\mods"}"#,
            "C:/Users/Ann Lee/mods",
            "/home/Ann Lee/mods",
            "/Users/Ann Lee",
            r"Z:\home\Ann Lee\mods",
            "file:///C:/Users/Ann%20Lee/mods",
            "C%3A%5CUsers%5CAnn%20Lee%5Cmods",
            "%2Fhome%2FAnn%C3%A9Lee%2Fmods",
        ] {
            let text = without_user_name(path);
            assert!(!text.contains("Ann") && !text.contains("Lee"), "{text}");
            assert_eq!(text.contains("mods"), path.contains("mods"), "{text}");
        }
        assert_eq!(
            without_user_name("5% of users like 1/2"),
            "5% of users like 1/2"
        );
    }

    #[test]
    fn knows_a_home_folder_in_an_unusual_place() {
        let own = own_home(Path::new("/data/people/ann")).unwrap();
        let clean = |t| own.replace_all(t, "~$1").into_owned();
        assert_eq!(clean("in /data/people/ann/x"), "in ~/x");
        assert_eq!(clean(r"Z:\data\people\ANN\x"), r"Z:~\x");
        assert_eq!(clean("/data/people/anna/x"), "/data/people/anna/x");
        assert!(own_home(Path::new("/")).is_none());
        assert!(own_home(Path::new("")).is_none());
    }
}
