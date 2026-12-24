//! fence <mode> <seconds, or 0 to not wait> <command line>
//! fence read|change|nochange <folder>
//! With SAME_OUTPUT set, the program prints where this one does.
#[cfg(windows)]
fn main() {
    use containment::{grant, grant_app_container, launch_with, wait, Access, Mode};
    let args: Vec<String> = std::env::args().skip(1).collect();
    let access = match args[0].as_str() {
        "read" => Some(Access::Read),
        "change" => Some(Access::Change),
        "nochange" => Some(Access::NoChange),
        _ => None,
    };
    if let Some(access) = access {
        let start = std::time::Instant::now();
        println!("{} {}: {:?}, {:?}", args[0], args[1], grant(&args[1], access).and_then(|()| grant_app_container(&args[1], access)), start.elapsed());
        return;
    }
    let mode = Mode::parse(&args[0]).expect("mode");
    let seconds: u32 = args[1].parse().expect("seconds");
    match launch_with(mode, &args[2], None, std::env::var_os("SAME_OUTPUT").is_some()) {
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
