<!-- Written by Defilade Mod Management. Add your own notes to another file: this one is replaced when you ask for it again. -->
# How Defilade is put together

A guide for AI assistants and people who make mods for the Steam game Defilade. It is not official and doesn't come
from the game's makers. It describes the structure in our own words and names the scripts, variables and functions
that a mod is most likely to need. It holds none of the game's code, which is encrypted and should stay that way.

**Checked against Defilade v0.1.261 (21 December 2026) and DefiladeSE 1.1.3, unless a line says otherwise.** The big
battles were measured with DefiladeSE 1.2.1. The game
is in early access and changes often. In another version, treat every name here as a guess until you have seen it.

How sure each part is:

| Mark | Meaning |
| --- | --- |
| **[seen]** | Seen or measured in the running game |
| **[tested]** | Tried in the official Godot 4.7.1 release build with a made-up game, not in Defilade |
| **[mods]** | Read in the code of published mods or of DefiladeSE |
| **[names]** | The name exists in the game. What it does is worked out from the name, its arguments and its type |

A **[names]** line can be wrong about what something does. Try it before you build on it.

## The short version

1. Everything hangs from one object, the game: `api.get_game()`. Its lists `soldiers`, `squads` and `vehicles` are the
   battle, and its variables lead to every other system.
2. A soldier is two objects: the body (`soldier.gd`) and its mind (`soldier_brain.gd`). `soldier.brain` leads to one
   and `brain.body` back. **A squad's `members` and `leader` are minds, not bodies.**
3. `team` is the side. `force` is one army within a side. Money and manpower are counted for both.
4. Parts of the battle run on worker threads, and a battle can run in a second process. Code that replaces the game's
   own functions has to survive both. Code that listens and sets values mostly doesn't notice.
5. The released game reports no mistakes in running scripts. A wrong name is skipped without a word.
6. Online, one computer decides and the others draw. Change nothing there.

## The engine

- Godot 4.7.1, in a build of the game's own (`4.7.1.stable.defilade_mt8a`), all in GDScript, with GodotSteam and
  Sentry added. Drawing uses Forward+ on Vulkan and runs on its own thread. **[seen]**
- The game's files are packed and encrypted. A mod can't read the code, but it can ask any loaded script for its
  functions, arguments, variables, constants and signals. **[seen]**
- There are 1,895 scripts, and 1,834 are already loaded at the main menu. So replacing a script's file through a
  resource pack comes too late for nearly all of them. **[seen]**
- It is a release build. A call to something that doesn't exist, a missing property or a null is skipped and gives null.
  Calling something that was freed can crash the game. **[tested]**
- **The physics rate isn't fixed.** We saw 60 steps a second in the menu and a small battle, and 30 or 20 in big ones.
  **[seen]** So use `delta`, or `Engine.physics_ticks_per_second`, and don't count steps.
- The physics engine is Jolt, and it takes little of the time even in big battles. **[seen]**
- Distances are metres and y is up. Maps are centred on (0, 0, 0): a small one reached 726 m each way. **[seen]**

## Where things are

All scripts are in `res://scripts/`. The counts are from v0.1.261. **[seen]**

| Folder | Scripts | What it holds |
| --- | --- | --- |
| `core` | 315 | The game object, match settings, saves, everything online, the thread and frame helpers, graphics quality |
| `ai` | 163 | Minds of soldiers and squads, cover, the map for finding ways, the campaign's general |
| `units` | 151 | Soldiers, their classes, and one script for nearly every way of moving or being hurt |
| `vehicles` | 115 | Vehicles, helicopters, launchers, crews, armour |
| `weapons` | 50 | Rockets, bombs, drones, mines, grenades |
| `logistics` | 251 | Money, manpower, bases, buildings, the computer's general, campaign supply |
| `world` | 230 | Ground, towns, buildings, trenches, tunnels, water, trees |
| `modes` | 126 | One script or family for each game mode |
| `ui` | 337 | Panels, menus, the radar, fog of war, and the layer that turns clicks into orders |
| `fx` | 134 | Explosions, smoke, blood, sound |
| `mission` | 23 | Missions and their editor |

