//! Prints what the "Mod pages" tab gets for the mods in a game folder:
//!   cargo run -p dmm-core --example show_pages -- <game folder>

use dmm_core::{game::Game, pages};
use std::path::Path;

fn main() -> dmm_core::Result<()> {
    let dir = std::env::args().nth(1).ok_or("Which game folder?")?;
    let game = Game::at(Path::new(&dir)).ok_or("Not a Defilade folder")?;
    let begun = std::time::Instant::now();
    let all = pages::all(&game);
    println!("{} mods in {:?}", all.len(), begun.elapsed());
    for entry in all {
        println!("\n{} ({} settings)", entry.key.entry, entry.settings.len());
        for s in &entry.settings {
            let (value, default) = (&s.value, &s.default);
            println!(
                "  {:?} {}: {value}, default {default:?}, at once {}",
                s.kind, s.key, s.at_once
            );
        }
        if entry.page {
            match pages::read(&game, &entry.key, false) {
                Ok(page) => println!(
                    "{}",
                    serde_json::to_string_pretty(&page).unwrap_or_default()
                ),
                Err(e) => println!("  {e}"),
            }
        }
    }
    Ok(())
}
