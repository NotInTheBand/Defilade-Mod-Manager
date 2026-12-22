//! Prints where the mods that are on in a game folder clash:
//!
//! cargo run -p dmm-core --example conflicts -- <game folder>

use dmm_core::{conflicts, game::Game};
use std::path::Path;

fn main() {
    let dir = std::env::args().nth(1).expect("give a game folder");
    let game = Game::at(Path::new(&dir)).expect("not a Defilade folder");
    let report = conflicts::find(&game);
    for c in &report.clashes {
        println!(
            "\n{:?}, wins: {:?}, order decides: {}",
            c.level, c.winner, c.order_decides
        );
        println!("  both change {}", c.what.join(", "));
        for p in &c.parts {
            let switches: Vec<_> = p.switches.iter().map(|s| s.label.as_str()).collect();
            println!(
                "  {} | switches: {switches:?} | {}",
                p.name,
                p.places.join(" ")
            );
        }
    }
    for u in &report.unread {
        println!("\nCan't read everything in {}: {}", u.name, u.file);
    }
}
