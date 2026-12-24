//! A preset as text that people can read, post in Discord and paste back in.
//!
//! It sits in a code block, because Discord changes `_` and `*` in normal text. A line is
//! `1. name | version | id | page`. A pasted list comes from a stranger: it can only ever name
//! mods and give Nexus Mods page numbers. Ids are compared with installed ones and never
//! become part of a path.

use crate::{extender::EXTENDER_FOLDER, text::one_line, Result};
use serde::Serialize;

/// What a message can hold without Nitro.
const DISCORD_LIMIT: usize = 2000;
const TITLE: &str = "Defilade mod list \"";
/// The page without `https://www.`, which only takes up room.
const SHORT_PAGE: &str = "nexusmods.com/defilade/mods/";
const EXTENDER_PAGE: u32 = 3;
const OUR_PAGE: u32 = 208;
const UNKNOWN: &str = "?";
const UNNAMED: &str = " more that the lobby had no room to name";
const LONGEST_NAME: usize = 80;
const LONGEST_ID: usize = 100;
const LONGEST_TEXT: usize = 200_000;
const MOST_MODS: usize = 500;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    /// Empty if unknown.
    pub version: String,
    /// Number of its Nexus Mods page.
    pub mod_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct List {
    pub name: String,
    /// In load order.
    pub items: Vec<Item>,
    /// Mods the list says it has, but that weren't in the text.
    pub lost: usize,
    /// Mods that a lobby had no room to name, as the list itself says.
    pub unnamed: usize,
}

#[derive(Debug, serde::Serialize)]
pub struct Shared {
    pub text: String,
    /// Too long for one Discord message without Nitro.
    pub too_long: bool,
    /// Names of mods without a page.
    pub no_link: Vec<String>,
    /// Names of mods whose id can't be written in a list.
    pub left_out: Vec<String>,
}

/// One line of plain text, without the characters the list uses itself or that can't be seen.
fn clean(text: &str, longest: usize) -> String {
    let swap = |c: char| match c {
        '|' => '/',
        '`' | '"' => '\'',
        c => c,
    };
    one_line(&text.chars().map(swap).collect::<String>(), longest)
}

pub fn write(name: &str, items: &[Item], extender: Option<&str>) -> Shared {
    let (good, bad): (Vec<&Item>, Vec<&Item>) = items
        .iter()
        .partition(|i| !i.id.is_empty() && clean(&i.id, LONGEST_ID) == i.id);
    let names = |list: Vec<&Item>| list.into_iter().map(|i| i.name.clone()).collect();
    let full = render(name, &good, extender, SHORT_PAGE);
    // Discord doesn't say how it counts, so use the way that gives the higher number.
    let fits = |text: &str| text.encode_utf16().count() <= DISCORD_LIMIT;
    let text = if fits(&full) {
        full
    } else {
        render(name, &good, extender, "#")
    };
    Shared {
        too_long: !fits(&text),
        text,
        no_link: names(good.into_iter().filter(|i| i.mod_id.is_none()).collect()),
        left_out: names(bad),
    }
}

fn render(name: &str, items: &[&Item], extender: Option<&str>, page: &str) -> String {
    let count = match items.len() {
        1 => "1 mod".into(),
        n => format!("{n} mods"),
    };
    let name = clean(name, LONGEST_NAME);
    let mut out = format!("```\n{TITLE}{name}\": {count}, in load order\n");
    if let Some(version) = extender {
        let version = clean(version, LONGEST_NAME);
        out += &format!("Needs DefiladeSE {version}: {SHORT_PAGE}{EXTENDER_PAGE}\n");
    }
    if page == "#" {
        out += &format!("#1 means {SHORT_PAGE}1\n");
    }
    for (n, i) in items.iter().enumerate() {
        let or_unknown = |s: String| if s.is_empty() { UNKNOWN.into() } else { s };
        let link = i.mod_id.map(|id| format!("{page}{id}"));
        out += &format!(
            "{}. {} | {} | {} | {}\n",
            n + 1,
            or_unknown(clean(&i.name, LONGEST_NAME)),
            or_unknown(clean(&i.version, LONGEST_NAME)),
            i.id,
            link.as_deref().unwrap_or("no link"),
        );
    }
    out += &format!(
        "To use it, copy all of this and choose Preset, Paste a list in Defilade Mod Management ({SHORT_PAGE}{OUR_PAGE})\n```"
    );
    out
}

