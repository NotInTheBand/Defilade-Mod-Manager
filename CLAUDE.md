# Defilade Mod Manager

Desktop mod manager for the Steam game Defilade. Rust with Tauri 2, plain HTML/CSS/JS interface, no bundler. Runs on Windows, Mac and Linux.

GitHub (`NotInTheBand/Defilade-Mod-Manager`, branch `main`) is the source of truth. This folder is a clone for testing: pull before starting, push when done, and leave nothing important only here. The repository is public, so commit with the GitHub noreply address set in this clone's git config, and never commit game files or other people's mods.

## Layout

- `crates/dmm-core`: all file handling, no UI. `game.rs` finds Steam and the game, `mods.rs` lists/toggles/removes, `install.rs` handles zips, `extender.rs` handles DefiladeSE. Tests sit beside the code.
- `src-tauri`: thin Tauri commands over the core.
- `ui`: the page. Mod text is untrusted, so set it with `textContent`, never `innerHTML`.
- `.github/workflows/build.yml`: lints, tests and builds on all three systems.

## Commands

- `npm run dev`, `npm test`, `npm run build`
- Before pushing: `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings` (CI enforces both)
- Try real archives safely: `cargo run -p dmm-core --example try_install -- <fake game folder> <zip>...`. The fake folder needs empty `Defilade.exe` and `Defilade.pck` files. Don't test against the real install. For the app itself, pick the fake folder with Change folder. On Windows the app also reads the real `%APPDATA%` mods folder, whichever game folder is chosen.

## How Defilade modding works

Checked against the game (v0.1.261) and DefiladeSE 1.1.3's source in December 2026.

- Steam app id 5246700. Godot 4.7.1, encrypted `.pck`. No official mod support; mods load through DefiladeSE (Nexus Mods, mod 3).
- DefiladeSE replaces `libsentry.windows.release.x86_64.dll` and forwards to `libsentry_orig.dll` if present. Steam updates restore the original, which switches it off. We recognise the loader by the text `libsentry_orig` inside the DLL. Never back up a loader as the original.
- Mod folders, in order. Windows/Proton: `<game>/mods`, then `<user data>/mods`. Mac: `<user data>/mods`, then `mods` beside `Defilade.app`. The first copy of an id wins.
- User data: `%APPDATA%/Godot/app_userdata/Defilade`; on Mac under `~/Library/Application Support`; under Proton inside `steamapps/compatdata/5246700/pfx`.
- A mod is a folder with `mod.json`: `id` (matches the folder name), `name`, `version`, `author`, `description`, `priority` (lower loads first, default 100), `depends`, `entry` (default `main.gd`), `packs`, `patches`. Only `id` matters to us. Real mods stray from this (`requires`, `load_order`), so parse leniently.
- The F9 menu stores its off switches in `disabled_mods` in `<user data>/defiladese_config.json`, next to every mod's settings. Preserve the other keys. The running game overwrites this file.
- Mac loader: `Defilade.app/Contents/Frameworks/libsentry.macos.release.dylib`, original kept as `libsentry_orig.macos.release.dylib`. From another modder's notes, not checked here.

## Rules

- Never modify `Defilade.exe` or `Defilade.pck`.
- Never delete a mod: move it to `mods_removed`.
- Unpack and check an archive fully before changing anything in the game folder. Treat every archive as hostile (path escapes, links, huge files).
- Linux means the Windows build under Proton. There is no native Linux build of the game that we know of.
- Update `README.md` when behaviour changes.
