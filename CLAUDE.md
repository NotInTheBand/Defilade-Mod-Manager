# Defilade Mod Manager

Desktop mod manager for the Steam game Defilade. Rust with Tauri 2, plain HTML/CSS/JS interface, no bundler. Runs on Windows, Mac and Linux.

GitHub (`NotInTheBand/Defilade-Mod-Manager`, branch `main`) is the source of truth. This folder is a clone for testing: pull before starting, push when done, and leave nothing important only here. The repository is public, so commit with the GitHub noreply address set in this clone's git config, and never commit game files or other people's mods.

## Layout

- `crates/dmm-core`: all file handling, no UI. `game.rs` finds Steam and the game, `mods.rs` lists/toggles/removes, `install.rs` handles zips, `extender.rs` handles DefiladeSE, `updates.rs` checks Nexus Mods for a newer one, `session.rs` starts modded games and restores vanilla afterwards. Tests sit beside the code.
- `src-tauri`: thin Tauri commands over the core.
- `ui`: the page. Mod text is untrusted, so set it with `textContent`, never `innerHTML`.
- `.github/workflows/build.yml`: lints, tests, builds and test-installs on all three systems. Run by hand with `draft_release` ticked, it also makes a draft GitHub release with the text in `.github/release-notes.md`. Only the user publishes it.
- Mac builds are signed ad hoc (`signingIdentity: "-"`). Without that, macOS calls a downloaded app damaged and offers no way to open it.

## Commands

- `npm run dev`, `npm test`, `npm run build`
- Before pushing: `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings` (CI enforces both)
- Try real archives safely: `cargo run -p dmm-core --example try_install -- <fake game folder> <zip>...`. The fake folder needs empty `Defilade.exe` and `Defilade.pck` files. Don't test against the real install. For the app itself, pick the fake folder with Change folder. On Windows the app also reads the real `%APPDATA%` mods folder, whichever game folder is chosen.

## How Defilade modding works

Checked against the game (v0.1.261) and DefiladeSE 1.1.3's source in December 2026.

- Steam app id 5246700. Godot 4.7.1, encrypted `.pck`. No official mod support; mods load through DefiladeSE (Nexus Mods, mod 3).
- DefiladeSE replaces `libsentry.windows.release.x86_64.dll` and forwards to `libsentry_orig.dll` if present. Other mods use the same trick. We recognise stand-ins by the text `libsentry_orig` inside the DLL, and ours by `DefiladeSE` as well. Never back up a stand-in as the original.
- Mod folders, in order. Windows/Proton: `<game>/mods`, then `<user data>/mods`. Mac: `<user data>/mods`, then `mods` beside `Defilade.app`. The first copy of an id wins.
- User data: `%APPDATA%/Godot/app_userdata/Defilade`; on Mac under `~/Library/Application Support`; under Proton inside `steamapps/compatdata/5246700/pfx`.
- A mod is a folder with `mod.json`: `id` (matches the folder name), `name`, `version`, `author`, `description`, `priority` (lower loads first, default 100), `depends`, `entry` (default `main.gd`), `packs`, `patches`. Only `id` matters to us. Real mods stray from this (`requires`, `load_order`), so parse leniently.
- The F9 menu stores its off switches in `disabled_mods` in `<user data>/defiladese_config.json`, next to every mod's settings. Preserve the other keys. The running game overwrites this file.
- Nexus upload numbers (6) don't match DefiladeSE's own version (1.1.3), so `updates.rs` compares upload dates. It finds the installed copy's date from the size of the zip it came from, or from `KNOWN_VERSION`; raise that constant when a new DefiladeSE is checked. Nexus's file listing (`modFileContents`) lags by a week or more, so don't rely on it. It uses the public `api.nexusmods.com/v2/graphql`, which needed no key in December 2026 but isn't officially documented, so a failed check must never block anything.
- Mac loader: `Defilade.app/Contents/Frameworks/libsentry.macos.release.dylib`, original kept as `libsentry_orig.macos.release.dylib`. From another modder's notes, not checked here.

## Vanilla from Steam, modded from the manager

The user asked for this. At rest the game folder holds the game's own DLL, and the loader is parked as `mods/DefiladeSE/dmm-loader.dll`. Play puts it in place, writes `dmm-session` with a process id, starts a second copy of the app with `--guard <game folder>`, and opens the Steam link. The guard waits until the game has been gone for a few seconds and restores the original. `tidy` runs whenever the window refreshes and repairs a run that was cut short, unless a guard or the game is alive. Mac is left out: its loader is inside the signed app and is installed by hand.

The game starts extra `Defilade.exe` processes for battles, so the loader has to stay until the last one closes.

## Rules

- Never modify `Defilade.exe` or `Defilade.pck`.
- Never delete a mod: move it to `mods_removed`.
- Unpack and check an archive fully before changing anything in the game folder. Treat every archive as hostile (path escapes, links, huge files).
- Linux means the Windows build under Proton. There is no native Linux build of the game that we know of.
- Update `README.md` when behaviour changes.
