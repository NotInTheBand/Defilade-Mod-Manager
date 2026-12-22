# Containment experiment

Can the operating system keep a modded Defilade away from the rest of the computer, with Steam still
working and without administrator rights? This is an experiment. The app doesn't use it.

- `src/lib.rs`: the Windows fences. `Mode::Tight` is the one to build on. Its last function stands in for
  the library the loader replaces: the game Steam started starts itself again inside the fence and waits.
- `src/bin/probe.rs`: tries what a hostile mod might, and what the game needs.
- `src/ask.rs`: how the fenced game asks for the mods folder to be opened from outside.
- `mac.c`, `mac.sh`: the same for Mac. `linux.sh`: for Linux, with a stand-in for Proton.
- `godot`: a small game for the engine version Defilade uses.
- `windows.ps1` and `.github/workflows/containment.yml`: run it all on GitHub's machines, on this branch only.

In the reports, every `need` should say YES and every `stop` should say no.

## The trial with the real game

`src/bin/trial.rs` is a program for one person to play Defilade in the fence and report back. `STEPS.txt`
is their guide. It works on copies in its own folder, links the game's big file there only while the game
runs, and changes no permissions anywhere else. `guard.sh` adds the script guard from the branch
`claude/project-thread-whv0n6`, set to only watch. `trial.ps1` checks on GitHub that nothing outside the
folder changes, also when it is stopped halfway. DefiladeSE itself was only tried by hand, under Wine.
The other tests run when a commit message contains `[all]`.
