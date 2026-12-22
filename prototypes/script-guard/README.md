# Script guard (prototype)

An experiment, not part of the app. It asks whether a small DLL can keep every mod script inside the game's own folders, by checking the calls the game's engine makes to Windows.

- `guard.cpp`: the guard. It replaces entries in the import table of the game's `.exe`, in memory only. No game file is changed.
- `mod/attacks.gd`: about 50 ways out of the game folder. `mod/ordinary.gd`: things real mods do that must keep working.
- `run.py`: runs both in the official Godot 4.7.1 Windows build under Wine, without the guard, with it, and in log-only mode, then prints a table.

On 22 December 2026 it ran in log-only mode with the real Defilade on a Windows PC, with two mods, and caused no faults. What it would have wrongly stopped there is now allowed, each as narrowly as possible, and `ordinary.gd` checks it. A second run that day, with those rules, logged only the three variables below and the mods folder button when no program outside was there to ask. A third, with a full battle, logged only Sentry's DLL under its other name, which is now allowed too. Blocking hasn't been tried in the real game.

Rules made from that run:

- `reg.exe` may only run Defilade's own read-only queries: Wine's key, and the graphics card's. The guard writes the command out again itself.
- `Wacom_Tablet.dat`, the older save folder `AI Cover System` and `Z:\etc\os-release` may be read, not changed.
- A library asked for by bare name is looked up only among those already loaded and in Windows' own folder.
- The mods folder is opened by a program outside the game, which the guard asks through the event named in `DMM_ASK`. See `prototypes/containment/src/ask.rs` on branch `claude/project-thread-6kvjsj`. This works with or without the fence, as long as that program runs. Without `DMM_ASK`, blocking mode refuses. No other folder can be opened.
- Scripts can't change environment variables, since copies of the game inherit them and one could switch the guard off. Three may be set, each only to what the game uses: `SteamAppId` and `SteamGameId` (GodotSteam, to Defilade's number) and `SENTRY_GODOT_LIB_PATH` (Sentry, to its own DLL in the game folder, under its normal name or `libsentry_orig.dll`).

It needs `wine64`, `g++-mingw-w64-x86-64-posix`, and the Godot 4.7.1 Linux editor and Windows release template:

    ip addr add 198.51.100.7/32 dev lo   # a stand-in for a server on the internet
    python3 run.py <linux editor> <windows_release_x86_64.exe> <scratch folder>

Known gaps: UDP (left open for multiplayer), what the Steam and Sentry DLLs do on a script's behalf, screenshots, the clipboard, a mod's own DLL, and bugs in the engine itself.
