//! TEMPORARY until "Track which mods are single player" brings the real one.
use sha2::{Digest, Sha256};
#[derive(PartialEq)]
pub enum Answer {
    Asks,
    NotFound,
    CantTell,
}
pub struct Record {
    pub print: String,
    pub answer: Answer,
}
pub fn look(dir: &std::path::Path) -> Record {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "gd"))
        .collect();
    files.sort();
    let text: String = files
        .iter()
        .map(|f| std::fs::read_to_string(f).unwrap())
        .collect();
    let print = Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Record {
        print,
        answer: if text.contains("is_online_mp") {
            Answer::Asks
        } else {
            Answer::NotFound
        },
    }
}
