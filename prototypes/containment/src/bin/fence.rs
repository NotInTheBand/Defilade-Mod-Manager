//! fence <mode> <seconds, or 0 to not wait> <command line>
//! fence grant <folder>
#[cfg(windows)]
fn main() {
    use containment::{grant, launch, wait, Mode};
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "grant" {
        println!("grant {}: {:?}", args[1], grant(&args[1]));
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
