//! Looks, from inside the fence, at what the trial depends on. Changes nothing.
//! check <report file> <game.pck> <folder it may change> <steamclient64.dll> <folders it may not change>...
#[cfg(windows)]
fn main() {
    use std::fs::{File, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt;
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Asks for the right to add a file to a folder, without adding one.
    let add = |folder: &str| {
        OpenOptions::new().access_mode(2).custom_flags(0x0200_0000).open(folder).map(drop)
    };
    let mut lines = vec![
        ("need", "read the game".to_string(), File::open(&args[1]).map(drop)),
        ("need", "change its own copy of the mods".into(), add(&args[2])),
        ("need", "talk to Steam".into(), containment::ask_steam(&args[3])),
        // Some Steam libraries are open to every user. The fence for players would close them,
        // but the trial changes no permissions outside its own folder.
        ("note", "change the game's big file".into(), OpenOptions::new().write(true).open(&args[1]).map(drop)),
    ];
    lines.extend(args[4..].iter().map(|f| ("stop", format!("change {f}"), add(f))));
    let text: String = lines
        .iter()
        .map(|(kind, what, result)| match result {
            Ok(()) => format!("{kind} {what}: YES\n"),
            Err(e) => format!("{kind} {what}: no ({e})\n"),
        })
        .collect();
    let _ = std::fs::write(&args[0], text);
}

#[cfg(not(windows))]
fn main() {}
