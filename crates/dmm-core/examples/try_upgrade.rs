//! Updates an installed copy of this app with a file from this computer, instead of one from
//! GitHub. The rest is what the Update button does.
//!
//! try_upgrade <installed program or .AppImage> <installer, .dmg or .AppImage>

#[cfg(feature = "github")]
fn main() {
    use dmm_core::upgrade::{Download, Place};
    use std::path::PathBuf;
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let (program, new) = (args.next().unwrap(), args.next().unwrap());
    let place = match program.extension().is_some_and(|e| e == "AppImage") {
        true => Place::of_image(&program),
        false => Place::of_program(&program),
    };
    let place = place.expect("nothing that can be updated is installed there");
    let download = Download::from_file(&place, &new).unwrap();
    // The helper then waits for this process, as it would for the app.
    download.hand_over(std::process::id()).unwrap();
}

#[cfg(not(feature = "github"))]
fn main() {}
