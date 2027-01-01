//! Stops a real program that is called like the game. In a file of its own, because the other
//! tests would take that program for a running game.

use dmm_core::{altered, game::Game, mods, report, session};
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
    let (tell, news) = std::sync::mpsc::channel();
    let guard = std::thread::spawn({
        let dir = dir.clone();
        let accepted = accepted.clone();
        move || session::guard(&dir, Some(&accepted), None, Some(news))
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
    // The guard writes that into its mark when it first sees the game.
    let mark = dir.join("mods/DefiladeSE/dmm-session");
    let seen = format!("{} seen", std::process::id());
    while !fs::read_to_string(&mark).is_ok_and(|m| m == seen) {
        assert!(begun.elapsed() < Duration::from_secs(30), "{seen}");
        std::thread::sleep(Duration::from_millis(100));
    }
    // The player accepts something and adds a mod, which the window tells the guard. Another mod
    // turns up without that.
    let more = serde_json::from_str(r#"{"late":["internet"]}"#).unwrap();
    tell.send(session::News::Accepted(more)).unwrap();
    for id in ["late", "stowaway"] {
        let folder = dir.join("mods_disabled").join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("mod.json"), format!(r#"{{"id":"{id}"}}"#)).unwrap();
        fs::write(folder.join("main.gd"), "extends Node").unwrap();
    }
    let late = mods::list(&game).into_iter().find(|m| m.id == "late");
    let added = altered::Added::of(&game, &late.unwrap()).unwrap();
    tell.send(session::News::Added(added)).unwrap();
    let written = || fs::read_to_string(&accepted).unwrap().contains("late");
    while !written() {
        assert!(begun.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(100));
    }
    // The mark is gone, and a window starts another guard before this one looks. That one knows
    // nothing from before the game, so it mustn't write the report or take over.
    fs::remove_file(&mark).unwrap();
    fs::create_dir_all(mark.join("x")).unwrap();
    let mut second = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "--nocapture", "guards_too"])
        .env("DMM_TEST_GAME", &dir)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(5));
    let own = std::process::id().to_string();
    let marked = fs::read_to_string(&mark).unwrap();
    assert_eq!(marked.split(' ').collect::<Vec<_>>(), [&*own, "seen"]);
    // As a mod could.
    let left = program.with_file_name("version.dll");
    fs::write(&left, "x").unwrap();
    fs::write(&accepted, r#"{"odd":["programs"]}"#).unwrap();
    session::stop(&game).unwrap();
    for p in waiting.drain(..) {
        assert!(!p.join().unwrap().success());
    }
    guard.join().unwrap().unwrap();
    assert!(second.wait().unwrap().success());
    assert!(!mark.exists());
    let last = report::last(&game, &mods::list(&game)).unwrap();
    // This game starts too soon after the guard for Windows' list of tasks, which the report may
    // say, but not as something serious.
    let problems: Vec<_> = last.problems.iter().filter(|p| p.serious).collect();
    assert!(last.stopped && problems.len() == 3, "{last:?}");
    let altered = problems.iter().find(|p| p.can_put_back).unwrap();
    assert_eq!(altered.found, ["Added or moved: stowaway"]);
    assert!(problems[0].files[0].ends_with("version.dll"));
    let odd = |p: &&&report::Problem| p.found == ["Accepted without you: odd"];
    assert!(problems.iter().any(|p| odd(&p)));
    let kept: serde_json::Value = serde_json::from_slice(&fs::read(&accepted).unwrap()).unwrap();
    let wanted = serde_json::json!({"sight": ["internet"], "late": ["internet"]});
    assert_eq!(kept, wanted);
    report::take_out_files(&game).unwrap();
    assert!(!left.exists());
    assert!(last.text.contains("Stop button"));
    assert!(session::stop(&game).is_err());
}

#[test]
#[ignore = "stands in for a second guard in the other test"]
fn guards_too() {
    let dir = std::env::var_os("DMM_TEST_GAME").unwrap();
    session::guard(dir.as_ref(), None, None, None).unwrap();
}

#[test]
#[ignore = "stands in for the game in the other test"]
fn stays_open() {
    std::thread::sleep(Duration::from_secs(60));
}