Names in capitals below, such as `Kind`, are enums in the script's constants. Don't copy their numbers, because they
can shift between versions. Read them:

```gdscript
var kinds = load("res://scripts/vehicles/vehicle.gd").get_script_constant_map()["Kind"]
if vehicle.kind == kinds["TANK"]:
```

## The scene

The game object is the node `Main` under the root, with the script `core/game.gd`. It is there from the main menu on and
stays the same object when a battle starts. **[seen]** Reach the rest through its variables, not through node paths,
because many nodes have names made up at run time.

| Variable of the game | What it leads to | Node in a battle |
| --- | --- | --- |
| `soldiers`, `squads`, `vehicles` | Lists of what is on the field | Directly under `Main` |
| `retired` | Soldiers taken out of the battle | |
| `cfg` | Settings of this match, `core/match_config.gd` | |
| `supply` | Money, manpower, bases and buildings, `logistics/supply_net.gd` | `Supply` |
| `command` | The player's selection, orders and building tools, `ui/command.gd` | `Command` |
| `rts_commander` | The computer's general, `logistics/rts_commander.gd` | `RtsCommander` |
| `map` | Finding ways and danger, `ai/tactical_map.gd` | `Map` |
| `cover` | Places to take cover, `ai/cover_system.gd` | `Cover` |
| `arena` | The ground and everything built on it, `world/arena.gd` | `Arena` |
| `trench`, `tunnels`, `walls` | What gets dug and built | `Trench`, `Tunnels`, `Walls` |
| `fog`, `shroud` | Fog of war | |
| `hud`, `audio`, `radio`, `shouts` | Panels and sound | |
| `camera` | The camera in use | |
| `net_game` | Everything online, `core/net_game.gd` | `NetGame` |
| `ai_scheduler` | Deals out thinking time to soldiers | |
| `campaign`, `conquest`, `operation`, `survival`, `royale`, `hunt`, `sandbox` | The mode's own object, or null in other modes | |
| `player_team`, `player_force` | Which side and army the player has | |
| `match_over`, `winner` | How it ended | |

All of these were read in the menu and in a skirmish. **[seen]**

The main menu has about 2,200 nodes. A small battle with 22 soldiers had about 64,000, nearly all of them scenery under
`Arena`. **[seen]** So never walk the whole tree or search it by name during a battle, and keep a `node_added` handler
to one quick check.

## How a battle runs

1. **Starting.** The menu (`ui/tester_menu.gd`) sends its signal `play_pressed` with a map number. Sending that signal
   from a mod starts an offline skirmish with the settings in the menu. **[seen]**
2. **Loading.** About 30 seconds in our run, spread over some 700 frames: soldiers' models, then ground, water, towns,
   trees, cover, flags and last the generals. **[seen]** Mods run meanwhile, and much is still null.
3. **`match_started`.** DefiladeSE sends it when the world is built. The loading picture is still up for some seconds,
   and soldiers can still be missing. Wait for `soldier_spawned` rather than reading the list
   once.
4. **Fighting.** Each physics step moves soldiers and vehicles. Seeing, thinking and finding ways are dealt out over
   several steps (see "Minds"). **[names]**
5. **`match_ended`.** DefiladeSE sends it when `match_over` turns true, or when the player leaves. **[mods]**

Defilade keeps one saved war, and **starting any battle replaces it.** **[seen]** Say so before you ask someone to try
a mod in a battle, so they can copy their saves first. Defilade Mod Management does that when it starts a modded game.

The modes are in the enum `Mode` of `core/match_config.gd`: `SKIRMISH`, `CONQUEST`, `TRENCHES`, `OPERATION`, `RTS`,
`RANGE`, `SIEGE`, `SANDBOX`, `STUDIO`, `SURVIVAL`, `CAMPAIGN`, `ROYALE` and `HUNT`. The skirmish from the menu is `RTS`:
its log said so, with five flags and 150 tickets a side. **[seen]**

## Bodies, sight and shooting

