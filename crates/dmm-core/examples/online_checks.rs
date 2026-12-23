//! Shows where unpacked mods ask whether a match is online: `online_checks <mod folder>...`
//! With `--json` first, the whole record.
fn main() {
    let mut args = std::env::args_os().skip(1).peekable();
    let json = args.next_if(|a| a == "--json").is_some();
    for dir in args {
        let started = std::time::Instant::now();
        let record = dmm_core::online::look(dir.as_ref());
        if json {
            println!("{}", serde_json::to_string_pretty(&record).unwrap());
            continue;
        }
        println!("{} ({:?})", dir.display(), started.elapsed());
        println!("  {:?}, can be swapped: {:?}", record.answer, record.swap);
        let hint = dmm_core::suggest::suggest(dir.as_ref(), &record);
        let places = hint.places.iter().map(|p| p.what.as_str());
        println!(
            "  suggested: {:?}, {:?} {:?}",
            hint.kind,
            hint.why,
            places.collect::<Vec<_>>()
        );
        for u in &record.uses {
            let mut notes = format!("{:?} {:?}", u.form, u.moment);
            for (on, note) in [
                (u.swap, "swap"),
                (u.covered, "covered"),
                (u.in_text, "in a text"),
            ] {
                if on {
                    notes += &format!(", {note}");
                }
            }
            if let Some(name) = &u.kept {
                notes += &format!(", kept in {name}");
            }
            println!("  {}, line {}: {} [{notes}]", u.file, u.line, u.code);
        }
        for u in &record.unread {
            println!("  can't read {} ({:?})", u.file, u.why);
        }
    }
}
