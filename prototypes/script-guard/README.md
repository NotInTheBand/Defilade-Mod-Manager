# Script guard (prototype)

An experiment, not part of the app. It asks whether a small DLL can keep every mod script inside the game's own folders, by checking the calls the game's engine makes to Windows.

- `guard.cpp`: the guard. It replaces entries in the import table of the game's `.exe`, in memory only. No game file is changed.
- `mod/attacks.gd`: about 45 ways out of the game folder. `mod/ordinary.gd`: things real mods do that must keep working.
- `run.py`: runs both in the official Godot 4.7.1 Windows build under Wine, without the guard, with it, and in log-only mode, then prints a table.

It has never run with the real game. Another experiment ran it in log-only mode on real Windows, which found a crash when the guard and the game use different C libraries; that is fixed here. It needs `wine64`, `g++-mingw-w64-x86-64-posix`, and the Godot 4.7.1 Linux editor and Windows release template:

    ip addr add 198.51.100.7/32 dev lo   # a stand-in for a server on the internet
    python3 run.py <linux editor> <windows_release_x86_64.exe> <scratch folder>

Known gaps: UDP (left open for multiplayer), what the Steam and Sentry DLLs do on a script's behalf, screenshots, the clipboard, a mod's own DLL, and bugs in the engine itself.
