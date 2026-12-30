# Modded Multiplayer

**Experimental, from 0.6.2 on** (feature `lobby-mods`), and since 0.6.3 on unless the player turns it off. A menu of its own beside MULTIPLAYER in Defilade's main menu: a list of lobbies that says which mods each one runs, and a lobby page for the game's normal modes. It isn't The Scenario Box's list of lobbies. Tried in the real game (v0.1.277, DefiladeSE 1.3.2) and with real Steam by one person alone, in private lobbies: every page, all set-ups, two matches against a bot and the way back. Never with a second player, so finding, joining and playing in somebody else's lobby were only tried outside the game (December 2026).

## The idea

A modded lobby **is an ordinary lobby of the game with another label**. Seats, settings, map, passwords, START and joining stay the game's own functions. We draw our own pages over them, set some values more directly than the game's page does, and add the list of mods. So:

- A player without the manager who is invited gets the game's own page and can play.
- Everybody in a match has the same settings, because only values are used that the game takes anyway.
- The normal list doesn't show our lobbies, ours doesn't show normal ones, and a normal lobby is never changed.
- None of the game's checks is replaced or gone around.

## Where what is

The code is in `crates/dmm-core/lobby/modded/`. In the game's mods folder the files lie beside the rest of `dmm_lobby` as `modded_<name>.gd` (`PARTS` in `lobby.rs`).

| File | What |
|---|---|
| `hub.gd` | Holds the parts together, puts the button into the menu, opens and closes the window |
| `line.gd` | The game's lobby: open, join, leave, people, chat, START |
| `window.gd`, `look.gd` | The frame around every page, and what pages are made of |
| `browser*.gd` | The list: asking Steam, sorting and filtering, the page, and the list of mods or games to choose from |
| `told.gd`, `mods_view.gd` | What a lobby says about its mods, and how that list looks |
| `create.gd`, `rules.gd`, `settings.gd`, `setups.gd` | Opening a lobby, the match settings, saved set-ups |
| `maps.gd`, `maps_book.gd` | The map |
| `room.gd`, `seats.gd` | The lobby page |
| `compare.gd`, `join_page.gd` | This player's mods against a lobby's |
| `match.gd` | Into the match and back |

Only `line.gd`, `browser_search.gd`, `rules.gd`, `settings.gd`, `maps.gd`, `maps_book.gd`, `seats.gd` and `match.gd` touch the game. Each lists the names it needs in `NEEDS`; if an update removed one, that part is off and says so.

## What a lobby says

Only its owner can write these. All of it can come from a stranger, so it is cleaned and limited before it is shown, and nothing is ever loaded, downloaded or opened because of it.

| Key | |
|---|---|
| `game` | `dmm_modded` |
| `mm` | `1`, the version of these keys |
| `mm_title` | The lobby's name, at most 40 letters |
| `mm_mods`, `mm_n`, `mm_se` | The owner's mods, how many, and the version of DefiladeSE (`told.gd`) |

Mods that a player keeps to themselves are never in it, so no text may say that it names all mods. It doesn't say where the host is either. Joining is no yes to anything: the question about mods comes in the lobby (`lobby-consent.md`).

## The list

- With more lobbies than Steam gives for one question (100), it asks once more, only for those that can be joined. One after the other, through the game's own queue, and never while the player is joining.
- The search forgives one wrong letter in a word that no lobby has, and says so. "40k" finds "40,000". What only the filters hide isn't guessed.
- While the pointer is over the list and has moved in the last 30 seconds, no line changes its place. A lobby that went away or no longer fits the filters keeps its line until then and says so.
- Lobbies with a Steam friend in them stand first, also those that are only for friends. They carry a framed mark, because a stranger can write "friend" into a name. Who that is comes from the player's own Steam (`getFriendGamePlayed`), never from a lobby, and nothing about it goes anywhere. Tried with a made-up Steam only.
- The numbers beside mods and games count what the other filters leave, so no choice there leads to an empty list.
- A line names those mods first that were searched for, then those that are missing here.
- Joining ends after 20 seconds without an answer, or with Back. If Steam lets the player in later, the game leaves again by itself.

