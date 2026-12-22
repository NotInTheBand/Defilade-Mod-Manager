# Defilade Mod Management

The name people see. The repository, the program file (`defilade-mod-manager`) and the identifier in `tauri.conf.json` keep the older "mod manager" name. Don't change the identifier: saved presets and settings live in a folder named after it.

Desktop mod manager for the Steam game Defilade. Rust with Tauri 2, plain HTML/CSS/JS interface, no bundler. Runs on Windows, Mac and Linux.

GitHub (`NotInTheBand/Defilade-Mod-Manager`, branch `main`) is the source of truth. This folder is a clone for testing: pull before starting, push when done, and leave nothing important only here. The repository is public, so commit with the GitHub noreply address set in this clone's git config, and never commit game files or other people's mods.

## Layout

- `crates/dmm-core`: all file handling, no UI. `game.rs` finds Steam and the game, `mods.rs` lists/toggles/removes, `order.rs` handles load order, `presets.rs` saved mod lists, `share.rs` turns one into text for Discord and back, `settings.rs` mod settings, `scan.rs` looks through files and folders for mods and flags duplicates before anything is installed, `changes.rs` compares an update with the installed copy, `install.rs` installs what an archive or unpacked folder holds, `check.rs` reads a mod's files for things that reach beyond the game, `unpack.rs` safely unpacks `.zip`, `.7z` and `.rar`, `extender.rs` handles DefiladeSE, `mac.rs` handles macOS code signing, `updates.rs` checks Nexus Mods for a newer one, `nexus.rs` does the same for mods and finds their author and page, `manager.rs` looks for a newer version of this app, `changelog.rs` reads `CHANGELOG.md`, `text.rs` makes text from mods fit to show and takes the user name out of what gets shared, `developer.rs` is developer mode (the helper mod and its log, new and linked mods), `mistakes.rs` checks scripts, `snapshots.rs` saves battles to start straight into, `session.rs` starts modded games and restores vanilla afterwards, `report.rs` explains what went wrong in the last one, `newest.rs` finds the mods that are new since the last good one, `exits.rs` finds out how the game's processes ended, `beside.rs` notices program files left next to the game, `names.rs` lists what mods can use in the game and finds mods that an update of the game may have broken, `saves.rs` copies saves before a modded game and puts them back. Tests sit beside the code.
- Clashes (also in the core): `script.rs` reads what a mod's scripts change, `conflicts.rs` finds where two mods change the same thing and which setting of each it depends on, `choices.rs` remembers settings changed to end a clash (`clashes.json`, beside `presets.json`), and `keys.rs` moves keys with the helper mod in `crates/dmm-core/helper`. Its `USED` lists the keys never offered, because the game, DefiladeSE or Steam uses them. The panel is `ui/clashes.js`. Try it with `cargo run -p dmm-core --example conflicts -- <fake game folder>`.
- `dev/snapshots/run.sh`: tries the snapshot helper in a stand-in game. `dev/snapshots/trial/trial.py` tries it in a separate copy of the real one, without anyone at the keyboard.
- `dev/keys/run.sh`: tries that helper in a real Godot with DefiladeSE.
- `dev/names/run.sh`: tries the helper in `crates/dmm-core/names` in a stand-in game, run by a release build of Godot with DefiladeSE.
- `dev/layers`: a prototype helper mod that stacks the scripts of two mods that replace the same game script. `dev/layers/test/run.sh` tries it in a real Godot with DefiladeSE. Not shipped or written by the app yet.
- `dev/icon/make.py`: makes the app's icons from the Nexus Mods main picture without its background. Don't use `tauri icon`: sizes under 64 pixels are a simpler drawing.
- `src-tauri`: thin Tauri commands over the core.
- `ui`: the page. Mod text is untrusted, so set it with `textContent`, never `innerHTML`, and through `plain` where `el`, `say` or `ask` don't do that already. `stay_here` in `src-tauri` keeps the window from opening any other page.
- A file name that comes from a mod goes through `holds` in `unpack.rs` before anything looks for it. On Windows, only checking whether `\\server\file` exists signs in to that server with the player's account.
- `.github/workflows/build.yml`: lints, tests, builds and test-installs on all three systems. Run by hand with `draft_release` ticked, it also makes a draft GitHub release with the text in `.github/release-notes.md`. Only the user publishes it. Actions are named by commit, a draft release is built only from `main` and without the build cache, and Cargo runs with `--locked`.
- Mac builds are signed ad hoc (`signingIdentity: "-"`). Without that, macOS calls a downloaded app damaged and offers no way to open it.

