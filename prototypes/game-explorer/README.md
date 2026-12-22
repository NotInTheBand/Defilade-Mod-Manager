# Game explorer (prototype)

Tools for mod authors that build on what the running game tells any mod. Not part of the app.

- `helper`: a DefiladeSE mod. It writes `reference.json`, the names in the game's scripts (functions with their arguments, variables, signals, constants, inner classes), and answers questions from outside the game through `ask.json` and `answer.json`. It answers nothing in an online game. The game's code isn't available this way and isn't looked for.
- `ask.py`: asks the running game something: its state, a value, what changed in 5 seconds, or to start a battle.
- `viewer.html`: a page to search `reference.json`.
- `compare.py`: what changed between two of those files, and which of it a mod's scripts mention.
- `test/run.sh`: tries the helper in a made-up game run by a release build of Godot.

Don't put a `reference.json` from the real game in this repository or on a public page. It's the game's own content, and anyone can make one on their own computer.