/// Skips every line it doesn't know, so a list split over two messages, with names and times
/// copied along, still works.
pub fn read(text: &str) -> Result<List> {
    if text.len() > LONGEST_TEXT {
        return Err("That is too long to be a mod list".into());
    }
    // Some programs put in their own kinds of spaces and quotes.
    let text = text.replace('\u{a0}', " ").replace(['“', '”', '„'], "\"");
    match read_lines(&text) {
        Err(why) => read_lines(&in_lines(&text)).map_err(|_| why),
        list => list,
    }
}

/// A list whose line ends got lost, such as in a field for a single line. Its numbers show where
/// they were.
fn in_lines(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    if let Some(at) = rest.rfind(TITLE) {
        rest = &rest[at..];
    }
    // A name can have a number in it, too.
    let ends = |before: &str| {
        let last = before.rsplit([' ', '\n']).next().unwrap_or_default();
        before.ends_with(" no link") || read_page(last).is_some()
    };
    for n in 1..=MOST_MODS {
        let mark = format!(" {n}. ");
        let mut marks = rest.match_indices(&mark).map(|(at, _)| at);
        let Some(at) = marks.find(|at| n == 1 || ends(&rest[..*at])) else {
            break;
        };
        out += &rest[..at];
        out.push('\n');
        rest = &rest[at + 1..];
    }
    out += rest;
    if out.contains(UNNAMED) {
        if let Some(at) = out.rfind(" And ") {
            out.replace_range(at..=at, "\n");
        }
    }
    out.replace(" To use it, ", "\nTo use it, ")
        .replace(" ```", "\n")
}

fn read_lines(text: &str) -> Result<List> {
    let (mut title, mut items) = (None, Vec::<Item>::new());
    // Lines read, including ones not kept, so that `lost` only counts what is missing.
    let (mut lines, mut unnamed) = (0, 0);
    for line in text.lines() {
        // Quoted messages start with ">".
        let line = line.trim_start_matches(|c: char| c == '>' || c == '`' || c.is_whitespace());
        if let Some(rest) = line.strip_prefix(TITLE) {
            // Somebody who copies a whole chat means the last list in it.
            title = read_title(rest);
            items.clear();
            (lines, unnamed) = (0, 0);
        } else if let Some(item) = read_item(line) {
            lines += 1;
            let known = items.iter().any(|i| i.id == item.id);
            if !known && !item.id.eq_ignore_ascii_case(EXTENDER_FOLDER) {
                items.push(item);
            }
        } else if let Some(more) = read_unnamed(line) {
            unnamed = more;
        }
    }
    if items.is_empty() {
        return Err("There is no mod list in that text. Copy the whole message, from \"Defilade mod list\" to the end.".into());
    }
    if items.len() > MOST_MODS {
        return Err(format!("A list can have at most {MOST_MODS} mods"));
    }
    let (name, count) = title.unwrap_or_default();
    Ok(List {
        name: if name.is_empty() {
            "Shared list".into()
        } else {
            name
        },
        items,
        lost: count.saturating_sub(lines),
        unnamed,
    })
}

/// The name, and how many mods there should be.
fn read_title(rest: &str) -> Option<(String, usize)> {
    let (name, rest) = rest.split_once('"')?;
    let count = rest.trim_start_matches([':', ' ']).split(' ').next()?;
    Some((clean(name, LONGEST_NAME), count.parse().unwrap_or(0)))
}

/// `crates/dmm-core/lobby/catchup.gd` writes this line.
fn read_unnamed(line: &str) -> Option<usize> {
    let rest = line.strip_prefix("And ")?;
    let more = rest.trim_end().strip_suffix(UNNAMED)?;
    more.parse().ok().filter(|n| *n <= 10_000)
}

