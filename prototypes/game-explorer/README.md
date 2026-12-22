# Game explorer (prototype)

Tools for mod authors that build on what the running game tells any mod. Not part of the app.

- `helper`: a DefiladeSE mod. It writes `reference.json`, the names in the game's scripts (functions with their arguments, variables, signals, constants, inner classes), and answers questions from outside the game through `ask.json` and `answer.json`. It answers nothing in an online game. The game's code isn't available this way and isn't looked for.
- `ask.py`: asks the running game something: its state, a value, what changed in 5 seconds, or to start a battle.
- `viewer.html`: a page to search `reference.json`.
- `compare.py`: what changed between two of those files, and which of it a mod's scripts mention.
- `test/run.sh`: tries the helper in a made-up game run by a release build of Godot.

## What a run in the real game showed (22 December 2026, Defilade 0.1.261, DefiladeSE 1.1.3)

- All 1,895 scripts can be listed. 1,834 are loaded at the main menu, and reading those takes 2 seconds, so nothing has to be loaded for it. The file is 13 MB.
- `battle` started an offline skirmish from the menu. Other settings than the menu's own weren't tried.
- `read`, `snapshot`, `changes` and `watch` worked in the battle, on about 5,900 values at once.
- `set` changed `cam_pitch`, but the picture stayed as it was. Such a value needs the game's own function, here `set_cam_pitch`.
- The released game ignores `--nomenu`. Its scripts have a function that seals such options, so leave them alone.
- `compare.py` hasn't seen two real versions yet, only one with four changes made up by hand. It named the 5 of 14 mods that use what was changed.

Don't put a `reference.json` from the real game in this repository or on a public page. It's the game's own content, and anyone can make one on their own computer.
