//! Tries the developer log outside the game. `prepare` puts the helper in place, `reload`
//! asks for a reload, `print` shows what was logged, and `new` makes a mod to start from:
//!
//! cargo run -p dmm-core --example developer_log -- <game folder> prepare|reload|print|new <mod id>...

use dmm_core::developer::{self, Config, Position};
use dmm_core::game::Game;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, what, ids @ ..] = args.as_slice() else {
        panic!("give a game folder and what to do")
    };
    let game = Game::at(Path::new(dir)).expect("not a Defilade folder");
    let config = Config {
        on: true,
        mods: ids.to_vec(),
        ..Config::default()
    };
    match what.as_str() {
        "prepare" => developer::prepare(&game, &config).unwrap(),
        "reload" => developer::request(&game, &config, true).unwrap(),
        "new" => println!("{}", developer::new_mod(&game, &ids[0], "").unwrap()),
        _ => {
            for e in developer::log(&game, &Position::new()).entries {
                let place = format!("{}/{}:{}", e.id, e.file, e.line);
                println!(
                    "{} {:5} {place} {:?} +{}",
                    e.time, e.level, e.text, e.skipped
                );
                for f in e.trace {
                    println!("      {}/{}:{} {}", f.id, f.file, f.line, f.function);
                }
            }
        }
    }
}
