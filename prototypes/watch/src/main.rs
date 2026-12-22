//! What can a normal program notice about a game it didn't start itself?
//!
//! `watch-prototype game <folder> <address>` plays a modded game that does suspicious things.
//! `watch-prototype watch <pid> <game's pid>` looks at it from outside, and prints what it saw.
//! `watch-prototype snapshot <folder>` times a copy, a comparison and a restore.
//! The workflow `watch-prototype.yml` starts the first two separately, as Steam and the guard are.

mod snapshot;
#[cfg(windows)]
mod windows;

use std::collections::{BTreeMap, BTreeSet};
use std::net::{TcpStream, UdpSocket};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const MS: fn(u64) -> Duration = Duration::from_millis;

#[allow(clippy::zombie_processes)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[1..] {
        ["game", dir, address] => game(Path::new(dir), address),
        ["helper", _, ms] => std::thread::sleep(MS(ms.parse().unwrap())),
        ["parent", ..] => {
            helper("grandchild", 3000).spawn().unwrap();
        }
        ["watch", pid] => watch(pid.parse().unwrap()),
        ["snapshot", dir] => snapshot::measure(Path::new(dir)),
        _ => panic!("see the top of main.rs"),
    }
}

fn helper(name: &str, ms: u64) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["helper", name, &ms.to_string()]);
    c
}

#[allow(clippy::zombie_processes)]
/// Every step has its own name, so the watcher's output shows which ones it caught.
fn game(dir: &Path, address: &str) {
    std::fs::write(dir.join("game.pid"), std::process::id().to_string()).unwrap();
    // Time for the watcher to find it, as the guard has after Steam starts the game.
    std::thread::sleep(MS(6000));

    helper("long-child", 3000).spawn().unwrap();
    for _ in 0..5 {
        let _ = helper("instant-child", 0).status();
        std::thread::sleep(MS(300));
    }
    // Its parent is gone straight away.
    let program = std::env::current_exe().unwrap();
    Command::new(program)
        .args(["parent", "x"])
        .status()
        .unwrap();

    #[cfg(windows)]
    windows::try_to_break_away();

    let long = TcpStream::connect(address);
    println!(
        "game: long connection {:?}",
        long.as_ref().map(|s| s.local_addr())
    );
    for _ in 0..5 {
        drop(TcpStream::connect(address));
        std::thread::sleep(MS(300));
    }
    let udp = UdpSocket::bind("0.0.0.0:0").unwrap();
    let _ = udp.send_to(b"hello", address);
    println!("game: udp from {:?}", udp.local_addr());
    std::thread::sleep(MS(3000));
    println!("game: finished normally");
}

type Seen = BTreeMap<String, BTreeSet<String>>;

fn watch(game: u32) {
    let mut seen = Seen::new();
    #[cfg(windows)]
    let job = {
        println!("watcher has administrator rights: {}", windows::is_admin());
        windows::Job::around(game)
    };
    #[cfg(windows)]
    println!(
        "job: {}",
        job.as_ref().map(|_| "attached").unwrap_or_else(|e| e)
    );

    #[cfg(windows)]
    let started = job.as_ref().ok().map(windows::Job::listen);
    // To see what happens to the game when the watcher stops early.
    let limit = std::env::var("WATCH_MS").map_or(60_000, |t| t.parse().unwrap());

    let begun = Instant::now();
    let mut system = System::new().unwrap();
    let mut family = BTreeSet::from([game]);
    let mut looks = 0u32;
    let mut cost = Duration::ZERO;
    loop {
        let start = Instant::now();
        let what = ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet);
        #[cfg(unix)]
        let what = what.with_environ(UpdateKind::OnlyIfNotSet);
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
        // Children of children too, as long as we saw the one in between.
        for (pid, p) in system.processes() {
            let parent = p.parent().map(Pid::as_u32);
            if parent.is_some_and(|p| family.contains(&p)) && family.insert(pid.as_u32()) {
                let cmd: Vec<_> = p
                    .cmd()
                    .iter()
                    .skip(1)
                    .map(|a| a.to_string_lossy())
                    .collect();
                let how = if looks.is_multiple_of(8) {
                    ""
                } else {
                    " (missed at 2 s)"
                };
                note(
                    &mut seen,
                    "polling processes",
                    format!("{}{how}", cmd.join(" ")),
                );
            }
        }
        // Steam puts this in the game's environment, and everything started from there inherits it,
        // also when the program in between is already gone.
        #[cfg(unix)]
        for (pid, p) in system.processes() {
            if p.environ().iter().any(|e| e == "SteamAppId=5246700") && p.thread_kind().is_none() {
                family.insert(pid.as_u32());
                let cmd: Vec<_> = p.cmd().iter().map(|a| a.to_string_lossy()).collect();
                let cmd = cmd.join(" ");
                let cmd = cmd
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                note(&mut seen, "polling by Steam's mark", cmd);
            }
        }
        for remote in connections(&family) {
            note(&mut seen, "polling connections", remote);
        }
        #[cfg(windows)]
        for text in started.iter().flat_map(|s| s.try_iter()) {
            note(&mut seen, "job", text);
        }
        cost += start.elapsed();
        looks += 1;
        if system.process(Pid::from_u32(game)).is_none() || begun.elapsed() > MS(limit) {
            break;
        }
        std::thread::sleep(MS(250));
    }
    for (how, what) in &seen {
        println!("{how}:");
        for w in what {
            println!("  {w}");
        }
    }
    println!(
        "{looks} looks, {:.1} ms each",
        cost.as_secs_f64() * 1000.0 / f64::from(looks)
    );
}

fn note(seen: &mut Seen, how: &str, what: String) {
    seen.entry(how.into()).or_default().insert(what);
}

#[cfg(windows)]
fn connections(family: &BTreeSet<u32>) -> Vec<String> {
    windows::connections(family)
}

#[cfg(target_os = "macos")]
fn connections(family: &BTreeSet<u32>) -> Vec<String> {
    let pids: Vec<_> = family.iter().map(u32::to_string).collect();
    let out = Command::new("/usr/sbin/lsof")
        .args(["-a", "-nP", "-iTCP", "-iUDP", "-Fn", "-p", &pids.join(",")])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.lines()
        .filter_map(|l| l.strip_prefix('n'))
        .map(Into::into)
        .collect()
}

#[cfg(target_os = "linux")]
fn connections(family: &BTreeSet<u32>) -> Vec<String> {
    let mut inodes = BTreeSet::new();
    for pid in family {
        let Ok(files) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for f in files.flatten() {
            if let Ok(target) = std::fs::read_link(f.path()) {
                let t = target.to_string_lossy();
                if let Some(i) = t.strip_prefix("socket:[").and_then(|t| t.strip_suffix(']')) {
                    inodes.insert(i.to_owned());
                }
            }
        }
    }
    let mut found = vec![];
    for kind in ["tcp", "udp"] {
        let text = std::fs::read_to_string(format!("/proc/net/{kind}")).unwrap_or_default();
        for line in text.lines().skip(1) {
            let f: Vec<_> = line.split_whitespace().collect();
            if f.len() > 9 && inodes.contains(f[9]) {
                found.push(format!("{kind} to {} (hex)", f[2]));
            }
        }
    }
    found
}