## Commands

- `npm run dev`, `npm test`, `npm run build`
- `npm run preview` serves the window at http://127.0.0.1:5178 with made-up mods, for looking at it in a browser. `dev/fake-backend.js` lists the other situations it can show. Keep it in step with the commands in `src-tauri/src/main.rs`.
- Before pushing: `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings` (CI enforces both)
- Try real archives safely: `cargo run -p dmm-core --example try_install -- <fake game folder> <archive>...`. The fake folder needs empty `Defilade.exe` and `Defilade.pck` files. Don't test against the real install. For the app itself, set `DMM_CONFIG_DIR` to a throwaway folder (it holds `settings.json` with `game_dir`, and `presets.json`), and on Windows point `APPDATA` at another one, or the app reads the real mods folder and DefiladeSE settings there.
- Keep one test build for the user, at `target/release`. Two copies side by side led them to test the old one.

## How Defilade modding works

Checked against the game (v0.1.261) and DefiladeSE 1.1.3's source in December 2026.

- Steam app id 5246700. Godot 4.7.1, encrypted `.pck`. No official mod support; mods load through DefiladeSE (Nexus Mods, mod 3).
- DefiladeSE replaces `libsentry.windows.release.x86_64.dll` and forwards to `libsentry_orig.dll` if present. Other mods use the same trick. We recognise stand-ins by the text `libsentry_orig` inside the DLL, and ours by `DefiladeSE` as well. Never back up a stand-in as the original.
- Mod folders, in order. Windows/Proton: `<game>/mods`, then `<user data>/mods`. Mac: `<user data>/mods`, then `mods` beside `Defilade.app`. The first copy of an id wins.
- User data: `%APPDATA%/Godot/app_userdata/Defilade`; on Mac under `~/Library/Application Support`; under Proton inside `steamapps/compatdata/5246700/pfx`.
- A mod is a folder with `mod.json`: `id` (matches the folder name), `name`, `version`, `author`, `description`, `priority` (lower loads first, default 100), `depends`, `entry` (default `main.gd`), `packs`, `patches`. Only `id` matters to us. Real mods stray from this (`requires`, `load_order`), so parse leniently.
- The F9 menu stores its off switches in `disabled_mods` in `<user data>/defiladese_config.json`, next to every mod's settings. Preserve the other keys. The running game overwrites this file.
- Nexus upload numbers (6) don't match DefiladeSE's own version (1.1.3), so `updates.rs` compares upload dates. It finds the installed copy's date from the size of the zip it came from, or from `KNOWN_VERSION`; raise that constant when a new DefiladeSE is checked. Nexus's file listing (`modFileContents`) lags by a week or more, so don't rely on it. It uses the public `api.nexusmods.com/v2/graphql`, which needed no key in December 2026 but isn't officially documented, so a failed check must never block anything.
- Mac loader: `Defilade.app/Contents/Frameworks/libsentry.macos.release.dylib`, original kept as `libsentry_orig.macos.release.dylib`. The Mac instructions on DefiladeSE's page say the same (December 2026), and make keeping the original optional. Not checked against the real Mac files.

Update checks: every connection goes through `ask` (Nexus Mods) and `get` (GitHub) in `updates.rs`. Both downloads ask Nexus Mods about mods, DefiladeSE and this app. Only the GitHub download also asks GitHub, through the `github` feature. They run once when the app opens, unless `check_updates` in `settings.json` is off, and send nothing but page numbers and this app's name and version. The app only links to a newer version and never installs it. Nexus's file rules restrict programs that go online. The user emailed their staff in December 2026 and chose to ship the checks meanwhile; if staff refuse, take them out. There is no offline build.

