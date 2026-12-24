//! For dev/live/order.sh: loads mods that clash into a running game and takes them out, at random,
//! and looks each time whether they come to the same as after a restart.
//!
//! cargo run -p dmm-core --example live_order -- <game folder> make [held]
//! cargo run -p dmm-core --example live_order -- <game folder> <DefiladeSE settings> <seed> <seconds>

use dmm_core::{
    game::{Build, Game},
    live, mods,
    order::Key,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{collections::BTreeMap, fs, thread::sleep};

/// What each does to which value, and what it needs. Each puts back what it found.
const MODS: [(&str, i64, &str, &str, &str); 7] = [
    ("a", 10, "shared", "= 5", ""),
    ("b", 20, "shared", "= _was * 2 + 1", ""),
    ("c", 30, "other", "= 7", ""),
    ("d", 40, "shared", "= _was * 3", "b"),
    ("e", 50, "other", "= _was * 2 + 1", ""),
    // The game holds on to this one, because it brings a pack. It is on from the start.
    ("held", 60, "other", "= _was * 5", ""),
    ("f", 70, "shared", "= _was + 4", ""),
];

fn make(dir: &Path, with_held: bool) {
    for (id, priority, what, how, needs) in MODS {
        let held = id == "held";
        if held && !with_held {
            continue;
        }
        let dir = dir
            .join(if held { "mods" } else { "mods_disabled" })
            .join(id);
        fs::create_dir_all(&dir).unwrap();
        let needs = if needs.is_empty() {
            String::new()
        } else {
            format!("\"{needs}\"")
        };
        let packs = if held { "\"files.zip\"" } else { "" };
        let json = format!(
            r#"{{"id": "{id}", "priority": {priority}, "depends": [{needs}], "packs": [{packs}]}}"#
        );
        fs::write(dir.join("mod.json"), json).unwrap();
        let script = format!(
            "extends Node\nvar whose := \"{id}\"\nvar _rule = load(\"res://scripts/rule.gd\")\nvar _was\nfunc _mod_init(_api) -> void:\n\t_was = _rule.{what}\n\t_rule.{what} {how}\nfunc _mod_unload() -> void:\n\t_rule.{what} = _was\n"
        );
        fs::write(dir.join("main.gd"), script).unwrap();
        if held {
            // An empty zip.
            let end = [b"PK\x05\x06".as_slice(), &[0; 18]].concat();
            fs::write(dir.join("files.zip"), end).unwrap();
        }
    }
}

/// `shared` and `other` after a start with these mods, in this order.
fn after_a_start(ids: &[String]) -> [i64; 2] {
    let [mut shared, mut other] = [1, 1];
    for id in ids {
        match id.as_str() {
            "a" => shared = 5,
            "b" => shared = shared * 2 + 1,
            "c" => other = 7,
            "d" => shared *= 3,
            "e" => other = other * 2 + 1,
            "held" => other *= 5,
            "f" => shared += 4,
            _ => (),
        }
    }
    [shared, other]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(&args[0]);
    if args[1] == "make" {
        return make(&dir, args.get(2).is_some_and(|a| a == "held"));
    }
    let game = Game {
        dir: dir.clone(),
        build: Build::Windows,
        mod_roots: vec![dir.join("mods")],
        loader_config: Some(PathBuf::from(&args[1])),
    };
    let mut seed: u64 = args[2].parse().unwrap();
    let mut pick = move |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(99);
        (seed >> 33) % n
    };
    let until = Instant::now() + Duration::from_secs(args[3].parse().unwrap());
    let (mut tried, mut looks, mut told, mut wrong, mut sorted) = (0, 0, 0, 0, 0);
    let mut refused = BTreeMap::<String, u32>::new();
    while Instant::now() < until {
        let mut log = vec![];
        for _ in 0..=pick(5) {
            let all = mods::list(&game);
            let m = &all[pick(all.len() as u64) as usize];
            if m.id == "held" {
                continue;
            }
            let said = match m.enabled {
                true => live::unload(&game, &Key::of(m), &|_| true).map(|_| ()),
                false => live::load(&game, &Key::of(m)).map(|_| ()),
            };
            tried += 1;
            log.push(format!("{} {} {said:?}", m.id, m.enabled));
            if let Err(e) = said {
                let why = e.strip_prefix(&m.name).unwrap_or(&e).trim_start();
                *refused.entry(why.to_string()).or_default() += 1;
            }
            if pick(2) == 0 {
                log.push(format!("order {:?}", live::arrange(&game, &|_| true)));
            }
        }
        fs::write(dir.join("quiet"), "").unwrap();
        sleep(Duration::from_millis(1700));
        let done = live::arrange(&game, &|_| true);
        sorted += usize::from(done.as_ref().is_ok_and(|d| !d.is_empty()));
        log.push(format!("order {done:?}"));
        sleep(Duration::from_millis(700));
        let truth: Value =
            serde_json::from_slice(&fs::read(dir.join("truth.json")).unwrap()).unwrap();
        let places = live::places(&game);
        let mut on: Vec<_> = mods::list(&game);
        on.retain(|m| m.enabled);
        let on: Vec<String> = on.into_iter().map(|m| m.id).collect();
        let mut runs: Vec<String> = serde_json::from_value(truth["nodes"].clone()).unwrap();
        runs.sort();
        let mut there = on.clone();
        there.sort();
        let [shared, other] = after_a_start(&on);
        let same = truth["shared"] == shared && truth["other"] == other;
        looks += 1;
        told += usize::from(!places.fixed.is_empty());
        if runs != there || !places.to_start.is_empty() || (!same && places.fixed.is_empty()) {
            wrong += 1;
            println!("FAILED  on {on:?}, expected {shared} {other}: {truth} {places:?}");
            println!(
                "  {}\n  {}",
                log.join("\n  "),
                fs::read_to_string(dir.join("mods/dmm_live/late.json")).unwrap()
            );
        }
        fs::remove_file(dir.join("quiet")).unwrap();
    }
    println!("{tried} tried, {looks} looks, {sorted} put in order at the end, {told} times a restart was advised, {wrong} wrong");
    for (why, times) in refused {
        println!("  {times} times: {why}");
    }
    std::process::exit(i32::from(wrong > 0 || looks == 0));
}