## Pages and panels

A page is a Control with `setup(hub)`, `opened(arg)`, `closed()`, `refresh()`, `title()`, `foot()` and `back()`. A panel has the first four. `refresh` comes at most once a frame and may not take away focus or text. `foot` gives the buttons: `{"text", "press", "main", "off", "careful"}`, where `off` says why it can't be pressed, and `careful`, as with Start, that it takes no press for a second if the page didn't have it before, and that the focus doesn't jump there. A button that only changes its words has a line in `SAME` in `window.gd`. A page whose main button matters more than the first thing in it can have `wants_foot() -> true`, and the focus begins there. Whoever has the focus at the foot keeps it on the button with the same name, or on the one that takes its place, and what waits for the player (`main`) is at the far right, never "Leave". `back_words()` is for a page whose way back leads somewhere special, as in the room: the menu, while the player stays in the lobby. News at the foot goes when a page opens, so say it after `go`.

The window makes everything on the pages larger (`_fit` in `window.gd`), by a button at its top right and a little by itself in small windows. So a page has to fit into 1280 x 720 of its own pixels, and whoever compares its places with those of the viewport divides by the scale of the canvas.

The manager's window leads there by "Modded lobbies" at its foot (`src-tauri/src/lobby/way.js`), which also turns the menu on. `npm run preview` shows it with `/?state=agreed`.

## Hosting

- What most hosts change (game, mode, tickets, teams, map) stands open at the top of the room's Match tab. Everything else shows its value and opens with a press.
- People before bots: when a change takes seats away, bots go first. Whoever loses a seat all the same is named to the host.
- Swap sides moves everybody to the seat across, bots included. The game takes a bot out as soon as a person sits down there, so all bots leave first and come back after the people.
- Ready counts for the side it was pressed on. Whoever is moved to the other side by somebody else has to press it again. Players without the manager stay ready, because only their own game can change that.
- Search and Destroy has team sizes of its own, from the game's list of them (`hunt_slots.gd`). Its armies are still chosen on the game's own lobby page.
- Who can find a lobby is settled when it opens. The game has no way to change it later.

## When it rests

The user's wish (December 28, 2026): the menu, new lobbies and the question about mods rest unless the manager on this PC is known to be the newest. "Couldn't check" counts like "an update is out", because a firewall could keep an old one quiet.

- `fresh.rs` writes the manager's answer into `manager.json` in the helper's folder, `../fresh.gd` reads it, and `../rest_page.gd` says why and what to do. A check counts for an hour. `rests()` in `hub.gd` is where the parts of this folder ask.
- The button in the menu leads to that page instead of the list. No lobby opens and START waits with a reason. A match that runs goes on, and the game's own multiplayer isn't touched.
- Each manager tells the lobby its version, a fingerprint of the source it was built from, and whether it is the newest (`dmm_app`). `app_problem` in `../consent.gd` is the only judge, and the room shows it under each name. It notices another build, never somebody who lies.
- The try is `try_rests.gd`. In a test version `DMM_TEST_NEWER` stands in for the check: empty for "nothing newer", a version for "this is out", `@<file>` for what is in that file at the moment.

## Trying it

`dev/modded/run.sh <Godot>` plays all tries on a made-up game with a made-up Steam: each page, the whole way from the menu to a rematch, two copies, a friend without the manager, only the keyboard, broken lobbies. Behind it a part of a try's name runs only that, and `pictures <folder> [page]` draws every page in two sizes. Look at those after a change to a page. GitHub's checks don't run it, so run it before each pull request.

`dev/first/run.sh` begins some of its ways in the list, with the manager's real window. `dev/lobby/run.sh` has the question about mods with the real DefiladeSE.

The made-up game only has the game's names, written anew. That a name still does what we think can only be seen in the real game.
