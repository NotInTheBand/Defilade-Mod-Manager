//! Compares two lists of the game's names and says which mods use what changed:
//! `cargo run -p dmm-core --example update_names -- <old names.json> <new names.json> <mod folder>...`
//! The lists are what the helper in `crates/dmm-core/names` writes. They come from the game,
//! so keep them out of the repository.

fn main() -> Result<(), String> {
    let args: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let [old, new, mods @ ..] = args.as_slice() else {
        return Err("Give an old and a new list, and mod folders".into());
    };
    print!("{}", dmm_core::names::try_out(old, new, mods)?);
    Ok(())
}
