# Script guard and doors (prototype)

An experiment, not part of the app. The script guard decides which files a mod may use. This asks the person about everything else a mod can reach: going online, the home network, other programs on the PC, links, what was last copied, a picture of the whole screen, the microphone, and program code that a mod brings along.

Until the person answers, a connection just looks slow to the mod, and the game goes on. What was copied comes back empty, a picture of the screen black, and the microphone can't be opened. The answer is given outside the game, because a mod can press any button inside it.

- `guard.cpp`: the script guard. It began on branch `claude/project-thread-whv0n6`, which stays as it is, because older trial copies are built from it.
- `doors.h`: the doors. `udp.h`: which UDP connections belong to a match. `steam.h`: what a mod does through Steam's library.
- `tests/run.py`: test mods in a real Godot, with and without the guard.
- `../../crates/dmm-core/src/doors.rs`: the side outside the game. It keeps the questions, the answers and what was answered for good, guesses which mod it was, and talks to every copy of the game.
- `../../crates/dmm-core/examples/doors.rs`: stands in for the app, with answers from a file.

## How it works

- **Names are not looked up before a yes**, because the lookup alone can carry data out. The mod gets a stand-in address that leads nowhere. When it connects to it, we know which name was meant.
- **A yes to a name isn't a yes to the home network.** If the name leads there, or to this PC, that is a question of its own.
- **Links and pasting work as in a browser.** A link opens at once right after a click or key press, one for each. What was copied can be read right after Ctrl+V or Shift+Insert. These come from Windows, and a script can't make them. A link without a click is opened by the program outside, if the person agrees.
- **A mod's own program library** is asked about by its contents, so a changed file is a new question. Once it runs, nothing here holds it. It starts with the next game.
- **Which mod it was** is a guess from the mods' files: the one with the address in it, otherwise those that can go online at all.

## Matches

A match started through a Steam lobby sends nothing by itself that the doors could hold: Steam's library carries it, and the game's own copies only talk to each other inside the PC. A match by address also uses the network directly. `DMM_DOORS_WAYS` names a text file with the ports a match uses, `port <name> <first> [<last>]`, and the test servers it asks, `test <server> <port>`. Those pass and are only counted. The file isn't here. Without it, nothing outside this PC counts as the game's own.

`DMM_DOORS_NET` names a file, one for each copy of the game, in which every kind of connection is counted: near or far, which port of the list, who spoke first, how much. It has no address, no name and no account in it, so a player can send it to us after a match.

## Steam

Steam's library acts in the player's name and has its own way out of the PC. GodotSteam tells the engine about each of its functions once, at the start. `steam.h` stands in between and puts a check in front of those that could hurt somebody.

- **Asked about:** sending data to an account outside the player's lobby, Steam's browser, acting in the player's name towards friends, sign-in tickets, the friends list, items and Workshop, files in the Steam Cloud, achievements, and settings that could show the player's internet address.
- **Like the same thing without Steam:** web requests, links and the microphone follow the doors above.
- **Not touched:** what the game uses for lobbies and matches, and what only reads. Lobby and connection functions that lead to somebody in the player's own lobby pass. The way into a match is never held, only noted if it leads elsewhere.
- **Allowed right after a click:** Steam's own windows about a player, and a few invitations.
- **New functions** that we don't know are reported, never held, because an update of the game may need them.

A held call returns nothing, as if Steam weren't there, and works the next time after a yes. The log gets names of functions and how often they were called, never a player, a lobby or what was sent.

## Settings

`DMM_GUARD`: `log` only writes down what the script guard would refuse. `off`. Anything else refuses it.

`DMM_DOORS`: `tell` (default) lets everything through and reports it once. `ask` holds it. `off`. `DMM_DOORS_PIPE` is the pipe to the program outside. `DMM_STEAM` is `tell` (default), `ask` (only together with `DMM_DOORS=ask`) or `off`, and `DMM_STEAM_NAMES=1` lists every function of Steam in the log with what we do about it. `DMM_DOORS_UDP=1` together with `ask` also holds UDP to plain addresses, apart from what a match needs. It is off until a real match has shown that the list is complete.

The log leaves out addresses and most of a link. Only the program outside gets them, for the player alone.

## Build

    x86_64-w64-mingw32-g++-posix -std=c++17 -O2 -shared -static -o guard.dll guard.cpp -lws2_32 -lshell32 -lole32 -lgdi32 -liphlpapi

## Tried

In the official Godot 4.7.1 Windows release build, under Wine and on GitHub's Windows (`.github/workflows/joined-trial.yml`), and by hand under Wine with a made-up GodotSteam and Steam. Not tried: the real game and a real match. The files of the Steam test aren't in this repository.

Known gaps: UDP to plain addresses in the normal setting, and a mod's library once it was agreed to.
