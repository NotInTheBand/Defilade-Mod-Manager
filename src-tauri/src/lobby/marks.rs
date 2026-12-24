//! dmm-lobby-mods-not-for-release
//!
//! Adds to the tags in the list of mods what an agreed lobby can do about a limit. The texts are
//! here and not in `tags.rs`, because they promise something that only development builds do.

use dmm_core::{
    game::Game,
    lobby::{self, Outlook},
    mods::Mod,
    online::{Answer, Record},
    order::Key,
    tags::{About, More, Tagged},
};
use std::sync::Arc;

pub fn add_agreed(game: &Game, found: &[(Mod, Arc<Record>)], tagged: &mut [Tagged]) {
    for t in tagged {
        let Some((m, record)) = found.iter().find(|(m, _)| Key::of(m) == t.key) else {
            continue;
        };
        let outlook = lobby::outlook(game, m, record);
        // Nothing to lift in a mod that never asks, unless its author wants it to stay out.
        if record.answer != Answer::Asks && outlook != Outlook::LeftAlone {
            continue;
        }
        let online = t.tags.iter_mut().filter(|t| t.about == About::Online);
        online.for_each(|t| t.more = Some(more(outlook)));
    }
}

fn more(outlook: Outlook) -> More {
    let (title, text) = match outlook {
        Outlook::Runs => (
            "Can be lifted if everyone agrees",
            "In a lobby where every player says yes, the manager lets this mod run in full.",
        ),
        Outlook::Partly => (
            "Can partly be lifted if everyone agrees",
            "In a lobby where every player says yes, the manager lets this mod run, but parts of it may still hold back.",
        ),
        Outlook::OutOfReach => (
            "Stays, even if everyone agrees",
            "The mod looks at the connection itself, so the manager can't change what it does.",
        ),
        Outlook::LeftAlone => (
            "Stays, even if everyone agrees",
            "Its author or its licence doesn't want that.",
        ),
    };
    let open = matches!(outlook, Outlook::Runs | Outlook::Partly);
    More { title, text, open }
}
