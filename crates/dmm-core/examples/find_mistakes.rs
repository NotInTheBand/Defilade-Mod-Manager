//! Looks for mistakes in installed mods, the way developer mode does:
//!
//! cargo run -p dmm-core --example find_mistakes -- <game folder> <Godot, or -> <mod id>...

use dmm_core::{developer::Config, game::Game, mistakes};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, godot, ids @ ..] = args.as_slice() else {
        panic!("give a game folder, Godot and mod ids")
    };
    let game = Game::at(Path::new(dir)).expect("not a Defilade folder");
    let config = Config {
        mods: ids.to_vec(),
        godot: (godot != "-").then(|| godot.into()),
        ..Config::default()
    };
    let checked = mistakes::check(&game, &config);
    for m in &checked.mistakes {
        let sure = if m.sure { "" } else { "maybe: " };
        println!("{}/{}:{:?} {sure}{}", m.id, m.file, m.line, m.text);
    }
    println!(
        "{} scripts, with Godot: {}, {:?}",
        checked.scripts, checked.with_godot, checked.note
    );
}