- Soldiers and vehicles are bodies with one collision shape each. The map is thousands of separate solid blocks, about
  6,500 in our small battle, and the ground is one body of over 900 pieces. **[seen]**
- `units/soldier.gd` names its physics layers: `LAYER_WORLD`, `LAYER_SOLDIER` and `LAYER_ROOF`. A soldier's `BODY_MASK`
  is world and roofs, so soldiers don't bump into each other. The game keeps them apart in another way. **[names]**
- By default a soldier sees 46 m and hears 64 m (`SIGHT_RANGE` and `HEAR_RANGE` in `ai/soldier_brain.gd`), changed by the
  class. They see a little over 100 degrees to each side, notice anyone within 5 m, and remember an enemy for about
  9 seconds. **[names]**
- Smoke isn't a solid thing, so a ray goes through it. Ask `game.smoke_blocks(a, b)` as well. **[names]**
- What the player sees through the fog of war is worked out apart from what soldiers see. **[names]**
- A bullet is a straight line checked at the moment of firing, and the tracer is only a picture. Rockets, shells,
  grenades and bombs are objects that fly. A shot also scares soldiers close to its line. **[names]**
- An explosion does many jobs: harm, throwing people, craters, breaking walls, then new cover and routes around the
  damage. Many at once are costly. **[names]**
- Cast your own rays in `_physics_process`, not from threads. Four threads asking at once got a few wrong answers from
  Godot's older physics engine, and none from Jolt, which the game uses. **[tested]** Rays from threads haven't been
  tried in the game itself.

## Soldiers

`units/soldier.gd` is a `CharacterBody3D` with about 1,000 variables. These are the useful ones. **[seen]** for the
values, **[names]** for the functions.

| Name | What it is |
| --- | --- |
| `hp` | 100 when unhurt |
| `dead`, `downed`, `retired` | Dead, lying wounded and can be saved, taken out of the battle |
| `team`, `force` | Side and army |
| `cls` | The soldier's class and weapon, `units/soldier_class.gd` |
| `ammo`, `spare_mags`, `grenades`, `smokes`, `rockets` | What they carry |
| `suppression` | How pinned down they are |
| `move_speed`, `posture`, `below` | Pace, stance, and whether they are underground |
| `brain` | The mind |
| `record` | Name, rank and experience, `units/service_record.gd` |
| `take_damage(amount, from)`, `revive()`, `resupply(mags, grenades)`, `add_suppression(value)` | |
| Signals `died(who)`, `went_down(who)`, `fired(who, from, to, hit)` | |

`cls` holds the weapon: `damage`, `fire_interval`, `mag_size`, `mags`, `reload_time`, `spread`, `burst_lo`, `burst_hi`,
`sight_range`, `ideal_range`, `move_scale` and more. **[seen]** `make(kind)` builds one. **[names]** Whether soldiers share
one object hasn't been checked, so when you multiply a value, remember which objects you already changed.

The classes are in its enum `Kind`: `RIFLEMAN`, `LMG`, `MARKSMAN`, `MEDIC`, `SUPPORT`, `ROCKET`, `DRONE`, `MORTAR`,
`ENGINEER`, `CREW`, `MANPADS`, `ATGM`, `SNIPER`, `SPOTTER` and a few helpers. **[seen]**

A soldier being carried, healed, thrown by a blast, climbing or riding has a script of its own that moves the body
meanwhile. Setting a position or a pose then has no effect or looks broken. **[names]**

## Minds

`ai/soldier_brain.gd` is a node named `Brain` under each soldier. **[seen]**

- `state` is what they are doing, from the enum `State`: `ADVANCE`, `MOVE_TO_COVER`, `IN_COVER`, `PEEK`, `REPOSITION`,
  `RESCUE_GO`, `DOWNED`, `DEAD`, `RESUPPLY`, `WITHDRAW`, `DIG`, `REPAIR`, `PRONE` and more. **[seen]**
- `body`, `squad`, `map` and `game` lead to the rest.
- `take_order(at, slot, radius, direct, kind)`, `attack(who)`, `hold_here()`, `clear_order(...)`, `set_stance(...)` give
  orders to one soldier. **[names]**