Mods taken down (`Trouble` in `nexus.rs`): the same request returns the page's `status` and each file's `scannedV2`. Compared with Nexus's v3 interface in December 2026: `wastebinned` is by staff, `removed` by the author, and `hidden`, `not_published` and `under_moderation` mean what they say. Of the first 210 Defilade pages, 6 were removed by staff and 14 by their authors, and 33 uploads were `QUARANTINED`, many of them translations. So never word any of this as proof that a mod is harmful. A flagged file is never offered as an update. What the person keeps anyway is in `kept` in `settings.json`.

The Nexus Mods files are built with `npx tauri build --no-bundle -- --no-default-features`, which drops the `github` feature. `.github/nexus-zip.py` packs them with `.github/nexus-readme.txt`; GitHub builds them for all three systems as `nexus-*`. Both builds stop WebView2 from contacting Microsoft. `ask` follows no redirects, so nothing but Nexus Mods is asked. If `settings.json` is damaged, the checks stay off.

Mods and Nexus pages: no `mod.json` names its page, and some have a wrong author ("you", "Local"). Nexus file names carry the mod number, so `install.rs` saves it with the file size in `dmm-source.json` in the mod's folder. `nexus.rs` trusts it only if the page has an upload of exactly that size. A Nexus file version ("24") often differs from the mod's own ("1.1.5"), so never compare the two; an update is a newer live upload that replaces ours. Checked with 11 real downloads in December 2026.

Load order: DefiladeSE sorts by `priority`, then id, then puts `depends` first. Nothing else sets it, so `order.rs` edits `priority` in as few `mod.json` files as it can and keeps the original as `dmm_own_priority`. That key also marks a place the person chose, which `install.rs` carries over on update.

Conflicts (read from 14 mods in December 2026): mods almost never replace files. They set values on live objects, swap an object's script with `set_script`, or register keys. Who wins depends on the kind. Values: a mod that keeps setting one beats a mod that sets it once, otherwise the later mod wins. Keys: DefiladeSE gives a key to the mod that registered it first. Swapped scripts: whichever swap happens last, whatever the load order, unless a mod backs off when it sees another's. The reader sees about half of the values the mods set, so never tell people that mods are compatible. `mods::list` hides our helper only if it is exactly what we wrote, so a mod can't hide behind its name. Never edit a mod's scripts to settle a conflict: The Undead's licence forbids it, and it checks its own files.

Shared lists: a line is `1. name | version | id | page`, inside a code block because Discord eats `_` and `*` elsewhere. A message holds 2,000 characters without Nitro, so long lists shorten the page to `#12`. People will keep old messages, so `share.rs` has to go on reading every format it ever wrote. A pasted list is untrusted: only a Nexus page number is taken from a link, and ids are only compared with installed ones. A preset keeps mods that aren't installed (`gone`) until the person takes them out or removes the mod in the manager.

Settings: the config holds only values. Types and labels exist only in `register_setting(...)` calls in the mods' scripts, so `settings.rs` parses those as text and never runs them. Choices built at run time come back as `in_game`.

Logs: DefiladeSE empties `defiladese_runtime.log` at every start and writes it in its own folder, or in the user data folder if it can't. The game's logs are in `<user data>/logs`, one per process. A vanilla run replaces those, so the guard reads them right after a modded game closes and saves the result as `mods/DefiladeSE/dmm-last-game.json`. Only logs changed since the game started count. The released game logs no errors in running scripts, so a report can only explain load failures and crashes. DefiladeSE's reload loads every mod again, so load failures from before the last one are left out. The game's version is `buildid` in Steam's `appmanifest_5246700.acf`.

Exit codes: some crashes reach no log. The Undead v0.9.0 crashes the game while it closes, with 0xC0000374, where a normal close gives 0 (December 2026). Steam starts the game, so the guard isn't its parent. `exits.rs` therefore watches each process from when the guard first sees it: a handle on Windows, `NOTE_EXITSTATUS` on Mac, and a pidfd on Linux, which gives the code only from kernel 6.15 on. Wine passes on just the last byte (0x74 for 0xC0000374; seen with Wine 9, not tried with Proton). A process that comes and goes between two looks, 2 seconds apart, is missed. An exit code never says which mod did it, so don't blame one.

