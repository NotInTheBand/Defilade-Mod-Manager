fn main() {
    let set = |name: &str| std::env::var(name).is_ok_and(|v| !v.is_empty());
    // Versions for players have no label such as -test.1.
    if set("CARGO_FEATURE_LOBBY_MODS") && !set("CARGO_PKG_VERSION_PRE") {
        panic!("lobby-mods is for development. A version for players is built without it.");
    }
    tauri_build::build()
}
