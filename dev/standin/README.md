# Tools for writing mods: prototypes

Not part of the app. Made for a brainstorm in December 2026. Each `run.sh` says how to use it,
works in a temporary folder, and needs DefiladeSE, which isn't in this repository.

- `run.sh`: plays a pretend battle with mods in the modder's own Godot. Godot's editor build
  reports the mistakes that the released game keeps quiet about. `project/make.gd` builds the
  pretend game from the list DefiladeSE saves with "Dump API". Without such a list it uses the
  small made-up game in `pretend`, so real mods then get false alarms about names it lacks.
  It stops being useful where a mod needs the game's own behaviour: every function gives null.
- `closing`: finds models a mod still holds when the released engine closes, which can crash it,
  and tries taking mods out first.
- `completion`: completion for DefiladeSE and the game's classes from Godot's language server.
- `cargo run -p dmm-core --example pack_mod`: packs a mod for Nexus Mods and tries the zip.