Stopping and new mods: the Stop button writes `dmm-stopped` beside `dmm-session`, so the guard knows it wasn't a crash, and then ends every game process. `newest.rs` fingerprints the mods a game starts with. After 10 minutes without a serious problem, that line-up becomes the good one in `dmm-last-game.json`, and after a crash or a stop the difference is offered as what to try without. The fingerprint leaves out `priority` and the data files mods write, which change without the mod being newer. The game never logs a freeze, so only the player can say there was one. Never stop a game or turn a mod off without being asked, because the player may be in a match. `tests/stop.rs` stops a real program called `Defilade.exe`; it is in a file of its own because the other tests would take it for the game.

Files beside the game: `beside.rs` compares the names, sizes and dates of files that can run (`KINDS`), only at the top level of the program's folder, from before to after a modded game. It leaves the library to `Before` in `extender.rs`, and says nothing if Steam's `buildid` changed or an update is unfinished. It only tells, because the player may have added a file. Mods can write the report that names the files, so `path_of` checks each name before anything is moved.

Saves: `campaigns`, `saved_games` (battles, `game/<16 hex characters>/g1.dsav`, first seen in v0.1.261, about 22 MB each) and the small files beside them in the user data folder. `Kind::of` sorts them. Anything it doesn't recognise is `Other`, which is named to the player and never put back unless ticked. A copy is a list of SHA-256s, and `files` holds each file once for all copies. `Space` limits what battles take, and separately what unknown files take, so that one can't push out the other. A file that was left out is listed with `kept: false`, so a restore doesn't mistake it for one that wasn't there. Mods can write to the lists, so treat them as untrusted. The `lock` beside a battle isn't copied; whether the game needs it to load hasn't been tried. Everything in `SKIP` in `saves.rs` is left alone. `solo_split` is how the menu and battle processes talk to each other, so never touch it. A restore copies the current saves first, and refuses if they differ from what the window showed. Checked against one real user folder in December 2026.

The check (`check.rs`): DefiladeSE compiles any path in `entry`, `packs` and `load_script` and gives mods all of Godot, so nothing is contained. The check only informs. Never word a clean result as "safe". `install::add` refuses whatever isn't in the `Trusted` it is given, so a new way to add mods has to show the findings first. What the person accepted is in `trusted.json` beside `presets.json`. Many good mods build scripts at run time (`GDScript.new`), so that alone isn't flagged. `split` reads a script the way Godot does: without comments, and with every text in it looked at as a script of its own, because `"\n\tOS.execute"` in a text hides the call from a plain search. Any file can hold a script, so `holds_code` decides what is read, not the name. A member of `OS` that isn't in `HARMLESS` is asked about. Consent to something unreadable (`Kind::unreadable`) doesn't carry over to an update. Known ways past it: names put together at run time, folders climbed in a loop, and changing other mods inside the mods folder. Try changes against real mods with `cargo run -p dmm-core --example check_mods -- <mod folder>...`: of 12 downloads in December 2026, only Foot Soldier (an unreadable `.pck`) should ask. When a new DefiladeSE has been read through, add its fingerprint to `KNOWN` in `extender.rs`.

Names in the game (`names.rs`): the list is made on each person's own PC, by the helper mod `mods/dmm_names`. Never ship one, commit one, or put one on a public page: it comes from the game. Tests and the preview use made-up names only. Play puts the helper in place when the list isn't from the current `buildid`, the guard notes in `done.json` which build ran, and the next refresh keeps the list in `names` in the app's folder and takes the helper out. Godot tells any mod these names, but not the code. The helper reads only scripts the game has loaded (1,834 of 1,895 at the menu in v0.1.261), because loading one runs its static initialisers. It holds on to them from the start, since a mod can put its own script in their place. What a mod uses is guessed from words in its scripts: a name counts if the mod also names its script, or if at most two scripts have it. That is a hint, so never say that a mod still works. Compare two lists with the `update_names` example. `try_names` tries all of it in a copy of the game, unattended. So far it was only tried with made-up changes to a real list, not with two real versions. Godot's `JSON.stringify` leaves control characters in, which the game's constants have, so read anything Godot wrote with `json_from_godot`.

## Developer mode

