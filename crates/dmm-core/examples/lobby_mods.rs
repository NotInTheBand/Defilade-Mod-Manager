//! Puts the helper for mods in agreed lobbies into a fake game folder, or takes it out, without
//! the window. For `dev/lobby/run.sh` and for two copies of the game on one PC:
//! `cargo run -p dmm-core --features lobby-mods --example lobby_mods -- <game folder> [off|refresh]`
//! `refresh` does what the window does whenever it looks while the game runs.
//! Start the game within 15 minutes, because an older list doesn't count.

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let dir = args.next().ok_or("Which game folder?")?;
    let game = dmm_core::game::Game::at(dir.as_ref()).ok_or("Defilade isn't in that folder")?;
    match args.next().as_deref() {
        Some("off") => dmm_core::lobby::clean(&game),
        Some("refresh") => dmm_core::lobby::refresh(&game)?,
        _ => dmm_core::lobby::prepare(&game)?,
    }
    Ok(())
}
