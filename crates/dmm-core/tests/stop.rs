//! Stops a real program that is called like the game. In a file of its own, because the other
//! tests would take that program for a running game.

use dmm_core::{game::Game, mods, report, session};
use std::fs;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn stops_a_running_game_and_says_so() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("Defilade");
    fs::create_dir_all(dir.join("mods/DefiladeSE")).unwrap();
    fs::create_dir_all(dir.join("mods/sight")).unwrap();
    fs::write(dir.join("mods/sight/mod.json"), r#"{"id":"sight"}"#).unwrap();
    let program = match cfg!(target_os = "macos") {
        true => dir.join("Defilade.app/Contents/MacOS/Defilade"),
        false => dir.join("Defilade.exe"),
    };
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::create_dir_all(dir.join("Defilade.app/Contents/Resources")).unwrap();
    fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    fs::write(dir.join("Defilade.pck"), "").unwrap();
    let game = Game::at(&dir).unwrap();

    // Beside the game here, but in the app's own folder otherwise.
    let accepted = dir.join("trusted.json");
    let own = r#"{"sight":["internet"]}"#;
    fs::write(&accepted, own).unwrap();
    let guard = std::thread::spawn({
        let dir = dir.clone();
        let accepted = accepted.clone();
        move || session::guard(&dir, Some(&accepted), None)
    });
    let begun = Instant::now();
    // As Play does, because the guard has to see how things were before the game.
    while !session::guarded(&game) {
        assert!(begun.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
    // The menu and a battle.
    let mut running: Vec<_> = (0..2)
        .map(|_| {
            Command::new(&program)
                .args(["--ignored", "--exact", "stays_open"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    // Unix keeps an ended child in the list until its parent has asked about it. The real
    // game isn't ours, so someone else does that.
    let mut waiting: Vec<_> = running
        .drain(..)
        .map(|mut p| std::thread::spawn(move || p.wait().unwrap()))
        .collect();
    while !(session::guarded(&game) && session::game_running(game.build)) {
        assert!(begun.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(100));
    }
    // Long enough for the guard to have seen it.
    std::thread::sleep(Duration::from_secs(3));
    // As a mod could.
    let left = program.with_file_name("version.dll");
    fs::write(&left, "x").unwrap();
    fs::write(&accepted, r#"{"odd":["programs"]}"#).unwrap();
    session::stop(&game).unwrap();
    for p in waiting.drain(..) {
        assert!(!p.join().unwrap().success());
    }
    guard.join().unwrap().unwrap();
    let last = report::last(&game, &mods::list(&game)).unwrap();
    // This game starts too soon after the guard for Windows' list of tasks, which the report may
    // say, but not as something serious.
    let problems: Vec<_> = last.problems.iter().filter(|p| p.serious).collect();
    assert!(last.stopped && problems.len() == 2, "{last:?}");
    assert!(problems[0].files[0].ends_with("version.dll"));
    assert_eq!(problems[1].found, ["Accepted without you: odd"]);
    assert_eq!(fs::read_to_string(&accepted).unwrap(), own);
    report::take_out_files(&game).unwrap();
    assert!(!left.exists());
    assert!(last.text.contains("Stop button"));
    assert!(session::stop(&game).is_err());
}

#[test]
#[ignore = "stands in for the game in the other test"]
fn stays_open() {
    std::thread::sleep(Duration::from_secs(60));
}
