//! Shows what the check finds in unpacked mods: `check_mods <mod folder>...`
fn main() {
    for dir in std::env::args_os().skip(1) {
        let started = std::time::Instant::now();
        let found = dmm_core::check::folder(dir.as_ref());
        println!("{} ({:?})", dir.display(), started.elapsed());
        for f in found {
            let mark = if f.asks { "ASK " } else { "note" };
            println!("  {mark} {} ({})", f.text, f.places.join("; "));
        }
    }
}
