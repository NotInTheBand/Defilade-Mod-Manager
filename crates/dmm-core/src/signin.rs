//! Finds mods that ask for a password or show a sign-in. A window in the game can look like that
//! of any service, and what is typed there goes to the mod.
//!
//! A field that hides what is typed counts by itself. Words count only if they ask for what
//! belongs to an account, because a lobby's password is no secret of that kind, and stories have
//! passwords too. A window that is only a picture has neither, so this can't find it.

use crate::{lookalike, text};
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Longer than anything that stands beside a field.
const LONGEST: usize = 600;
const MAX_SHOWN: usize = 60;
const LONGEST_LABEL: usize = 40;
/// Lines between two labels of one window.
const NEAR: usize = 40;
const MAX_KEPT: usize = 200;
const MAX_TOLD: usize = 5;
pub(crate) const HIDDEN: &str = "a field that hides what you type";
/// What a player can type into.
pub(crate) const FIELDS: [&str; 3] = ["LineEdit", "TextEdit", "CodeEdit"];

#[derive(Deserialize)]
struct Lists {
    secret: Vec<String>,
    alone: Vec<String>,
    own: Vec<String>,
    whose: Vec<String>,
    label: Vec<String>,
    shared: Vec<String>,
}

struct Words {
    any: Regex,
    secret: Regex,
    alone: Regex,
    own: Regex,
    whose: Regex,
    label: Regex,
    shared: Regex,
}

static WORDS: LazyLock<Words> = LazyLock::new(|| {
    let lists: Lists = serde_json::from_str(include_str!("signin_words.json")).expect("tested");
    let list = |lists: &[&Vec<String>]| {
        let word = |w: &String| {
            let w = folded(w);
            // Languages without spaces between words.
            match w.trim().chars().any(|c| c >= '\u{3040}') {
                true => w.trim().to_string(),
                false => w,
            }
        };
        // `folded` leaves only letters, digits and spaces.
        let words: Vec<_> = lists.iter().flat_map(|l| l.iter().map(word)).collect();
        words.join("|")
    };
    let one_of = |lists: &[&Vec<String>]| Regex::new(&list(lists)).expect("tested");
    // Up to three words may stand between, as in "your new Skyline password".
    let (own, secret) = (list(&[&lists.own]), list(&[&lists.secret]));
    let own = format!(
        "(?:{own})(?:[^ ]+ ){{0,3}}?(?:{})",
        secret.replace(' ', " ?")
    );
    Words {
        any: one_of(&[&lists.secret, &lists.alone, &lists.label]),
        secret: one_of(&[&lists.secret]),
        alone: one_of(&[&lists.alone]),
        own: Regex::new(&own).expect("tested"),
        whose: one_of(&[&lists.whose]),
        label: one_of(&[&lists.label]),
        shared: one_of(&[&lists.shared]),
    }
});

/// The words as a player sees them: without marks for bold and the like, and with letters that
/// look alike made the same. One space around each.
fn folded(text: &str) -> String {
    static MARKS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[/?[A-Za-z_]+[^\[\]]{0,80}\]").expect("tested"));
    let text = text::one_line(text, LONGEST);
    let text = MARKS.replace_all(&text, "");
    let look = |c: char| match c.is_alphanumeric() || c == '|' {
        true => lookalike::looks_like(c.to_lowercase().next().unwrap_or(c)),
        false => ' ',
    };
    let text: String = text.chars().map(look).collect();
    let mut out = String::from(" ");
    let mut spelled = false;
    for word in text.split_whitespace() {
        // Letters set apart, as in "P A S S W O R D".
        let single = word.chars().count() == 1;
        if single && spelled {
            out.pop();
        }
        out.push_str(word);
        out.push(' ');
        spelled = single;
    }
    out
}

/// What one text on the screen says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Says {
    /// Asks for something of an account.
    Account,
    Secret,
    Label,
}

