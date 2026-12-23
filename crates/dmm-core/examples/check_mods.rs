//! Shows what the check finds in unpacked mods: `check_mods <mod folder>...`
fn main() {
    for dir in std::env::args_os().skip(1) {
        let started = std::time::Instant::now();
        let found = dmm_core::check::folder(dir.as_ref());
        println!("{} ({:?})", dir.display(), started.elapsed());
        for f in found {
            let mark = if f.asks { "ASK " } else { "note" };
            println!("  {mark} {} ({})", f.text, f.places.join("; "));
            for what in f.details {
                println!("         {what}");
            }
        }
        // Lines that only our reader doesn't understand show what it still has to learn.
        let rehearsed = dmm_core::check::rehearsal(dir.as_ref());
        for (file, line) in rehearsed.unread.iter().take(20) {
            println!("  unread {file}, line {line}");
        }
        println!("  {} steps", rehearsed.steps);
    }
}
