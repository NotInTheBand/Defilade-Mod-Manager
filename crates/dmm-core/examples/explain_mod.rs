//! Prototype: says in plain words what a mod does, for someone who had it written for them.
//! Reads the scripts only, so it misses what it can't follow, and says so.
//!
//! cargo run -p dmm-core --example explain_mod -- <mod folder>...

use dmm_core::{
    check,
    script::{self, Act, Touch, When},
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn scripts(dir: &Path, name: &str, out: &mut Vec<(String, String)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = format!("{name}{}", e.file_name().to_string_lossy());
        if e.path().is_dir() {
            scripts(&e.path(), &format!("{file}/"), out);
        } else if file.ends_with(".gd") {
            let text = std::fs::read(e.path()).unwrap_or_default();
            out.push((file, String::from_utf8_lossy(&text).into()));
        }
    }
}

fn values<'a>(touches: impl Iterator<Item = &'a Touch>) -> String {
    let mut by_thing: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for t in touches {
        let (thing, value) = t.target.rsplit_once('.').unwrap_or(("the game", &t.target));
        by_thing.entry(thing).or_default().insert(value);
    }
    let part = |(thing, values): (&str, BTreeSet<&str>)| {
        let shown: Vec<&str> = values.iter().take(6).copied().collect();
        let rest = values.len() - shown.len();
        let more = if rest > 0 {
            format!(" and {rest} more")
        } else {
            String::new()
        };
        format!("{thing} ({}{more})", shown.join(", "))
    };
    by_thing
        .into_iter()
        .map(part)
        .collect::<Vec<_>>()
        .join("; ")
}

fn main() {
    for dir in std::env::args_os().skip(1) {
        let dir = Path::new(&dir);
        let mut files = Vec::new();
        scripts(dir, "", &mut files);
        let all: String = files.iter().map(|(_, t)| t.as_str()).collect();
        let touches = script::touches(&files, &|f| dir.join(f).exists());
        println!(
            "\n# {}",
            dir.file_name().unwrap_or_default().to_string_lossy()
        );

        println!("What it changes in the game");
        for (when, words) in [
            (When::Always, "All the time"),
            (When::Once, "At certain moments"),
            (When::Asked, "When you press something"),
        ] {
            let set = values(
                touches
                    .iter()
                    .filter(|t| t.when == when && matches!(t.act, Act::Set(_))),
            );
            if !set.is_empty() {
                println!("- {words}: {set}");
            }
        }
        for t in &touches {
            if let Act::Swap(methods) = &t.act {
                println!(
                    "- Replaces the game's script for {} ({} functions)",
                    t.target,
                    methods.len()
                );
            }
        }
        let keys: BTreeSet<String> = touches
            .iter()
            .filter_map(|t| match &t.act {
                Act::Key(Some(k)) if !k.label.is_empty() => {
                    Some(format!("{} ({})", t.target, k.label))
                }
                Act::Key(_) => Some(t.target.clone()),
                _ => None,
            })
            .collect();
        if !keys.is_empty() {
            println!(
                "- Listens for {}",
                keys.into_iter().collect::<Vec<_>>().join(", ")
            );
        }
        println!(
            "- Offers {} settings",
            all.matches("register_setting(").count()
        );

        println!("What it can reach outside the game");
        let found = check::folder(dir);
        if found.is_empty() {
            println!("- Nothing found. That doesn't prove there is nothing.");
        }
        for f in found {
            println!("- {}: {}", f.text, f.places.join("; "));
        }

        println!("Before you share it, try");
        if !touches.is_empty() && !all.contains("is_online_mp") {
            println!("- It never asks whether the game is online (is_online_mp), and it changes the game. Have it do nothing online.");
        }
        if !all.contains("func _mod_unload") && !touches.is_empty() {
            println!("- It has no _mod_unload, so its changes stay after Reload Mods or switching it off.");
        } else {
            println!(
                "- Switch it off in the F9 menu during a battle. Is everything back to normal?"
            );
        }
        println!("- Start a battle, finish it, start another, then close the game.");
        println!("- Play once with it alone, and once with your other mods.");
    }
}