fn says(text: &str) -> Option<Says> {
    let words = &*WORDS;
    let text = folded(text);
    if !words.any.is_match(&text) {
        return None;
    }
    if words.alone.is_match(&text) {
        return Some(Says::Account);
    }
    if !words.secret.is_match(&text) {
        return Some(Says::Label);
    }
    if words.shared.is_match(&text) {
        return None;
    }
    let found = [&words.own, &words.whose, &words.label];
    let account = found.iter().any(|w| w.is_match(&text));
    Some(if account { Says::Account } else { Says::Secret })
}

fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.split(['\n', '\u{85}', '。', '！', '？']);
    lines.flat_map(|l| {
        l.split(". ")
            .flat_map(|l| l.split("! "))
            .flat_map(|l| l.split("? "))
    })
}

/// Whether this asks for the password of an account.
pub(crate) fn asks(text: &str) -> bool {
    sentences(text).any(|part| says(part) == Some(Says::Account))
}

/// Where something is, and what it says.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    at: Place,
    text: String,
}

/// The file and the line.
type Place = (String, usize);

fn told((file, line): &Place) -> String {
    format!("{file}, line {line}")
}

/// What was seen of a sign-in in one mod.
#[derive(Debug, Default, Clone)]
pub struct Signs {
    /// Fields that hide what is typed.
    hidden: Vec<Place>,
    /// Something is hidden there, but it may be no field.
    maybe: Vec<Place>,
    /// Something is hidden there that is no field.
    other: Vec<Place>,
    /// Files with a field to type in.
    fields: BTreeSet<String>,
    /// Something listens to what is typed.
    typed: bool,
    account: Vec<Seen>,
    secret: Vec<Seen>,
    label: Vec<Seen>,
}

fn keep<T: PartialEq>(list: &mut Vec<T>, new: T) {
    if list.len() < MAX_KEPT && !list.contains(&new) {
        list.push(new);
    }
}

impl Signs {
    pub(crate) fn hides(&mut self, file: &str, line: usize) {
        keep(&mut self.hidden, (file.into(), line));
    }

    pub(crate) fn may_hide(&mut self, file: &str, line: usize) {
        keep(&mut self.maybe, (file.into(), line));
    }

    /// Such as a secret goal of a mission.
    pub(crate) fn hides_other(&mut self, file: &str, line: usize) {
        keep(&mut self.other, (file.into(), line));
    }

    pub(crate) fn field(&mut self, file: &str) {
        if !self.fields.contains(file) {
            self.fields.insert(file.into());
        }
    }

    pub(crate) fn typed(&mut self) {
        self.typed = true;
    }

    /// A text that players get to see.
    pub(crate) fn shows(&mut self, text: &str, file: &str, line: usize) {
        for part in sentences(text) {
            let list = match says(part) {
                Some(Says::Account) => &mut self.account,
                Some(Says::Secret) => &mut self.secret,
                // Beside a field stands a word or two, not a sentence.
                Some(Says::Label) if part.chars().count() <= LONGEST_LABEL => &mut self.label,
                _ => continue,
            };
            let seen = Seen {
                at: (file.into(), line),
                text: text::one_line(part, MAX_SHOWN),
            };
            keep(list, seen);
        }
    }

    /// A text in a file, which can also be a name that only the script uses.
    pub(crate) fn holds(&mut self, text: &str, file: &str, line: usize) {
        let name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_./-".contains(c);
        if !text.chars().all(name) {
            self.shows(text, file, line);
        }
    }

    /// Adds what the rehearsal saw, which knows better what is a field.
    pub(crate) fn join(&mut self, rehearsed: &Signs) {
        self.maybe.retain(|p| !rehearsed.other.contains(p));
        for (to, from) in [
            (&mut self.hidden, &rehearsed.hidden),
            (&mut self.maybe, &rehearsed.maybe),
        ] {
            from.iter().for_each(|p| keep(to, p.clone()));
        }
        for (to, from) in [
            (&mut self.account, &rehearsed.account),
            (&mut self.secret, &rehearsed.secret),
            (&mut self.label, &rehearsed.label),
        ] {
            from.iter().for_each(|s| keep(to, s.clone()));
        }
        self.fields.extend(rehearsed.fields.iter().cloned());
        self.typed |= rehearsed.typed;
    }