- `status_word()` and `state_name()` give text for a panel. **[names]**

**Thinking is rationed.** From 80 soldiers on, `core/combat_scheduler.gd` keeps queues for seeing, thinking and finding
ways, with a time limit for each step. The constants say that a soldier looks around about 11 times a second and thinks
about 6.5 times, and less often in big battles. **[names]** So a value you set may take a moment to matter, and a soldier
may act on what was true a moment ago. Three things follow, if this reading is right:

- The limit is in real time, so a slow computer, or a slow mod, makes soldiers think later. The same battle can go
  differently twice. Compare two games without your mod before you blame it for a difference.
- A target or position you set directly can be replaced at the next thought. Give an order instead.
- In battles with 300 soldiers or more the queues were never empty, and the longest waits were 4 to 8 seconds. **[seen]** So a late reaction there is normal and no sign of a broken mod.
- Quiet soldiers think less often, and wake up when something happens near them. **[names]** They are still moved in every
  step and, with everything in one process, posed in every frame, near or far. **[seen]**

## Squads

`ai/squad.gd` is a plain node directly under `Main`. **[seen]**

- `members` and `leader` are **minds**. Use `member.body` for the soldier, and check both with `is_instance_valid`.
- `alive()` gives those who still fight, `centre()` where they are. **[names]**
- A squad collects the enemies its men report, makes a plan and hands out roles. **[names]**
- `team`, `player` (belongs to the player), `objective`, `callsign`, `formation`, `hulls` (their vehicles). **[seen]**
- `cmd` is the current order, from the enum `Cmd`: `NONE`, `MOVE`, `HOLD`, `SUPPRESS`, `FLANK_L`, `FLANK_R`, `ASSAULT`,
  `CAPTURE`, `WITHDRAW`. **[seen]**
- Give orders with `order_move(at, face)` instead of setting `objective`. **[names]**

## Vehicles

`vehicles/vehicle.gd` is a `CharacterBody3D` too, and helicopters are vehicles with their `heli` set. **[names]**

- `kind` comes from the enum `Kind`: `TANK`, `APC`, `TRUCK`, `TECHNICAL`, `ARTILLERY`, `HIND`, `LEOPARD`, `BMP`, `BRADLEY`,
  `T90`, `APACHE`, `BLACKHAWK`, `STRYKER`, `EXCAVATOR` and about twenty more. **[seen]** `is_tank()`, `is_apc()`,
  `is_transport()` and the like sort them. **[names]**
- `hp`, `dead`, `team`, `force`, `player`, and `crew` (`vehicles/vehicle_crew.gd`). **[seen]** The top `hp` differs for each
  kind, so remember what a vehicle started with instead of assuming 100.
- `take_fire(amount, from)` where `from` is a **place**. A soldier's `take_damage` wants the attacker. **[names]**
- `order_to(at)`, `order_along(points)`, `cancel_orders()`. **[names]**
- Signal `knocked_out(who)`.
- A vehicle without a crew stands still. `crew.can_drive()` and `crew.can_shoot()` tell. **[names]**

## Sides, armies and money

- `team` is 0 or 1, and some matches have a third. In our skirmish the player was team 0, army 0. **[seen]** Always
  compare with `player_team`.
- The three factions are `BLUE`, `RED` and `REBELS` (`core/faction.gd`). `game.faction_of(team)` tells which one a team is.
  Any faction can be on any team. **[names]**
- Money and manpower belong to `game.supply`. Read them with `balance(team, force)` and `men(team, force)`. Change them with
  `credit(team, amount, force)`, `spend(...)`, `credit_men(...)` and `spend_men(...)`. **[names]** Published mods use `credit`
  and `spend`, and give a negative amount for the opposite. **[mods]** Don't write to the lists behind them: some are kept for
  each side and some for each army.
- `fobs` and `facilities` are the bases and buildings. **[seen]** `fob.gd` is a base, and `facility.gd` a building with a
  `Kind`: `BARRACKS`, `FACTORY`, `RESEARCH`, `HELIPAD`, `MEDIC_TENT`, `DOCKS`, `SILO`.
