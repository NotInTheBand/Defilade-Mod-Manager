//! Finds names that only look like another one, such as "Defilade" with a capital i for the l.
//! Only letters that are easy to mix up count. Names that are merely similar are common among
//! honest mods.

use crate::text;

const GAME: &str = "Defilade";
/// Shorter names are alike by chance.
const SHORTEST: usize = 4;
const LONGEST_SHOWN: usize = 60;

/// The letter that `c` can be mistaken for, from the ones in use as disguises.
pub(crate) fn looks_like(c: char) -> char {
    match c {
        'i' | 'l' | '1' | '|' | 'ı' | 'í' | 'ì' | 'î' | 'ï' | 'ł' | 'і' | 'ї' | 'ӏ' | 'ι' => {
            'l'
        }
        '0' | 'о' | 'ο' | 'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
        'а' | 'α' | 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'е' | 'ё' | 'ε' | 'é' | 'è' | 'ê' | 'ë' => 'e',
        'ԁ' | 'đ' => 'd',
        'с' | 'ç' => 'c',
        'р' | 'ρ' => 'p',
        'х' | 'χ' => 'x',
        'у' | 'γ' | 'ý' | 'ÿ' => 'y',
        'ѕ' | 'ś' | 'š' => 's',
        'һ' | 'н' => 'h',
        'ј' => 'j',
        'к' | 'κ' => 'k',
        'м' | 'μ' => 'm',
        'т' | 'τ' => 't',
        'в' | 'β' => 'b',
        'υ' | 'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ν' => 'v',
        'ԝ' | 'ω' => 'w',
        'ñ' | 'ո' => 'n',
        'ƒ' => 'f',
        // The same letters again, as wide as Chinese ones.
        'ａ'..='ｚ' => looks_like((c as u32 - 'ａ' as u32 + 'a' as u32) as u8 as char),
        _ => c,
    }
}

/// Each letter and digit as it looks, with the one that is really there.
fn letters(name: &str) -> Vec<(char, char)> {
    let kept: Vec<char> = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '|')
        .collect();
    let digit = |c: &char| c.is_ascii_digit();
    let look = |(i, &c): (usize, &char)| {
        // The 1 in "Pack 10" is a number, the one in "Defi1ade" isn't.
        let (before, after) = (&kept[..i], &kept[i..]);
        let number = digit(&c) && (before.iter().all(digit) || after.iter().all(digit));
        let small = c.to_lowercase().next().unwrap_or(c);
        (if number { c } else { looks_like(small) }, c)
    };
    kept.iter().enumerate().map(look).collect()
}

/// All of a name as it looks, where two narrow letters can also pass for a wide one.
fn looks(name: &str) -> String {
    let all: String = letters(name).into_iter().map(|(look, _)| look).collect();
    all.replace("rn", "m").replace("vv", "w")
}

fn plain(name: &str) -> String {
    let kept = name.chars().filter(|c| c.is_alphanumeric());
    kept.flat_map(char::to_lowercase).collect()
}

/// Says so if the name has the game's name in it, but in other letters.
pub(crate) fn of_the_game(name: &str) -> Option<String> {
    let game = letters(GAME);
    let all = letters(name);
    let alike = |w: &&[(char, char)]| w.iter().zip(&game).all(|(a, b)| a.0 == b.0);
    let mut found = all.windows(game.len()).filter(alike);
    found.find_map(|w| {
        let real: String = w.iter().map(|(_, c)| *c).collect();
        (real.to_lowercase() != plain(GAME)).then(|| told(name, &real, GAME))
    })
}

/// Says so if the two names look the same and aren't.
pub(crate) fn of_another(name: &str, other: &str) -> Option<String> {
    let look = looks(name);
    let alike = look.chars().count() >= SHORTEST && look == looks(other);
    (alike && plain(name) != plain(other)).then(|| told(name, name, other))
}

/// On the screen both can look exactly the same, so this says what is different.
fn told(name: &str, part: &str, real: &str) -> String {
    let kept = |t: &str| -> Vec<char> { t.chars().filter(|c| c.is_alphanumeric()).collect() };
    let (a, b) = (kept(part), kept(real));
    let same = |(x, y): &(&char, &char)| x.to_lowercase().eq(y.to_lowercase());
    let odd = a.iter().zip(&b).find(|pair| !same(pair)).map(|(x, _)| *x);
    let why = match odd {
        Some('I') => "with a capital i".into(),
        Some(c) if c.is_ascii_digit() => format!("with the number {c}"),
        Some(c) if c.is_ascii() => format!("with the letter {}", c.to_ascii_lowercase()),
        Some(_) => "with a letter from another alphabet".to_string(),
        None => "with other characters".into(),
    };
    let show = |t: &str| text::one_line(t, LONGEST_SHOWN);
    format!("\"{}\" looks like \"{}\", {why}", show(name), show(real))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_through_the_game_in_other_letters() {
        let why = |name: &str| of_the_game(name).unwrap_or_default();
        assert_eq!(
            why("DefiIade Script Extender"),
            r#""DefiIade Script Extender" looks like "Defilade", with a capital i"#
        );
        assert!(why("Defi1ade").ends_with("with the number 1"));
        assert!(why("Defil\u{430}de").ends_with("with a letter from another alphabet"));
        assert!(why("Defilade tools by DefiIadeSE").ends_with("with a capital i"));
        for fake in ["Defi|ade", "deflladese", "ＤｅｆｉＩade", "my_defiIade_mod"] {
            assert!(of_the_game(fake).is_some(), "{fake}");
        }
    }

    #[test]
    fn leaves_honest_names_alone() {
        let names = [
            "Defilade Tactical Cheat & Sandbox Menu",
            "zombie_defilade",
            "DEFILADE",
            "DefiladeSE Team",
            "Defilade | Better Maps",
            "Defiled",
            "Дефилада",
            "Glass UI",
            "",
        ];
        for name in names {
            assert_eq!(of_the_game(name), None, "{name}");
        }
        let pairs = [
            ("Glass UI", "glass_ui"),
            ("Map Pack 1", "Map Pack I"),
            ("Map Pack 10", "Map Pack 11"),
            ("Foot Soldier", "Foot Soldiers"),
            ("Il", "l1"),
            ("", ""),
        ];
        for (a, b) in pairs {
            assert_eq!(of_another(a, b), None, "{a} and {b}");
        }
    }

    #[test]
    fn compares_with_another_mod() {
        assert_eq!(
            of_another("GIass UI", "Glass UI").unwrap(),
            r#""GIass UI" looks like "Glass UI", with a capital i"#
        );
        assert!(
            of_another("glass_u1", "glass_ui").is_none(),
            "could be a number"
        );
        assert!(of_another("F00t Soldier", "Foot Soldier").is_some());
        assert!(of_another("Modem War", "Modern War").is_some());
    }
}