fn read_item(line: &str) -> Option<Item> {
    let parts: Vec<&str> = line.split('|').map(str::trim).collect();
    let [name, version, id, page] = parts.as_slice() else {
        return None;
    };
    // Discord can drop the number if the list was posted outside a code block.
    let name = match name.split_once(". ") {
        Some((n, name)) if n.parse::<u32>().is_ok() => name,
        _ => name,
    };
    if id.is_empty() || clean(id, LONGEST_ID) != *id {
        return None;
    }
    let known = |s: &str| if s == UNKNOWN { "" } else { s }.to_string();
    let name = known(&clean(name, LONGEST_NAME));
    Some(Item {
        id: id.to_string(),
        name: if name.is_empty() {
            id.to_string()
        } else {
            name
        },
        version: known(&clean(version, LONGEST_NAME)),
        mod_id: read_page(page),
    })
}

/// Only the number of a Defilade page on Nexus Mods is ever taken from a link.
fn read_page(page: &str) -> Option<u32> {
    let bare = page.strip_prefix("https://").unwrap_or(page);
    let bare = bare.strip_prefix("www.").unwrap_or(bare);
    let id = bare
        .strip_prefix(SHORT_PAGE)
        .or_else(|| bare.strip_prefix('#'))?;
    let digits = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    id.parse().ok().filter(|id| digits && *id > 0)
}