Tested in December 2026 with DefiladeSE 1.1.3 in the official 4.7.1 release template, and once in the real game on Windows: log, reload, a linked folder and removal. Not covered there: starting through Steam in developer mode, the folder chooser, Mac and Proton.

- A release build has no checks on running scripts. A bad call, a missing property or a null is skipped and gives null, and calling a freed object crashes. Nothing is logged and a `Logger` hears nothing, so mid-battle mistakes can't be caught. Don't promise it.
- What does reach a `Logger`: `print`, `push_error`, engine errors, and parse errors with their line. DefiladeSE compiles mods from text, so Godot calls them `gdscript://<id>.gd`. `developer/helper.gd` finds the file by comparing the text. The game's own `godot.log` is written late, so a crash loses its end; the helper writes each line at once.
- The helper is `mods/dmm_developer`, put in place by Play and hidden from the list by `is_ours`. It never reloads in an online game or in a headless process, where online battles run.
- The check runs the person's own Godot on `developer/check.gd`. It adds a last line that can't compile, so Godot reports every mistake and never runs the script, not even its static variables. `preload` is the exception: Godot loads those files while reading, which ran scripts in scenes and started program files (tested December 2026). So `check.gd` puts its own loader first, which loads nothing. Of 82 scripts in 14 real mods, none got a false alarm from Godot. Repeat that with the `find_mistakes` example after changing it.
- `DMM_TEST_GODOT=<Godot> cargo test -p dmm-core` includes the test that needs Godot. `developer_log` is an example for trying the helper outside the game.
- A linked mod is a junction on Windows and a symbolic link elsewhere. Removing it moves only the link. Linking refuses what the person hasn't approved, like `install::add`.

Battle snapshots (`snapshots.rs`, helper mod `mods/dmm_snapshots`): the game itself can save and load a whole battle (`core/save_game.gd`, v0.1.261), so the helper only calls that. It isn't an interface for mods, so `_missing` checks each name and its number of arguments, and refuses if an update changed them.

