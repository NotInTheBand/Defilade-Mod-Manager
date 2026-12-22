# Tools for mods made with an AI assistant (prototypes)

Tried in December 2026, not part of the app.

- `watch/weave.mjs` and `watch/main.gd`: the watched run. Adds checks to a mod's scripts in memory and logs the
  mistakes that a release build of Godot passes over. `test/run.sh` tries it in a stand-in for the game with the
  release template and the real DefiladeSE. `test/mods/buggy` has 19 mistakes marked `BUG`: 18 are found. The
  misspelled event only shows as a function that never ran.
- `facts.mjs`: writes `AGENTS.md` and `CLAUDE.md` for a mod folder from the installed DefiladeSE.
- `assistant.mjs`: gives an assistant the guide, the watched run and a name lookup over MCP.
- `crates/dmm-core/examples/explain_mod.rs`: says in plain words what a mod does.

What to know before building on the watched run:

- It is only for mods the person works on. The Undead's licence forbids changing it, so it wasn't tried on it.
- 13 real mods: all 53 scripts still compile as well as before with 22,616 checks in them. 30 of them need classes of
  the real game, so for those only the absence of new complaints was seen. 7 were run in the stand-in, one of
  which crashes there without the checks too.
- Cost for a loop over 60 soldiers in every frame: 0.03 ms plain, 0.65 ms with all checks, 0.30 ms when lines that were
  fine 2000 times are only looked at now and then. A mistake that starts later can be missed for a while.
- It doesn't look at `elif` conditions, what a call returns within the same line, or one-line functions.
- The mod loads after the others, so mods that depend on it fail to load.
- `Watch` must not be reference counted. It crashed the release build on closing when it was.
- `Callable.create(value, "missing")` crashes a release build, so `builtins.json` lists what Array and the like can do.
  It is made from `godot --dump-extension-api`.
- Not tried in the real game, on Windows, with Reload Mods, or online.
