//! Installs archives into a game folder and prints what the manager sees. Point it at a
//! throwaway folder holding (empty) Defilade.exe and Defilade.pck files:
//!
//! cargo run -p dmm-core --example try_install -- <game folder> <mod.zip>...

use dmm_core::{extender, game::Game, install, mods, nexus, session, updates};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, zips) = args.split_first().expect("give a game folder");
    let game = Game::at(Path::new(dir)).expect("not a Defilade folder");
    for z in zips {
        println!("{:?}", install::from_zip(&game, Path::new(z)));
    }
    println!(
        "make vanilla: {:?}",
        session::tidy(&game, || Err("the game is running".into()))
    );
    println!("DefiladeSE: {:?}", extender::status(&game));
    println!("version: {:?}", extender::version(&game));
    println!("update check: {:?}", updates::check(&game, "dev"));
    for m in mods::list(&game) {
        println!("{} | {} | {} | {:?}", m.name, m.version, m.author, m.source);
    }
    println!("{:#?}", nexus::check(&game, "dev"));
}
