//! What the player changes right before and right after a game isn't taken for something that a mod
//! did. In a file of its own for the same reason as `stop.rs`.

use dmm_core::{game::Game, mods, report, session};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn until(what: &str, done: impl Fn() -> bool) {
    let begun = Instant::now();
    while !done() {
        assert!(begun.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn switch(game: &Game, id: &str, on: bool) {
    let all = mods::list(game);
    let m = all.iter().find(|m| m.id == id).unwrap();
    mods::set_enabled(game, m.root, &m.entry, m.active_folder, on).unwrap();
}

fn add(dir: &Path, id: &str) {
    let folder = dir.join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("mod.json"), format!(r#"{{"id":"{id}"}}"#)).unwrap();
    fs::write(folder.join("main.gd"), "extends Node").unwrap();
}

#[test]
fn the_players_own_changes_are_no_tampering() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("Defilade");
    fs::create_dir_all(dir.join("mods/DefiladeSE")).unwrap();
    add(&dir.join("mods_disabled"), "before");
    add(&dir.join("mods"), "after");
    let program = match cfg!(target_os = "macos") {
        true => dir.join("Defilade.app/Contents/MacOS/Defilade"),
        false => dir.join("Defilade.exe"),
    };
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    fs::write(dir.join("Defilade.pck"), "").unwrap();
    let game = Game::at(&dir).unwrap();

    let (tell, news) = std::sync::mpsc::channel();
    let guard = std::thread::spawn({
        let dir = dir.clone();
        move || session::guard(&dir, None, None, Some(news))
    });
    until("the guard", || session::guarded(&game));
    // Steam takes its time, and the player turns on another mod.
    assert!(session::waiting(&game));
    switch(&game, "before", true);
    tell.send(session::News::Changed).unwrap();
    std::thread::sleep(Duration::from_secs(1));

    let mut run = Command::new(&program)
        .args(["--ignored", "--exact", "stays_open"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    // The guard writes that into its mark when it first sees the game.
    let mark = dir.join("mods/DefiladeSE/dmm-session");
    let seen = format!("{} seen", std::process::id());
    until("the game", || {
        fs::read_to_string(&mark).is_ok_and(|m| m == seen)
    });
    // Something a mod does isn't covered by it, also if the window says so too late.
    add(&dir.join("mods"), "stowaway");
    tell.send(session::News::Changed).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    run.kill().unwrap();
    run.wait().unwrap();

    // The player turns a mod off right after the game closed, as the window does it.
    session::let_close(&game);
    switch(&game, "after", false);
    guard.join().unwrap().unwrap();

    let last = report::last(&game, &mods::list(&game)).unwrap();
    let serious: Vec<_> = last.problems.iter().filter(|p| p.serious).collect();
    assert_eq!(serious.len(), 1, "{last:?}");
    assert_eq!(serious[0].found, ["Added or moved: stowaway"]);
}

#[test]
#[ignore = "stands in for the game in the other test"]
fn stays_open() {
    std::thread::sleep(Duration::from_secs(60));
}
