//! dmm-lobby-mods-not-for-release
//!
//! What the list of mods says about each one that holds back online. The texts are here and not
//! in `ui`, because they promise something that only development builds do.

use crate::game;
use dmm_core::{
    lobby::{self, Outlook},
    online::{self, Answer, Record, Why},
    order::Key,
    Result,
};
use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize)]
pub struct Mark {
    #[serde(flatten)]
    key: Key,
    /// `single` or `unknown`.
    look: &'static str,
    label: &'static str,
    text: String,
}

/// Mods without a mark never ask whether they are online. That doesn't mean they work there.
#[tauri::command(async)]
pub fn mod_marks(app: AppHandle) -> Result<Vec<Mark>> {
    let game = game(&app)?;
    let mark = |(m, record): (_, std::sync::Arc<Record>)| {
        let (look, label, text) = match record.answer {
            Answer::NotFound => return None,
            Answer::Asks => {
                let text = single(lobby::outlook(&game, &m, &record));
                ("single", "Single player", text)
            }
            Answer::CantTell => ("unknown", "Single player?", unknown(&record)),
        };
        let key = Key::of(&m);
        Some(Mark {
            key,
            look,
            label,
            text,
        })
    };
    Ok(online::all(&game).into_iter().filter_map(mark).collect())
}

/// Scripts don't tell how much of itself a mod holds back.
fn single(outlook: Outlook) -> String {
    let then = match outlook {
        Outlook::Runs => "In lobbies the mod manager finds appropriate, it will allow hosting it in multiplayer.",
        Outlook::Partly => "In lobbies the mod manager finds appropriate, it will allow hosting it in multiplayer, but parts of the mod may still hold back.",
        Outlook::OutOfReach => "The mod manager can't allow it in multiplayer, because the mod looks at the connection itself.",
        Outlook::LeftAlone => "The mod manager won't allow it in multiplayer, because its author or licence doesn't want that.",
    };
    format!("This mod holds back all or part of itself in online matches. {then}")
}

fn unknown(record: &Record) -> String {
    let why = match record.unread.first() {
        None => "its scripts ask in a way the manager can't follow".into(),
        Some(first) => {
            let more = match record.unread.len() - 1 {
                0 => String::new(),
                n => format!(", and {n} more"),
            };
            let why = match first.why {
                Why::Packed => "is packed",
                Why::Program => "is a program file",
                Why::TooLarge => "is too large",
                Why::Unreadable => "can't be read",
            };
            format!(
                "the manager can't look inside all of its files: {} {why}{more}",
                first.file
            )
        }
    };
    format!("The manager can't tell whether this mod is single player, because {why}.")
}
