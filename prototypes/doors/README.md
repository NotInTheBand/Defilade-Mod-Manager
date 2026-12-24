# Doors (prototype)

An experiment, not part of the app. The script guard decides which files a mod may use. This asks the person about everything else a mod can reach: going online, the home network, other programs on the PC, links, what was last copied, a picture of the whole screen, the microphone, and program code that a mod brings along.

Until the person answers, a connection just looks slow to the mod, and the game goes on. What was copied comes back empty, a picture of the screen black, and the microphone can't be opened. The answer is given outside the game, because a mod can press any button inside it.

- `guard.cpp`: the script guard from branch `claude/project-thread-whv0n6`, with these doors added. That branch stays as it is, because trial copies are built from it.
- `doors.h`: the doors.
- `steam.h`: the same for what a mod does through Steam's library, see below.
- `../../crates/dmm-core/src/doors.rs`: the side outside the game. It keeps the questions, the answers and what was answered for good, guesses which mod it was, and talks to every copy of the game.
- `../../crates/dmm-core/examples/doors.rs`: stands in for the app, with answers from a file.

## How it works

- **Names are not looked up before a yes**, because the lookup alone can carry data out. The mod gets a stand-in address that leads nowhere. When it connects to it, we know which name was meant.
- **A yes to a name isn't a yes to the home network.** If the name leads there, or to this PC, that is a question of its own.
- **Links and pasting work as in a browser.** A link opens at once right after a click or key press, one for each. What was copied can be read right after Ctrl+V or Shift+Insert. These come from Windows, and a script can't make them. A link without a click is opened by the program outside, if the person agrees.
- **A mod's own program library** is asked about by its contents, so a changed file is a new question. Once it runs, nothing here holds it. It starts with the next game.
- **Which mod it was** is a guess from the mods' files: the one with the address in it, otherwise those that can go online at all.

## Steam

Steam's library acts in the player's name and has its own way out of the PC. GodotSteam tells the engine about each of its functions once, at the start. `steam.h` stands in between and puts a check in front of those that could hurt somebody.

- **Asked about:** sending data to an account outside the player's lobby, Steam's browser, acting in the player's name towards friends, sign-in tickets, the friends list, items and Workshop, files in the Steam Cloud, achievements, and settings that could show the player's internet address.
- **Like the same thing without Steam:** web requests, links and the microphone follow the doors above.
- **Not touched:** what the game uses for lobbies and matches, and what only reads. Lobby and connection functions that lead to somebody in the player's own lobby pass. The way into a match is never held, only noted if it leads elsewhere.
- **Allowed right after a click:** Steam's own windows about a player, and a few invitations.
- **New functions** that we don't know are reported, never held, because an update of the game may need them.

A held call returns nothing, as if Steam weren't there, and works the next time after a yes. The log gets names of functions and how often they were called, never a player, a lobby or what was sent.

## Settings

`DMM_DOORS`: `tell` (default) lets everything through and reports it once. `ask` holds it. `off`. `DMM_DOORS_PIPE` is the pipe to the program outside. `DMM_STEAM` is `tell` (default), `ask` (only together with `DMM_DOORS=ask`) or `off`, and `DMM_STEAM_NAMES=1` lists every function of Steam in the log with what we do about it. `DMM_DOORS_UDP=1` also holds UDP to plain addresses. It is off until a real match has shown whether the game needs them.

## Build

    x86_64-w64-mingw32-g++-posix -std=c++17 -O2 -shared -static -o guard.dll guard.cpp -lws2_32 -lshell32 -lole32 -lgdi32 -liphlpapi

Tried on 23 December 2026 in the official Godot 4.7.1 Windows release build under Wine. Not tried: the real game, Windows itself (only the Rust side is, by the build), the fence, IPv6, a real match.

Steam was tried on 24 December 2026 with a made-up GodotSteam and a made-up Steam, opened before and after the guard, never with the real ones. A check costs about 0.1 microseconds there.

Known gaps: UDP to plain addresses in the normal setting, and a mod's library once it was agreed to.