- Useful signals of `supply`: `supply_changed`, `bought`, `fob_built`, `fob_lost`, `fob_captured`, `delivered`,
  `manpower_changed`, `town_taken`. They save you from looking every frame.
- Limits on army size are in `logistics/men_cap.gd`, `army_cap.gd` and `front_cap.gd`, as static functions. **[names]**

## The computer's side

- `rts_commander` plays the general in a skirmish. `general(team)` gives its character: how much it keeps back, when it
  expands, what it builds. **[names]** The log names the one that was dealt. **[seen]**
- The many `rts_*.gd` files in `logistics` are its advisers, one for each matter: economy, scouting, artillery, air, mines.
- The campaign has a general of its own, in `campaign_mind_*.gd`. A change to one doesn't reach the other.
- The general plays with the same money and limits as a player, through `supply`. **[names]**

## Adding units

The game object has functions for it: `spawn_squad_card(team, at, tool, rally)`, `spawn_rts_infantry(team, at, kind)`,
`spawn_rts_vehicle(team, at, want, factory)` and `spawn_helicopter(team, at, facing, kind)`. **[names]** Published mods call
`spawn_squad_card`, `spawn_rts_infantry` and `spawn_helicopter`. **[mods]** `tool` is from the enum `Tool` in `ui/command.gd`.

Use these and never `Soldier.new()`: a soldier needs a mind, a squad, a class, a model and a place in the lists. Get the
height with `supply.ground_y(at)`, and stay clear of solid ground with `map.is_solid_world(at)`. **[names]**

## The world

- `arena.boxes` lists every solid block: walls, houses, rocks. Our small map had about 10,000, and cover and routes are
  built from them. **[seen]**
- Damage the world with `arena.damage_sphere(...)` or `game.apply_blast(...)`, never by removing nodes. Collision, cover,
  routes and drawing are separate and have to change together. **[names]**
- `map.find_path(from, to)` and `map.find_vehicle_path(from, to)` are costly searches. The game limits how much time it
  gives them, so don't call them for many units in one frame. **[names]**
- `map.sight_clear(a, b)` and `map.walk_clear(a, b)` answer simple questions. **[names]**
- `game.enemies_near(team, at, radius)` and `game.near(at, radius)` find soldiers through a grid the game keeps. **[names]**
  Use them instead of going through all soldiers for each soldier: with 300 soldiers that took 14 ms in our stand-in, and
  1.3 ms with a grid. **[tested]**
- Routes avoid danger: places near known enemies and under fire cost more. Broken walls, new trenches and wrecks change
  the grids, so don't keep a copy of your own. **[names]**
- `cover.points` had 18,000 places on that map. Each is for one soldier. **[seen]** for the number, **[names]** for the rest.
- 3D sound has a fixed number of players and drops the least important sound when all are busy. **[names]** So don't
  count on every sound being heard.
- Trees, grass and many props are drawn in batches (`MultiMeshInstance3D`). There is no node for one tree. **[seen]**

## Camera and panels

- **Setting a value isn't always enough.** Setting `game.cam_pitch` changed the number and not the picture. **[seen]** Use
  `set_cam_pitch(degrees)`. Look for a `set_...` function before you write to a variable.
- `camera_position()`, `camera_zoom()`, `follow_camera(target)` and `stop_follow_camera()` are there too. **[names]**
- The game builds many panels again whenever something changes, and sets texts and sizes every frame. A change made once
  disappears. Published interface mods apply theirs again each time, or run after the game with a high
  `process_priority`. **[mods]**
- Put your own panels in a `CanvasLayer` of your own instead of inside the game's.
- Keys the game uses: F3, F4, F8 and F11. F9 is DefiladeSE's menu and F12 is Steam's. Players can change the
  game's keys. **[seen]**

## Threads

- `core/tick_crew.gd` runs soldiers' steps and `units/pose_crew.gd` their poses on worker threads once there are enough of
  them. `core/hull_crew.gd` is made to do so for vehicles. **[names]**
- **DefiladeSE's events and your `_process` run on the main thread.** Reading and setting simple values from there is what
  all published mods do.