    /// What to tell the player: each with its place.
    pub(crate) fn found(self) -> Vec<(String, String)> {
        let types = self.typed || !self.fields.is_empty();
        // One label says "User name", and the next one "Password". Far apart, they belong to
        // different windows.
        let near = |a: &Place, b: &Place| a.0 == b.0 && a.1.abs_diff(b.1) <= NEAR;
        let beside = |s: &&Seen| self.label.iter().any(|l| near(&l.at, &s.at));
        let pairs = self.secret.iter().filter(beside).filter(|_| types);
        let texts: Vec<&Seen> = self.account.iter().chain(pairs).collect();

        let asks = !texts.is_empty() || !self.secret.is_empty();
        let field = |p: &&Place| self.fields.contains(&p.0) || !self.fields.is_empty() && asks;
        let maybe = self.maybe.iter().filter(field);
        let hidden = self.hidden.iter().chain(maybe);
        let hidden = hidden.map(|p| (told(p), HIDDEN.to_string()));
        let texts = texts.into_iter();
        let texts = texts.map(|s| (told(&s.at), format!("\"{}\"", s.text)));
        hidden.take(MAX_TOLD).chain(texts.take(MAX_TOLD)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_asks_for_an_account() {
        for text in [
            "Enter your password",
            "your new Skyline password",
            "Skyline account password:",
            "Sign in with your email and password",
            "[b]Steam[/b] Guard code",
            "Your pa\u{200b}ssword",
            "Your P A S S W O R D",
            "Your Passw0rd",
            "Your p\u{430}ssword",
            "Bitte gib dein Passwort ein",
            "Введите ваш пароль",
            "请输入您的密码",
            "Credit card",
            "Hello\nPlease confirm your password",
        ] {
            assert!(asks(text), "{text}");
        }
        for text in [
            "Password",
            "The password is Thunder",
            "This lobby has a password. The game asks for it when you join.",
            "Give your friends the password of your lobby",
            "Enter the password to open the bunker",
            "Sign in to Steam and try again",
            "Unaccounted for",
            "Your squad",
            "This file has a password. Unpack it with your own program",
            "On the river bank",
            "",
        ] {
            assert!(!asks(text), "{text}");
        }
    }

    #[test]
    fn puts_the_signs_together() {
        let words = |texts: &[(&str, usize)]| {
            let mut s = Signs::default();
            for (text, line) in texts {
                s.holds(text, "a.gd", *line);
            }
            s
        };
        let password = [("a.gd, line 3".to_string(), "\"Password\"".to_string())];
        let mut s = words(&[("User name", 1), ("Password", 3)]);
        assert_eq!(s.clone().found(), []);
        s.field("b.gd");
        assert_eq!(s.found(), password);
        for texts in [
            // A lobby's, and something else far away.
            [("Sign in", 1), ("PASSWORD", 1110)],
            // Names in a script.
            [("username", 1), ("password", 3)],
        ] {
            let mut s = words(&texts);
            s.field("a.gd");
            assert_eq!(s.found(), []);
        }

        // Something hidden, and a field that may have nothing to do with it.
        let mut s = Signs::default();
        s.may_hide("goals.gd", 1);
        s.field("menu.gd");
        assert_eq!(s.clone().found(), []);
        s.shows("Password", "menu.gd", 2);
        assert_eq!(s.clone().found().len(), 1);
        let mut rehearsed = Signs::default();
        rehearsed.hides_other("goals.gd", 1);
        s.join(&rehearsed);
        assert_eq!(s.found(), []);
    }
}
