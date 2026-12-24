//! Stands in for the app while trying `prototypes/guard`: answers the game from a list.
//!
//! `doors <game folder> <pipe> <answers file> <choices file>`. A line of the answers file is
//! `<yes|always|no|never> <kind> <what>`. It is read again and again, so an answer can come later.
#[cfg(windows)]
fn main() {
    use dmm_core::doors::{Desk, Pipe, Say};
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [dir, name, answers, choices] = &args[..] else {
        panic!("doors <game folder> <pipe> <answers file> <choices file>")
    };
    let game = dmm_core::game::Game::at(dir.as_ref()).expect("a game folder");
    let desk = Desk::new(&game, choices.as_ref());
    let pipe = Pipe::new(name.clone(), desk, |link| println!("OPENED {link}")).unwrap();
    println!("READY");
    let mut told = 0;
    loop {
        let list = std::fs::read_to_string(answers).unwrap_or_default();
        let questions = pipe.desk.lock().unwrap().questions().to_vec();
        for q in &questions[told..] {
            println!(
                "{} {:?} {} | {:?}",
                if q.open { "ASKED" } else { "SAW" },
                q.kind,
                q.text,
                dmm_core::doors::who(&game, q)
            );
        }
        told = questions.len();
        for q in questions.iter().filter(|q| q.open) {
            let kind = format!("{:?}", q.kind).to_lowercase();
            let found = list.lines().find_map(|l| {
                let mut p = l.splitn(3, ' ');
                let say = p.next()?;
                (p.next()? == kind && p.next()? == q.what).then(|| say.to_string())
            });
            let say = match found.as_deref() {
                Some("yes") => Say::Yes,
                Some("always") => Say::Always,
                Some("no") => Say::No,
                Some("never") => Say::Never,
                _ => continue,
            };
            let acts = pipe.desk.lock().unwrap().answer(q.number, say);
            println!("SAID {say:?} {kind} {}: {:?}", q.what, acts);
            pipe.act(acts.unwrap_or_default());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Only for Windows, where the game runs.");
}