- Don't call `randf`, `randi`, `shuffle` or `pick_random` in code that runs in a battle. They all draw from one shared
  generator. Make a `RandomNumberGenerator` of your own.
- A function of yours that **replaces** one in `soldier.gd` or `soldier_brain.gd` may be called from several threads at
  once. It must not touch anything shared: no counters, lists, nodes or logging.
- Don't start threads of your own that touch the game's objects.

## Big battles

Measured in a battle of the game's own Performance page that began with 400 soldiers and few vehicles, on a fast computer.
**[seen]** Three runs of the same battle went at 66, 69 and 93 % of full speed. The slow ones may have shared the computer
with something else, so take the pattern from this and not exact numbers.

- **One thread does nearly everything.** The main thread was full while most of the computer was idle. A mod's events and
  `_process` run on that same thread, so all the time your mod takes makes the battle slower.
- Most of the time went to the game's scripts, more of it in the physics steps than in the frames. The engine itself took
  a small part.
- When turns take too long, the game allows two physics steps in each (`core/catch_up.gd`) and **the battle goes into
  slow motion**. So take times that should follow the battle from the game's clock, `game.sim_time`, and not from the
  real one.
- The biggest parts were animation, the decisions of squads (above all rescuing the wounded), and moving soldiers.
- The nodes of dead soldiers stay in the scene, so count the living.

To measure your own mod:

- The game's Performance page, under Single Player, starts battles of a fixed size from `modes/bench_battles.gd`. They are
  better for comparing than a normal battle, but two runs of the same one differed by 40 %. So switch your mod's work on
  and off several times within one battle. They replace the saved war like any other battle.
- 14 seconds after that page opens, the game starts a check of the computer that changes the zoom and graphics and
  pauses now and then. What you measure during it says nothing about your mod.
- Godot's `Performance.TIME_PROCESS` and `TIME_PHYSICS_PROCESS` give the worst moment of the last second and not the average.
  The milliseconds in the log's `[perf]` line seem to do so too. Compare frames a second, or take
  `Time.get_ticks_usec()` yourself.
- `api.is_in_match()` is already true while a battle loads. Wait until `game.sim_time` moves before you measure.

## A battle can run in a second process

- **Without mods**, a battle for one player normally runs in a second `Defilade.exe`, while the first one is the window
  that draws it. They talk over a local connection. **[seen]** The script is `core/solo_split.gd`.
- **DefiladeSE turns this off** by default (`single_process_sp`), so with mods the battle normally runs in the game you
  see. **[seen]** If a player turns it back on, a change made from a key or a menu reaches only the copy that draws, and
  the battle overwrites it. **[mods]** `api.is_solo_split_active()` tells whether it is in use, and the static `is_child`
  in `core/solo_split.gd` which copy you are in. In one short try with 400 soldiers the picture was
  smoother and the battle no faster. **[seen]** Both copies share DefiladeSE's settings and log.
- **Online**, whoever hosts can run the battle in a second, windowless copy (`core/mp_split.gd`). **[names]** DefiladeSE
  loads mods in the second copy too, which we saw in a battle for one player. **[seen]** So don't assume a window, a camera or a player: `DisplayServer.get_name() == "headless"` tells.

## Online games

- One computer runs the battle and the others receive the results. Soldiers and vehicles on the others are puppets
  (`net_puppet`), and what you set on them is overwritten. **[names]**
- The host sends each kind of thing with a script of its own (`core/net_*.gd`). A mod can't add to that, so what only one
  player has is either invisible to the others or makes the games differ. **[names]**
- Ask `api.is_online_mp()` before you change anything, **each time** and not just once at the start, because someone can
  join later. A mod for looks or panels can stay on. A mod that changes the battle should do nothing.

## Ways to change the game, safest first

1. **Listen.** `api.on(...)`, and signals of the game's objects. `soldier_spawned`, `squad_spawned` and `vehicle_spawned`
   come from a look 5 times a second, so up to 0.2 seconds late. **[mods]**