- Snapshots are in `battle_snapshots` beside the mods folder. The helper points the game's `save_store.gd` there only while it saves or loads.
- The game keeps one campaign and overwrites it when any battle starts. Before a snapshot starts, the helper points `campaign_save.gd` at a throwaway file, and leaves it there until the game closes: pointing it back would let the test battle write to the real one. That is why it refuses while the player is in a battle of their own. Play's copy of the saves comes on top.
- The game's save goes by the path of an object's script and silently leaves out what isn't in `res://scripts`, unless a mod puts its script on the save's own list (read in v0.1.261 by the CPU mod's threads). So the helper counts soldiers, their brains, squads and vehicles with a mod's script when saving (`modded`, only a "may"), and compares what is there after loading (`missing_*`). Other kinds of objects aren't checked.
- The battle has to stand still while it is saved, and a loaded one starts standing still under the pause menu, so the helper sees to both. With DefiladeSE's single process switched off, a skirmish runs in a second process; `save_now` gets the save from there. A loaded battle always runs in one process.
- `make` uses the game's Performance battles. They can be saved only if they were started from the main menu, and nothing can be loaded from inside one, so the helper goes back to the menu first. In them the generals and supplies stand still (`holding`). The game drops that on loading and the helper sets it again.
- What people do in the window, scripts and AI assistants do with `defilade-mod-manager snapshot …` (`command.rs`), which prints JSON. A Windows release build has no console, so its output only shows when it is piped, as in `… | Out-Host`.
- Two loads needn't play out alike, because the time the AI gets depends on the PC. Compare averages, not single runs.

## Vanilla from Steam, modded from the manager

The user asked for this. At rest the game folder holds the game's own DLL, and the loader is parked as `mods/DefiladeSE/dmm-loader.dll`. Play puts it in place, writes `dmm-session` with a process id, starts a second copy of the app with `--guard <game folder>`, and opens the Steam link. The guard waits until the game has been gone for a few seconds and restores the original. `tidy` runs whenever the window refreshes and repairs a run that was cut short, unless a guard is alive. If the game is already running with mods and has no guard, `tidy` starts one.

Mac works the same way inside `Defilade.app`, with these differences. The kept original is moved back rather than copied, because an extra file would break the app's signature. The loader is signed for the local Mac if it has no valid signature. If the game is signed with the hardened runtime and no `disable-library-validation`, macOS refuses any loader, so Play stops with an explanation instead of re-signing the game. A test in `mac.rs` checks all this with a small real app on the Mac builder. Nobody has tried it with the real game yet.

The guard has to be at work before the game starts: `spawn_guard` waits until the marker holds the guard's process id, and otherwise Play stops. If starting fails, `play` removes the marker and the guard gives up at its next look, so it can't interfere with the next try.

Mods can change any file while they run, so the guard keeps the game's own library, the loader and `override.cfg` in memory from before the game started (`Before` in `extender.rs`) and puts back what differs. It leaves the library and `override.cfg` alone if Steam's `buildid` changed or `StateFlags` isn't 4, because an update may have done it. It never refuses to start the game over this. A guard started for a game that was already running, or a run that `tidy` cleans up after a power cut, has nothing earlier to compare with. Getting the loader out comes first; everything that can fail or hang, such as reading logs, comes after.

`disarm` treats a library it can't read as an error, never as vanilla, and works without the DefiladeSE folder too. Write game files only with `put`, which syncs to the disk before it renames.

The app's program file has more than one name: `defilade-mod-manager`, and `Defilade Mod Management.exe` in the Windows .zip for Nexus Mods. `guarded` recognises a guard by that name, so when a download gets a new one, add it to `PROGRAMS` in the tests of `session.rs`. Test builds have the first name, so they can't show a mistake with the second.

The game starts extra `Defilade.exe` processes for battles, so the loader has to stay until the last one closes.

## Version numbers

The user asked for a calm pace (December 2026). Published so far: 0.5.0 and 0.6.0, both on Nexus Mods on December 21 and 22.

- A number is used up only when a version is published for players, on Nexus Mods or as a GitHub release. Merging a feature or making a test build doesn't use one.
- Only fixes: raise the last number (0.6.1). New features, published together: raise the middle one (0.7.0). 0.10 can follow 0.9. Only the user decides when it is 1.0.
- Until then, `version` in `Cargo.toml` is the next public version with a test label, such as `0.6.0-test.3`. Raise only the count, on `main`, each time the user gets a new test build. Never change the version in a pull request.
- The label comes off for the build that will be published. A draft release refuses a version that still has one. After publishing, go to the next version with `-test.1`.
- The window shows the version at the bottom, so reports can be told apart.
- Windows and semver put a test version before the final one. Debian doesn't, so `build.yml` writes `~test` in the `.deb`. An `.msi` can't hold such a label.
- Main carried 0.6.0 and 0.7.0 for a day without publishing them, so older commits mention those.

## Changelog

`CHANGELOG.md` is built into the app and shown under Options, What's new. The user asked for these rules:

- List only versions that were published to players, plus the upcoming one at the top. Newest first.
- Write for players, in plain words: what they can now do or what was fixed, not how.
- Every feature or fix that players notice adds its own line to the upcoming version's entry, in the same pull request.
- The upcoming entry has no date. Add the date, as in `## 0.6.0 (2026-12-31)`, when taking the test label off to publish. A test fails if a version without a test label has no dated entry. After publishing, the first change players notice starts the next entry.

## Rules

- Never modify `Defilade.exe` or `Defilade.pck`.
- A new mod is installed into `mods_disabled`, so it starts off (the user asked for this). An update stays where the old version was. Making or linking a mod in developer mode still puts it in `mods`.
- Never delete a mod: move it to `mods_removed`.
- Unpack and check an archive fully before changing anything in the game folder. Treat every archive as hostile (path escapes, links, huge files): every entry name goes through `safe_path` in `unpack.rs`, and a mod's id through `is_safe_name`. The archive libraries are pure Rust so that a hostile file can't exploit C code, and `rars` is built without its encryption and writing features.
- Linux means the Windows build under Proton. There is no native Linux build of the game that we know of.
- After any change to `Cargo.lock`, run `python .github/licences.py` and commit `THIRD-PARTY-LICENSES.txt`, which ships with the app. CI checks it.
- Update `README.md` when behaviour changes.
