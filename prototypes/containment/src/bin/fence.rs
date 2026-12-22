//! fence <mode> <seconds, or 0 to not wait> <command line>
//! fence sid
#[cfg(windows)]
fn main() {
    use containment::{app_container_sid_text, launch, wait, Mode, GAME_SID};
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "sid" {
        println!("{GAME_SID}\n{}", app_container_sid_text().unwrap());
        return;
    }
    let mode = Mode::parse(&args[0]).expect("mode");
    let seconds: u32 = args[1].parse().expect("seconds");
    match launch(mode, &args[2], None) {
        Err(e) => {
            println!("could not start: {e}");
            std::process::exit(98)
        }
        Ok((_, pid)) if seconds == 0 => println!("{pid}"),
        Ok((process, _)) => match wait(process, seconds * 1000) {
            Some(code) => std::process::exit(code as i32),
            None => {
                println!("still running after {seconds}s");
                std::process::exit(97)
            }
        },
    }
}

#[cfg(not(windows))]
fn main() {}
