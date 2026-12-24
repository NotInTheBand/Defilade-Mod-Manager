# Containment experiment

Can the operating system keep a modded Defilade away from the rest of the computer, with Steam still
working and without administrator rights? This is an experiment. The app doesn't use it.

- `src/lib.rs`: the Windows fences. `Mode::Tight` is the one to build on. Its last function stands in for
  the library the loader replaces: the game Steam started starts itself again inside the fence and waits.
- `src/bin/probe.rs`: tries what a hostile mod might, and what the game needs.
- `src/ask.rs`: how the fenced game asks for the mods folder to be opened from outside.
- `src/overlay.rs`: opens the Steam overlay's own shared memory to the fenced game, from outside.
- `src/crash.rs`, `src/certificates.rs`, `src/sound.rs`: small stand-ins inside the game for calls the
  fence refuses: the crash reporter's pipe, reading trusted web certificates, news of sound devices.
- `src/debugger.rs`: watches a round from outside, for crashes while the game closes.
- `src/watch.rs`: notes what the overlay asks for, to explain failures, and can hold up a start to test slow ones.
- `mac.c`, `mac.sh`: the same for Mac. `linux.sh`: for Linux, with a stand-in for Proton.
- `godot`: a small game for the engine version Defilade uses.
- `src/outside.rs`: what the trial programs do outside the game: hear the doors, help the overlay, write the report.
- `windows.ps1`: the fence alone, on GitHub's Windows. It ran on branch `claude/project-thread-6kvjsj`, where
  the fence began. That branch stays as it is, because older trial copies are built from it.
- `.github/workflows/joined-trial.yml`: tries everything together, on this branch only.

In the reports, every `need` should say YES and every `stop` should say no.

## The trial with the real game

`src/bin/trial.rs` is a program for one person to play Defilade in the fence and report back. `STEPS.txt`
is their guide. It works on copies in its own folder, links the game's big file there only while the game
runs, and changes no file permissions anywhere else. The overlay's shared memory is opened only while
the game runs. `guard.sh` builds the script guard with its doors from `../guard`. Both only report here,
and nothing a mod does is held up. `trial.ps1` checks on GitHub that nothing outside the
folder changes, also when it is stopped halfway. DefiladeSE itself was only tried by hand, under Wine.
`overlay.ps1` checks the overlay and
the game's real crash reporter.

`src/bin/joined.rs` does the same with nobody at the keyboard, for scripts that already have a separate copy
of the game, such as one that lets two copies play each other. Its top says how to use it, and `joined.ps1`
tries it. Both programs need `ways.txt` with the ports of a match, see `../guard/README.md`. The one in
`stand-ins` is made up. Without the real one a match by address shows up as if a mod had made it.

Not solved: inside the fence the game's crash reports are saved, but sending them fails (Windows' own web
library answers "access denied"). Not using automatic proxy detection made no difference. The graphics
driver's cache in `AppData/LocalLow` can't be moved with `USERPROFILE`, only the one in `AppData/Local`.

A mod can set environment variables that copies of the game inherit, such as `DMM_FENCED` or `DMM_MODE`.
That doesn't open the fence: a copy keeps the fenced token it was started with, and Windows can only
restrict that further. `probe.rs` tries it. In the app,
`DMM_MODE` should go, and nothing outside the fence may trust a variable from inside.