2. **Call the game's own functions.** They keep the rest in step.
3. **Set a value** of a live object. Remember the old one, and put it back in `_mod_unload` and when the battle ends,
   unless something else has changed it since. If the game keeps setting it too, set it again when it changes, and not
   every frame for every unit.
4. **Set a static variable** of a script: `load("res://scripts/...").set("name", value)`. It counts for every object at
   once. **[tested]** The game has thousands of true or false ones. Names with `old` seem to bring back earlier
   behaviour, and names ending in `_verify` to compare old and new. **[names]** Change one at a time, only while testing,
   and remember the old value.
5. **Swap an object's script** with `set_script` for one that `extends` the original. This is the risky one:
   - It sets **every** variable of that object back to its default. **[tested]**
   - Two mods that swap the same script undo each other. **[tested]**
   - The author of a popular mod gave it up for the live supply and command scripts and blames it for crashes. **[mods]**
   - If nothing else works, do it on a new object from `node_added`, before the game sets it up. Call `super` and never
     rewrite a function whose code you can't see.

What doesn't work **[tested]**: replacing a static function, making the game's own `X.new()` build your class, and giving
a game script new source with `reload`. That last one reports success, keeps the old code and resets the script's static
variables.

## What goes wrong most

- **Treating squad members as soldiers.** `squad.members[0].hp` gives nothing. It is `squad.members[0].body.hp`.
- **Keeping a unit too long.** Soldiers and vehicles are freed. Check `is_instance_valid(it)` each time.
- **Counting the dead.** Skip whoever is `dead`, `downed` or `retired`.
- **Doing much for every unit in every frame.** One physics step took up to 3 to 4.5 ms with only 22 soldiers on a fast computer, and a
  whole frame at 60 a second has 16.7 ms. **[seen]** Spread work over frames, or look a few times a second.
- **Using `api.get_prop` in a loop.** It builds a list of all properties, about 1,000 for a soldier. 300 calls took 25 ms.
  **[tested]** Use `unit.hp`, or `unit.get("hp")` when the name may be missing. `api.set_prop` and `api.has_prop` do the
  same.
- **Logging for every unit or every frame.** Each line opens and closes DefiladeSE's log file. **[mods]**
- **Changing a shared model, material or sound.** Many objects can use the same one, so it changes for all of
  them. Make a copy with `duplicate()` first.
- **A function named like one of Godot's** but with other arguments, such as `_set`. The mod loads without an error and
  then does nothing. **[tested]**
- **Leaving nodes outside the scene.** Models kept in a variable and never freed crashed the game while it closed. **[seen]**
  Free them in `_exit_tree`. DefiladeSE 1.2.1 calls `_mod_unload` when the game closes, and older versions don't.

## Finding out more

- **Never make up a name.** Ask the game. This works in the released game and shows no code:

```gdscript
var script = api.get_game().get_script()
for m in script.get_script_method_list():
	if "spawn" in m["name"]:
		api.log_info("%s %s" % [m["name"], m["args"].map(func(a): return a["name"])])
```

  `get_script_property_list()`, `get_script_signal_list()` and `get_script_constant_map()` do the same for the rest.
- Ask only scripts that are already loaded, which `ResourceLoader.has_cached(path)` tells. Loading another one runs its
  static code in the middle of a game. **[tested]**
- Before you call a function, check that it exists and takes as many values as you expect. The next update may change it.
- Names that start with `_` are the game's own business and change most often. Names with `test`, `lab` or `bench` belong
  to the makers' tests. The game closes off its own test options. Leave those closed.
- The game's log is `logs/godot.log` in its user data folder. It gives the version, how long loading took, the match
  settings, and now and then a `[perf]` line with the frame rate, the time physics takes, and how many men and vehicles
  there are. It also holds the player's Steam name, so ask before you share it.
- When the game is updated, check your names again before you look for a mistake in your own code.

## Rules that keep players safe

- Don't try to decrypt the game or anyone's mod, and don't put the game's files in yours.
- Leave `Defilade.exe`, `Defilade.pck` and the saves alone. Keep your settings with `api.register_setting`.
- Another mod's licence decides what you may take from it. Some forbid any change.