/// Versions are only compared as text: "v1.2" and "1.2" are the same, anything else isn't.
pub(crate) fn same_version(a: &str, b: &str) -> bool {
    let plain = |v: &str| clean(v, LONGEST_NAME).to_lowercase();
    plain(a).trim_start_matches('v') == plain(b).trim_start_matches('v')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_list_of_a_chat_counts() {
        let list = |name: &str, version: &str| {
            format!("```\nDefilade mod list \"{name}\": 2 mods, in load order\n1. Rain | {version} | rain | no link\n2. Fog | 1 | fog{version} | no link\n```\n")
        };
        let chat = format!(
            "Ann: here\n{}Bo: no, this\n{}thanks",
            list("Old", "1"),
            list("New", "2")
        );
        let read = read(&chat).unwrap();
        assert_eq!(
            (read.name.as_str(), read.items.len(), read.lost),
            ("New", 2, 0)
        );
        assert_eq!(read.items[0].version, "2");
        assert_eq!(read.unnamed, 0);
    }

    #[test]
    fn reads_what_other_programs_make_of_a_list() {
        let items = [
            item("rain", "Rain And Fog 2. Edition", "1.0", Some(41)),
            item("fog", "Fog", "", None),
        ];
        let text = write("Friday", &items, Some("1.1.3")).text;
        let one_line = text.replace('\n', " ");
        let chat = format!("Ann: hi {one_line} Bo: thanks");
        let odd = text.replace(' ', "\u{a0}").replace('"', "”");
        for text in [&one_line, &chat, &odd] {
            let list = read(text).unwrap();
            assert_eq!((list.name.as_str(), list.lost), ("Friday", 0), "{text}");
            let ids: Vec<_> = list.items.iter().map(|i| (&*i.id, i.mod_id)).collect();
            assert_eq!(ids, [("rain", Some(41)), ("fog", None)], "{text}");
        }
        let more = one_line.replace(
            " To use",
            " And 3 more that the lobby had no room to name To use",
        );
        assert_eq!(read(&more).unwrap().unnamed, 3);
    }

    #[test]
    fn a_list_says_what_the_lobby_had_no_room_for() {
        let list =
            "1. Rain | 1 | rain | no link\r\n> And 12 more that the lobby had no room to name\r\n";
        assert_eq!(read(list).unwrap().unnamed, 12);
        // The next list in the same chat has all of them.
        let next = format!("{list}Defilade mod list \"B\": 1 mod\n1. Fog | 1 | fog | no link");
        assert_eq!(read(&next).unwrap().unnamed, 0);
    }

    fn item(id: &str, name: &str, version: &str, mod_id: Option<u32>) -> Item {
        Item {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            mod_id,
        }
    }

    #[test]
    fn a_list_survives_the_trip() {
        let items = [
            item("drone_controls_plus", "Drone *Controls*", "2.0.3", Some(41)),
            item("地图", "地图 1. Pack", "", None),
        ];
        let shared = write("Friday \"night\"", &items, Some("1.1.3"));
        assert!(!shared.too_long && shared.left_out.is_empty());
        assert_eq!(shared.no_link, ["地图 1. Pack"]);
        let bare = shared.text.replace("```", "");
        let quoted = shared.text.replace('\n', "\r\n> ");
        for text in [&shared.text, &bare, &quoted] {
            let list = read(text).unwrap();
            assert_eq!((list.name.as_str(), list.lost), ("Friday 'night'", 0));
            assert_eq!(list.items, items, "{text}");
        }
    }

    #[test]
    fn long_lists_get_short_links() {
        let many = |n: u32| -> Vec<Item> {
            let one = |i| {
                let name = format!("Some Usual Mod {i}");
                item(&format!("some_usual_mod_{i}"), &name, "1.0.0", Some(i))
            };
            (1..=n).map(one).collect()
        };
        for (count, short, too_long) in [(15, false, false), (30, true, false), (60, true, true)] {
            let items = many(count);
            let shared = write("Big", &items, Some("1.1.3"));
            assert_eq!(shared.text.contains(" | #"), short, "{count}");
            assert_eq!(shared.too_long, too_long, "{count}");
            assert_eq!(read(&shared.text).unwrap().items, items);
        }
    }

    #[test]
    fn copes_with_split_and_cut_messages() {
        let items: Vec<Item> = ["a", "b", "c"].map(|i| item(i, i, "1", None)).into();
        let text = write("X", &items, None).text;
        let (start, end) = text.split_at(text.find("3. ").unwrap());
        let list = read(&format!("{start}\nRaven — Today at 10:32\n{end}")).unwrap();
        assert_eq!((list.items.len(), list.lost), (3, 0));
        assert_eq!(read(start).unwrap().lost, 1);
        assert_eq!(read(end).unwrap().name, "Shared list");
    }

    #[test]
    fn takes_only_page_numbers_from_links() {
        for (page, id) in [
            ("https://www.nexusmods.com/defilade/mods/12", Some(12)),
            ("nexusmods.com/defilade/mods/12", Some(12)),
            ("#12", Some(12)),
            ("no link", None),
            ("#0", None),
            ("#+12", None),
            ("#99999999999", None),
            ("https://evil.example/defilade/mods/12", None),
            ("nexusmods.com.evil.example/defilade/mods/12", None),
            ("nexusmods.com/defilade/mods/12/../../x", None),
            ("nexusmods.com/defilade/mods/12?x=1", None),
            ("nexusmods.com/skyrim/mods/12", None),
            ("file:///C:/x.exe", None),
        ] {
            let list = read(&format!("1. a | 1 | a | {page}")).unwrap();
            assert_eq!(list.items[0].mod_id, id, "{page}");
        }
    }

    #[test]
    fn refuses_or_cleans_hostile_text() {
        assert!(read("").is_err());
        assert!(read("hello | there").is_err());
        assert!(read(&"x".repeat(LONGEST_TEXT + 1)).is_err());
        let many: String = (0..=MOST_MODS).map(|i| format!("a|1|m{i}|#1\n")).collect();
        assert!(read(&many).is_err());

        let long = "n".repeat(500);
        let text = format!(
            "1. a\u{202e}b\u{200b}\u{7} | 1 | x | #1\n2. {long} | 1 | y | #1\n3. again | 1 | x | #2\n4. bad | 1 | i\u{200b}d | #1\n5. se | 1 | DefiladeSE | #1"
        );
        let list = read(&text).unwrap();
        assert_eq!(list.items.len(), 2);
        assert_eq!(list.items[0], item("x", "ab", "1", Some(1)));
        assert_eq!(list.items[1].name.len(), LONGEST_NAME);

        let odd = [
            item("a|b", "Odd", "1", None),
            item("ok", "```\nx", "", None),
        ];
        let shared = write("n", &odd, None);
        assert_eq!(shared.left_out, ["Odd"]);
        assert_eq!(shared.text.matches("```").count(), 2);
    }

    #[test]
    fn compares_versions_as_text() {
        assert!(same_version("v1.2", " 1.2"));
        assert!(!same_version("1.2", "1.2.0"));
    }
}
