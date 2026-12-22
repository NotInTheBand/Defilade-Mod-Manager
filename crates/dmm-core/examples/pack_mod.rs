//! Packs installed mods the way developer mode does, and prints what their authors would see:
//!
//! cargo run -p dmm-core --example pack_mod -- <game folder> <folder for the zips>

use dmm_core::{developer::Config, game::Game, mods, pack};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, out] = args.as_slice() else {
        panic!("give a game folder and a folder for the zips")
    };
    let game = Game::at(Path::new(dir)).expect("not a Defilade folder");
    for m in mods::list(&game) {
        let to = Path::new(out).join(pack::file_name(&m));
        match pack::pack(&game, &m, &Config::default(), &to) {
            Ok(p) => {
                println!(
                    "{}: {} files, without {:?}",
                    p.path.display(),
                    p.files,
                    p.left_out
                );
                for found in p.mistakes {
                    println!("    {} {}", found.file, found.text);
                }
            }
            Err(e) => println!("{}: {e}", m.name),
        }
    }
}
