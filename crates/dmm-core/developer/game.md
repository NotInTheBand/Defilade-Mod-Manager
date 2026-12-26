<!-- Written by Defilade Mod Management. Add your own notes to another file: this one is replaced when you ask for it again. -->
# How Defilade is put together

A guide for AI assistants and people who make mods for the Steam game Defilade. It is not official and doesn't come
from the game's makers. It describes the structure in our own words and names the scripts, variables and functions
that a mod is most likely to need. It holds none of the game's code.

**Checked against Defilade v0.1.261 (21 December 2026) and DefiladeSE 1.1.3, unless a line says otherwise.** The big
battles were measured with DefiladeSE 1.2.1. For v0.1.275 (25 December 2026) all names in this guide were looked up again
and are still there, and lines that name that version are new. The rest wasn't tried again there. The game is in early access and changes often. In another version, treat
every name here as a guess until you have seen it.

How sure each part is:

| Mark | Meaning |
| --- | --- |
| **[seen]** | Seen or measured in the running game |
| **[tested]** | Tried in the official Godot 4.7.1 release build with a made-up game, not in Defilade |
| **[code]** | Read in the game's own scripts for v0.1.261, after asking its developer, and told in our own words |
| **[mods]** | Read in the code of published mods or of DefiladeSE |
| **[names]** | The name exists in the game. What it does is worked out from the name, its arguments and its type |

A **[names]** line can be wrong about what something does. Try it before you build on it. A **[code]** line says how the
game works in that version, not that a mod has tried it.

## Find your way

**Read [The short version](#the-short-version) and [What goes wrong most](#what-goes-wrong-most) first, always.** Then go
to what you need:

| You want to | Read |
| --- | --- |
| Change a soldier's health, weapon, speed or ammunition | [Soldiers](#soldiers) |
| Change what soldiers decide, or give them orders | [Minds](#minds), [Squads](#squads) |
| Change how far they see, hear or shoot | [Seeing and hearing](#seeing-and-hearing), [Shooting and explosions](#shooting-and-explosions) |
| Change cover, routes or rescuing the wounded | [Cover and routes](#cover-and-routes), [Squads](#squads) |
| Change tanks, trucks or helicopters | [Vehicles](#vehicles) |
| Give money or men, or change limits and buildings | [Sides, armies and money](#sides-armies-and-money) |
| Make the computer play differently | [The computer's side](#the-computers-side) |
| Bring in new units | [Adding units](#adding-units) |
| Make a battle of your own, with things that happen in it | [Battles of your own](#battles-of-your-own) |
| Show messages, or read files and text from other people | [Text and speech](#text-and-speech), [Files and text from others](#files-and-text-from-others) |
| Change the ground or houses | [The world](#the-world) |
| Change trenches | [Trenches](#trenches) |
| Change smoke, flashes or sounds | [Effects and sound](#effects-and-sound) |
| Change panels, marks, keys or the camera | [Camera and panels](#camera-and-panels) |
| Change how soldiers look or move | [How soldiers are animated](#how-soldiers-are-animated) |
| Replace one of the game's functions | [Ways to change the game](#ways-to-change-the-game-safest-first), [Threads](#threads), [Saved battles](#saved-battles) |
| Make a mod faster, or measure it | [Big battles](#big-battles), [What things cost](#what-things-cost) |
| Know when your code runs | [How a battle runs](#how-a-battle-runs), [One step and one frame](#one-step-and-one-frame) |
| Know whether it works online | [Online games](#online-games), [A battle can run in a second process](#a-battle-can-run-in-a-second-process) |
| Tell players how your mod is limited | [What mod.json tells players](#what-modjson-tells-players) |
| Find a name that isn't here | [Where things are](#where-things-are), [Finding out more](#finding-out-more) |

Everything in order: [The short version](#the-short-version), [The engine](#the-engine),
[Where things are](#where-things-are), [The scene](#the-scene), [How a battle runs](#how-a-battle-runs),
[One step and one frame](#one-step-and-one-frame), [Bodies](#bodies), [Seeing and hearing](#seeing-and-hearing),
[Shooting and explosions](#shooting-and-explosions), [Soldiers](#soldiers),
[How soldiers are animated](#how-soldiers-are-animated), [Minds](#minds), [Squads](#squads), [Vehicles](#vehicles),
[Sides, armies and money](#sides-armies-and-money), [The computer's side](#the-computers-side),
[Adding units](#adding-units), [Battles of your own](#battles-of-your-own), [The world](#the-world), [Trenches](#trenches), [Cover and routes](#cover-and-routes),
[Effects and sound](#effects-and-sound), [Camera and panels](#camera-and-panels), [Text and speech](#text-and-speech),
[Files and text from others](#files-and-text-from-others), [Threads](#threads),
[Big battles](#big-battles), [A battle can run in a second process](#a-battle-can-run-in-a-second-process), [Online games](#online-games),
[What mod.json tells players](#what-modjson-tells-players),
[Ways to change the game, safest first](#ways-to-change-the-game-safest-first), [Saved battles](#saved-battles),
[What things cost](#what-things-cost), [What goes wrong most](#what-goes-wrong-most),
[Finding out more](#finding-out-more), [Rules that keep players safe](#rules-that-keep-players-safe).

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
  **[seen]** It follows the number of soldiers plus three times the vehicles, and drops to 30 already at 40. **[code]** So
  use `delta`, or `Engine.physics_ticks_per_second`, and don't count steps.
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
| `mission` | 23 | Missions |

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
   from a mod starts an offline skirmish with the settings in the menu. **[seen]** The menu is made anew each time it
   opens, and `game.tester_menu` holds it. To add a button, wait for it with DefiladeSE's `watch_nodes`. **[code]**
2. **Loading.** A skirmish usually takes 21 to 35 seconds and once took 111. Campaign maps took 16 to 42. It is spread
   over hundreds of frames: soldiers' models, then ground, water, towns, trees, cover, flags and last the generals.
   **[seen]** Mods run meanwhile, and much is still null.
3. **`match_started`.** DefiladeSE sends it when the world is built. The loading picture is still up for some seconds,
   and soldiers can still be missing. Wait for `soldier_spawned` rather than reading the list
   once.
4. **Fighting.** See [One step and one frame](#one-step-and-one-frame).
5. **`match_ended`.** DefiladeSE sends it when `match_over` turns true, or when the player leaves. **[mods]**

A skirmish ends for a side when it has lost its last base, or all its soldiers if it never had a base. `match_over`,
`winner` and `win_reason` hold the result, and `ui/match_end.gd` shows it. **[code]**

**Up to v0.1.261, a Defend battle can overwrite the one war that Defilade keeps.** v0.1.275 repairs that. **[code]** Only the campaign's own code writes that file, and
Skirmish and Sandbox don't use it. Defend does, with a file of its own, but goes back to the player's file a moment too
early when you leave. **[code]** We lost a saved war that way once, and haven't repeated it on purpose. So before you ask
someone to try a mod in Defend, tell them to copy their saves. Defilade Mod Management does that when it starts a modded
game.

The modes are in the enum `Mode` of `core/match_config.gd`: `SKIRMISH`, `CONQUEST`, `TRENCHES`, `OPERATION`, `RTS`,
`RANGE`, `SIEGE`, `SANDBOX`, `STUDIO`, `SURVIVAL`, `CAMPAIGN`, `ROYALE` and `HUNT`. The skirmish from the menu is `RTS`:
its log said so, with five flags and 150 tickets a side. **[seen]**

## One step and one frame

A **step** is Godot's physics step, `_physics_process`. A **frame** is one picture, `_process`. In a big battle one frame
often has two steps. **[code]** unless marked.

In each step, in this order:

1. The game object: its clock, the danger map, sorting the living into a grid, melee, surrender, fires, mines, the mode.
2. The soldiers. In big battles most of them are worked out on several threads at once, first the body and then the mind.
   What touches others, such as a shot, a sound or a request, is only noted there.
3. Each soldier's own turn, on the main thread. What was noted is carried out now, one soldier after the other. Soldiers who
   aren't allowed on the threads do their whole step here.
4. Squads, 8 times a second each and not all in the same step.

In each frame:

1. Looking and thinking, from a queue (see [Minds](#minds)). It runs once a frame, so a low frame rate also means less
   thinking.
2. Poses of the soldiers on screen.
3. Effects, camera, craters, plants, the far view, panels.

So in a mod's `_process` you see soldiers after their step and before or after their pose, depending on your
`process_priority`.

## Bodies

- Soldiers and vehicles are bodies with one collision shape each. The map is thousands of separate solid blocks, about
  6,500 in our small battle, and the ground is one body of over 900 pieces. **[seen]**
- `units/soldier.gd` names its physics layers: `LAYER_WORLD`, `LAYER_SOLDIER` and `LAYER_ROOF`. A soldier's `BODY_MASK`
  is world and roofs, so soldiers don't bump into each other. **[names]** A script keeps them apart. **[code]**
- **Vehicles are on the same layer as walls**, so they block sight too. **[code]**
- Walls can change without being replaced: a blast makes one shorter, a door is switched off, a piece of trench gets
  another shape. **[code]** So a new or removed node isn't the only sign that the world changed.
- A body you move reaches the physics only after the step. Until then a ray meets it where it was, unless you call
  `force_update_transform()`. **[tested]**
- When one shape of a body is removed or swapped, rays can miss the whole body until the next step. **[tested]**
- The dead stay in `game.soldiers` for 18 seconds and are then retired. **[code]**

## Seeing and hearing

- By default a soldier sees 46 m and hears 64 m (`SIGHT_RANGE` and `HEAR_RANGE` in `ai/soldier_brain.gd`), changed by the
  class. They see a little over 100 degrees to each side, notice anyone within 5 m, and remember an enemy for about
  9 seconds. **[names]**
- A look takes the enemies already known first and then a few others in turn, not everyone in range. For each it asks about
  smoke, then sends a ray to the chest, and if that is blocked one to the eyes. **[code]**
- Where soldiers look from, and where their chest is, comes from their place, stance and lean, not from the drawn
  body. **[code]**
- Smoke isn't a solid thing, so a ray goes through it. Ask `game.smoke_blocks(a, b)` as well. A smoke cloud grows and ages in
  its frame callback, and sight depends on it, so never slow that down. **[code]**
- A soldier who hears an enemy without seeing them guesses the place, less exactly from farther away. Sounds from about the
  same place within a sixth of a second count once, except very loud ones. **[code]**
- What the player sees through the fog of war is worked out apart from what soldiers see. **[names]**

## Shooting and explosions

- A bullet is a straight line checked at the moment of firing, and the tracer is only a picture. A shot also scares soldiers
  close to its line, and everyone in earshot works out its sound. **[code]** Rockets, shells, grenades and bombs are objects
  that fly. **[names]**
- An explosion does many jobs: effects and sound, a crater, damage to everything near, and then new cover and routes around
  what broke. From 80 soldiers on, that last part waits for the next frame and all blasts of one frame share it. With fewer
  it happens at once. **[code]** So the same blast can behave differently in a small test and a big battle.
- Cast your own rays in `_physics_process`, not from threads. Four threads asking at once got a few wrong answers from
  Godot's older physics engine, and none from Jolt, which the game uses. **[tested]** Rays from threads haven't been
  checked well enough in the game itself.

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

## How soldiers are animated

- Each soldier has an animation tree and a skeleton of 22 bones. The game steps both by hand. **[seen]** So settings that tell
  Godot when to play them do nothing. On top of the clips, `units/soldier_pose.gd` bends the skeleton for aiming, cover and
  wounds. **[names]**
- Soldiers off the screen aren't animated at all, and the dead are frozen after 2.5 seconds. **[code]** So don't read a bone to
  learn where somebody is or aims.
- Godot hands the finished skeletons on after all `_process` callbacks. A bone you read before that is from before the
  bending. **[tested]**
- The pose matters to the battle in a few places: where a grenade leaves the hand, how fast a limping soldier walks, how
  someone falls, and where the wounded are held. The crouch clips in trenches (`units/crouch_body.gd`) also limit walking
  speed and can hold fire. **[code]** So changing those animations changes the battle.
- The drawn muzzle is used for the tracer and for the sound of a shot, not for the shot itself. **[code]**

## Minds

`ai/soldier_brain.gd` is a node named `Brain` under each soldier. **[seen]**

- `state` is what they are doing, from the enum `State`: `ADVANCE`, `MOVE_TO_COVER`, `IN_COVER`, `PEEK`, `REPOSITION`,
  `RESCUE_GO`, `DOWNED`, `DEAD`, `RESUPPLY`, `WITHDRAW`, `DIG`, `REPAIR`, `PRONE` and more. **[seen]**
- `body`, `squad`, `map` and `game` lead to the rest.
- `take_order(at, slot, radius, direct, kind)`, `attack(who)`, `hold_here()`, `clear_order(...)`, `set_stance(...)` give
  orders to one soldier. **[names]**
- `status_word()` and `state_name()` give text for a panel. **[names]**

**Thinking is rationed.** From about 80 soldiers on, `core/combat_scheduler.gd` keeps queues for looking, thinking and finding
ways. It serves them once a frame until its time is used up, a few milliseconds, and then up to 10 who waited too long.
**[code]** With few soldiers each looks around up to 11 times a second and thinks 6.5 times. In big battles it is meant to be 6
and 3, and half of that for idle ones. **[names]** What follows:

- The limit is in real time, so a slow computer, or a slow mod, makes soldiers think later. The same battle can go
  differently twice. Compare two games without your mod before you blame it for a difference.
- A target or position you set directly can be replaced at the next thought. Give an order instead.
- In battles with 300 soldiers or more the queues were never empty, and the longest waits were 4 to 8 seconds. **[seen]** So
  a late reaction there is normal and no sign of a broken mod.
- Quiet soldiers far from any enemy think less often, and wake up when an enemy, a shot or a blast comes near. **[names]**

## Squads

`ai/squad.gd` is a plain node directly under `Main`. **[seen]**

- `members` and `leader` are **minds**. Use `member.body` for the soldier, and check both with `is_instance_valid`.
- `alive()` gives those who still fight, `centre()` where they are. **[names]**
- 8 times a second a squad passes on messages, forgets old enemies, hands out roles, looks after its wounded, plans and
  gives orders. **[code]** It can know many enemies: 71 on average with 200 soldiers a side. **[seen]** So don't do much for
  each of them.
- **Rescue:** for each wounded soldier nobody is fetching, the squad finds the calmest enemy who can see them. It sends help
  only if that enemy is pinned down enough, and may ask for smoke first. **[code]**
- A squad gets its name, team and game just before it enters the scene, and its soldiers after that. **[code]** In
  `node_added` it is still empty.
- `team`, `player` (belongs to the player), `objective`, `callsign`, `formation`, `hulls` (their vehicles). **[seen]**
- `cmd` is the current order, from the enum `Cmd`: `NONE`, `MOVE`, `HOLD`, `SUPPRESS`, `FLANK_L`, `FLANK_R`, `ASSAULT`,
  `CAPTURE`, `WITHDRAW`. **[seen]**
- Give orders with `order_move(at, face)` instead of setting `objective`. **[names]**

## Vehicles

`vehicles/vehicle.gd` is a `CharacterBody3D` too, and aircraft are vehicles with their `heli` set. **Wrecks stay in
`game.vehicles`** and serve as cover, so check `dead`. **[code]**

- `kind` comes from the enum `Kind`: `TANK`, `APC`, `TRUCK`, `TECHNICAL`, `ARTILLERY`, `HIND`, `LEOPARD`, `BMP`, `BRADLEY`,
  `T90`, `APACHE`, `BLACKHAWK`, `STRYKER`, `EXCAVATOR` and about twenty more. **[seen]** `is_tank()`, `is_apc()`,
  `is_transport()` and the like sort them. **[names]**
- `hp`, `dead`, `team`, `force`, `player`, and `crew` (`vehicles/vehicle_crew.gd`). **[seen]** The top `hp` differs for each
  kind, so remember what a vehicle started with instead of assuming 100.
- `take_fire(amount, from)` where `from` is a **place**. A soldier's `take_damage` wants the attacker. **[names]**
- `order_to(at)`, `attack(vehicle)`, `stop()` and `has_orders()`. **[code]** `order_along(points)` and `cancel_orders()`.
  **[names]** An order only asks for a route. Two vehicles a frame get theirs, so one doesn't start at once. **[code]**
- Signal `knocked_out(who)`.
- `crew`, `tactics`, `bay` (passengers), `launcher`, `hull_ammo`, `hatch` and `heli` are objects of their own, and null where
  a vehicle has no such part. **[code]**
- Without a living driver it can't drive, and without a gunner it can't shoot. **[code]** `crew.can_drive()` and
  `crew.can_shoot()` tell. **[names]** Every 1.5 seconds an empty seat is filled if it can be. **[code]**
- A parked vehicle off the screen with no enemy near is worked out only in every third step, with a larger `delta`. **[code]**
- A tank looks for enemy vehicles every 0.6 seconds and prefers them to soldiers. It takes the first good target it can see
  without endangering friends. **[code]**
- Vehicles have a grid of their own for routes, with room for the hull. Long ways prefer roads if that is quicker. A blocked
  route is noticed within about a second and searched again. **[code]**

| For | Look in `vehicles/` |
| --- | --- |
| Sizes, speeds and other values of each kind | `vehicle.gd` |
| Accelerating, steering, sliding | `hull_motion.gd` |
| Seats and crews, soldiers getting in and out | `vehicle_crew.gd`, `troop_bay.gd` |
| What a tank decides by itself, when it may fire | `armour_tactics.gd`, `hull_gunnery.gd` |
| Guns of lighter vehicles, ammunition | `apc_guns.gd`, `bmp3_guns.gd`, `hull_ammo.gd` |
| Roads and taking turns on bridges | `road_net.gd`, `bridge_traffic.gd` |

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
- `supply` works 4 times a second: bases, purchases, capturing, towns, manpower, then trucks. **[code]**
- A base earns only while it is connected. A truck drives there from the edge of the map, unloads and drives back. It is an
  ordinary vehicle that can be shot, and bases far away earn less. **[code]**
- Limits on army size are in `logistics/men_cap.gd`, `army_cap.gd` and `front_cap.gd`, as static functions. **[names]**

## The computer's side

- `rts_commander` plays the general in a skirmish. `general(team)` gives its character: how much it keeps back, when it
  expands, what it builds. **[names]** The log names the one that was dealt. **[seen]**
- It thinks in rounds, every 0.5 to 30 seconds depending on the general, and spreads one round over several frames. So what
  you change shows in its orders only later, and not all at once. **[code]**
- It knows what its side has seen and forgets old contacts, unless its settings let it see everything. **[code]**
- One object serves all sides. Most of its functions take the team first. **[code]**
- Its parts, in `logistics`: character and choices in `rts_brain.gd`, what it knows in `rts_picture.gd`, purchases in
  `rts_economy.gd`, tanks in `rts_armour.gd`. **[code]** The other `rts_*.gd` files are for one matter each, such as scouting
  or artillery.
- Other modes have other generals: `ai/field_general.gd`, `ai/front_general.gd`, `ai/defend_general.gd`,
  `logistics/frontal_general.gd`.
- The campaign has a general of its own, in `campaign_mind_*.gd`. A change to one doesn't reach the other.
- The general plays with the same money and limits as a player, through `supply`. **[names]**

## Adding units

The game object has functions for it: `spawn_squad_card(team, at, tool, rally)`, `spawn_rts_infantry(team, at, kind)`,
`spawn_rts_vehicle(team, at, want, factory)` and `spawn_helicopter(team, at, facing, kind)`. **[names]** Published mods call
`spawn_squad_card`, `spawn_rts_infantry` and `spawn_helicopter`. **[mods]** `tool` is from the enum `Tool` in `ui/command.gd`.

Use these and never `Soldier.new()`: a soldier needs a mind, a squad, a class, a model and a place in the lists. Get the
height with `supply.ground_y(at)`, and stay clear of solid ground with `map.is_solid_world(at)`. **[names]**

## Battles of your own

For a mod that sets up a battle and lets things happen in it. All **[code]**, and none of it tried in the game yet.

- **Which mode.** Sandbox never ends by itself and has no money, bases or fog of war. A skirmish has all of them, and ends as
  described in [How a battle runs](#how-a-battle-runs).
- **An example to follow** is the tutorial, `modes/first_battle.gd`. It is a skirmish with steps, messages and an attack that
  comes when it is wanted.
- **Placing.** `spawn_rts_infantry` can put a new soldier into a nearby squad that is short of men, and can change its kind.
  For exact squads and vehicles look at `modes/sandbox_hand.gd`, which also takes them away again cleanly.
- **Keeping units away from the computer.** The skirmish general leaves out squads with the meta `stage_hold`, and vehicles
  whose `player` is true. `ai/field_general.gd` leaves out what is in its `in_hand`. That is how the sandbox lets a player take
  over a unit and give it back (`modes/sandbox_orders.gd`).
- **A general for a few units.** `setup_group(...)` in `ai/field_general.gd` makes one for the soldiers and vehicles you name.
  You have to run its steps yourself. It puts the soldiers into new squads, so remember soldiers and not squads.
- **Orders.** Give them to a squad, a mind or a vehicle. What you set on a soldier directly is undone at the next thought.
- **Single units.** `modes/sandbox_test.gd` can switch off a unit's mind, protect it, heal it and repair it.
- **Noticing what happens.** There are signals for deaths, wounds, shots, wrecks, purchases, bases, towns, deliveries and trench
  work. We found none for squads, fog of war or buildings. So look a few times a second whether someone is in an area, is
  seen, or has lost half a squad.
- **Several players.** Follow `modes/sandbox_net.gd`: a player's game asks for something by name, and the host checks it and
  does it. Read [Online games](#online-games) first.

## The world

- `arena.boxes` lists every solid block: walls, houses, rocks. Our small map had about 10,000, and cover and routes are
  built from them. **[seen]**
- Damage the world with `arena.damage_sphere(...)` or `game.apply_blast(...)`, never by removing nodes. Collision, cover,
  routes and drawing are separate and have to change together. **[names]**
- `game.enemies_near(team, at, radius)` and `game.near(at, radius)` find soldiers through a grid the game keeps. **[names]**
  Use them instead of going through all soldiers for each soldier: with 300 soldiers that took 14 ms in our stand-in, and
  1.3 ms with a grid. **[tested]**
- Trees, grass and many props are drawn in batches (`MultiMeshInstance3D`). There is no node for one tree. **[seen]**
- **Some work waits.** The game gives about 8 ms a frame to what can be done later. After digging, the soldiers' routes are
  right at once, but cover, vehicles' routes and marks still show the old trench for some frames. **[code]** So don't check
  the result in the same frame.
- A panel house is made of pieces. Each storey carries a share of the walls, and when too few are left it falls and can take
  storeys below with it. **[code]**

## Trenches

- `world/trench.gd` holds the plan, with wire, mines and posts. `world/trench_runs.gd` holds the shape, which decides where the
  ground is, what is drawn and where a soldier can stand. **[code]**
- **After any cut, all places to stand in trenches on the map are made anew.** So keep a position and never a place. A soldier
  gets the nearest new place within 45 cm, and otherwise looks for cover again. **[code]**
- Places in trenches lie lower than 0.5 m below ground, and several functions tell them from other cover by just that.
  **[code]**
- Shell hits add up along each stretch of about 3.6 m. It is battered first and caves in later, after a pause in the
  shelling. Timber holds longer. **[code]**

| For | Look in |
| --- | --- |
| Walls and boxes, craters, broken ground | `world/arena.gd`, `world/crater_field.gd`, `world/destruction.gd` |
| Panel houses, frames of other houses, their rubble | `world/panel_damage.gd`, `world/building_frame.gd`, `world/house_rubble.gd` |
| Trees and plants, lamps and street things | `world/terrain_props.gd`, `world/city_props.gd` |
| Trenches under fire, filled barriers | `world/trench_damage.gd`, `world/hesco_line.gd` |
| Digging by vehicles and by soldiers | `vehicles/digger_work.gd`, `ai/dig_party.gd` |
| Finding cover, one place, routes | `ai/cover_system.gd`, `ai/cover_point.gd`, `ai/tactical_map.gd` |

## Cover and routes

- `cover.points` had 18,000 places on that small map. **[seen]** Each is for one soldier. Those near broken walls or new
  trenches are made again, so a place you remember may be gone. **[code]**
- `cover.near(at, radius, team)` gives everything in the 8 m squares around, also places farther away than you asked. Check the
  distance yourself. **[code]**
- Choosing isn't only reading: places at trees turn towards the enemy of whoever is choosing. And a place is taken by a
  separate function, so don't choose for several soldiers at once. **[code]**
- The order of places decides between two that are equally good, so adding or sorting places changes the battle. **[code]**
- A choice compares every near place with every enemy the squad knows, so it costs most in towns and trenches. **[code]** In a
  made-up town with the game's functions one choice took 2 to 6 ms. **[tested]**
- `map.find_path(from, to)` and `map.find_vehicle_path(from, to)` are costly searches. The game limits how much time it
  gives them, so don't call them for many units in one frame. **[names]**
- `map.sight_clear(a, b)` and `map.walk_clear(a, b)` answer simple questions. **[names]**
- Routes avoid danger: places near known enemies and under fire cost more. Vehicles have a coarser network of their own and
  prefer roads. Broken walls, new trenches and wrecks change all of it, so don't keep a copy. **[names]**

## Effects and sound

- Effects come from pools of a fixed size that are made in advance: 96 tracers, for example, or 12 moving lights. When a pool
  is full, the oldest is used again. **[code]** Do the same in your mod instead of making a node for each shot.
- Sound has 64 voices, 80 more for guns and 4 for shouts. When all are busy, something isn't heard. **[code]**
- **Smoke screens aren't only an effect.** Soldiers can't see through them, so changing them changes the battle. **[code]**
- Close to the ground every object is its own. Further out, plants, boxes, roofs, soldiers and vehicles are swapped for simpler
  or shared ones, and at last for a picture of the ground. Some are then hidden by their layers and not by `visible`. **[code]**

| For | Look in |
| --- | --- |
| Smoke puffs and dust, bullet impacts, ricochets | `fx/puff_batch.gd`, `fx/impact_fx.gd`, `fx/ricochet_fx.gd` |
| Muzzle flashes, flashes of light | `fx/muzzle_fx.gd`, `fx/light_pool.gd` |
| Sounds and gunfire, shouts, vehicles' engines | `fx/audio.gd`, `fx/battle_shouts.gd`, `fx/vehicle_sound.gd` |
| What changes when you zoom out | `core/zoom_lod.gd`, `core/one_world_far.gd` |

## Camera and panels

- **Setting a value isn't always enough.** Setting `game.cam_pitch` changed the number and not the picture. **[seen]** Use
  `set_cam_pitch(degrees)`. Look for a `set_...` function before you write to a variable.
- `camera_position()`, `camera_zoom()`, `follow_camera(target)` and `stop_follow_camera()` are there too. **[names]**
- The game builds many panels again whenever something changes, and sets texts and sizes every frame. A change made once
  disappears. Published interface mods apply theirs again each time, or run after the game with a high
  `process_priority`. **[mods]**
- Put your own panels in a `CanvasLayer` of your own instead of inside the game's.
- `ui/command.gd` holds what the player has selected and works out what the mouse points at. Ask it instead of searching
  yourself. **[code]**
- Marks over squads (`ui/unit_marks.gd`) look for new units 5 times a second and follow them in between. A mark sits at the
  middle of its soldiers, without the stragglers. **[code]**
- For a mark of your own, read the soldier's place in `_process` with a higher `process_priority` than the game's, or it
  lags one frame behind. **[code]**
- Speech bubbles and shouts are made together (`ui/speech_bubbles.gd`), so switching off the bubbles also silences the
  soldiers. **[code]**
- The radar is `ui/rts_radar.gd`, the panels are `ui/hud.gd`, `ui/squad_bar.gd` and `ui/unit_roster.gd`, and fog of war is
  `ui/fog_of_war.gd`.
- Keys the game uses: F3, F4, F8 and F11, and F10 since v0.1.275. F9 is DefiladeSE's menu and F12 is Steam's. Players can change the
  game's keys. **[seen]**

## Text and speech

All **[code]**, and not tried in the game yet.

- `ui/hq_caption.gd` types a subtitle: `say(text, seconds, alarm)`. `alarm` gives it a red mark.
- `fx/radio_rig.gd` plays sounds as a radio call. `transmit(...)` takes one dictionary with the sounds in `lines`, and returns
  how many seconds the call takes.
- In the campaign, `say(side, text, at)` of `logistics/campaign_war.gd` shows a line written as "Name: words" with its speaker.
- In the campaign, each soldier of a unit can bring a `record` with name, rank and experience into the battle.
- For a menu page in the game's look, see `ui/menu_style.gd`.

## Files and text from others

A name, a chat line, a shared scenario or a downloaded file can come from anyone. Two of Godot's comforts turn it into code
that runs on the player's computer:

- **Never show such text in a `RichTextLabel` with `bbcode_enabled`.** An `[img]` tag in it can make Godot load a resource
  file, and a script inside that file runs at once. **[tested]** Use a `Label`. If you need colours or bold, leave
  `bbcode_enabled` off and build the text with `push_bold()` and `add_text()`.
- **Never use `load()` on a `.tres`, `.tscn` or `.res` from someone else**, for the same reason. Share JSON or plain text
  instead, and read pictures and sounds from their bytes, for example with `Image.load_png_from_buffer`.
- Check everything you read: is the key there, is it the right type, is the number within limits?
- `JSON.parse_string` turns every number into a decimal one. **[tested]** Use `int(...)` before you use it as an index or
  compare it with an enum.

## Threads

- `core/tick_crew.gd` runs soldiers' steps and `units/pose_crew.gd` their poses on several threads in big battles. **[code]**
  `core/hull_crew.gd` does so for vehicles, from 12 on. **[names]**
- Soldiers stay on the main thread while they are down, dead, riding, in melee, throwing, firing a rocket, climbing,
  carrying, helping, on a mounted gun or surrendering. **[code]** So the same function can run on a thread now and on the
  main thread a moment later.
- **DefiladeSE's events and your `_process` run on the main thread.** Reading and setting simple values from there is what
  all published mods do.
- Don't call `randf`, `randi`, `shuffle` or `pick_random` in code that runs in a battle. They all draw from one shared
  generator. Make a `RandomNumberGenerator` of your own.
- A function of yours that **replaces** one in `soldier.gd` or `soldier_brain.gd` may be called from several threads at
  once. It must not touch anything shared: no counters, lists, nodes or logging. In such code write the types down, and use
  `maxf` instead of `max`: untyped access, `dictionary["name"]` and `max` got five times slower on four threads in the
  official Godot. **[tested]**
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
- Explosions, broken houses and digging cost nothing until they happen, and then come in bursts. To test a mod, use a battle
  with artillery and trenches too, and look at the worst moments and not only at the average. **[code]**
- The biggest parts were animation, the decisions of squads (above all rescuing the wounded), and moving soldiers.
- The nodes of dead soldiers stay in the scene, so count the living.

To measure your own mod:

- The game's Performance page, under Single Player, starts battles of a fixed size from `modes/bench_battles.gd`. They are
  better for comparing than a normal battle, but two runs of the same one differed by 40 %. So switch your mod's work on
  and off several times within one battle.
- 14 seconds after that page opens, the game starts a check of the computer that changes the zoom and graphics and
  pauses now and then. What you measure during it says nothing about your mod.
- Godot's `Performance.TIME_PROCESS` and `TIME_PHYSICS_PROCESS` give the worst moment of the last second and not the average.
  The milliseconds in the log's `[perf]` line seem to do so too. Compare frames a second, or take
  `Time.get_ticks_usec()` yourself.
- `api.is_in_match()` is already true while a battle loads. Wait until `game.sim_time` moves before you measure.

## A battle can run in a second process

- **Without mods**, a battle for one player normally runs in a second `Defilade.exe`, while the first one is the window
  that draws it. They talk over a local connection. **[seen]** The script is `core/solo_split.gd`. Only the `RTS` mode does this,
  and not on Mac. Since v0.1.275 Frontlines and Defend do it too, and with little free memory none of them does. **[code]**
- **Since v0.1.275 the second copy can start before the battle**, as soon as the player opens a page to set one up. It has
  loaded the mods and their settings by then. **[code]** Defilade Mod Management has the game start a new one when they
  change after that. A file that your mod writes for the battle can come too late, so read it when the battle begins.
- **DefiladeSE turns this off** by default (`single_process_sp`), so with mods the battle normally runs in the game you
  see. **[seen]** If a player turns it back on, a change made from a key or a menu reaches only the copy that draws, and
  the battle overwrites it. **[mods]** `api.is_solo_split_active()` tells whether it is in use, and the static `is_child`
  in `core/solo_split.gd` which copy you are in. In one short try with 400 soldiers the picture was
  smoother and the battle no faster. **[seen]** Both copies share DefiladeSE's settings and log.
- **DefiladeSE 1.3.0 changes this.** It worked both ways in battles for one player. **[seen]** The rest is read in its
  scripts, unless it says otherwise. **[mods]** Solo battles run in two processes if every mod that is on has
  `"battle_process": "works"` in its `mod.json`. One mod without that line keeps them in one, and a message names it.
  Players can also choose one or two themselves.
  - Add the line only after you have tried the mod in a battle both ways. Without it, nothing breaks.
  - A changed setting reaches the battle's copy by itself, at once. **[seen]** For a key or a button, register the change in both copies with
    `api.register_battle_action(action, callback)` and call it with `api.in_battle(action, values)`. `values` can hold only
    plain values. `api.where()` tells which copy you are in.
  - In one process, `api.in_battle` calls the same function right there. In an online game it does nothing and gives false.
  - Older versions don't have these functions, so ask `api.has_method("in_battle")` first.
  - The battle's copy writes its own log, `defiladese_battle.log`.
  - Switching a mod off in the F9 menu doesn't reach a battle that is running in its own copy. **[seen]** Neither does
    **Reload Mods**. Both count there from the next battle on.
- **The window's units are copies.** They glide between the states the battle sends, up to 20 a second, so they lag slightly.
  Their minds are placeholders. **[code]**
- Works in both: looks, panels, sounds, and rules you set the same way at every start. Doesn't work: changing the battle from a
  key or a menu, or adding units, because that happens only in the window. **[code]**
- Values such as class, speed and accuracy aren't sent, and the map must be the same in both. So change them in both copies
  or in neither, and don't use chance for it. **[code]**
- **Online**, the host's battle runs in the same kind of windowless copy (`core/mp_split.gd`). **[code]** DefiladeSE loads mods
  in the second copy too, which we saw in a battle for one player. **[seen]** So don't assume a window, a camera or a player:
  `DisplayServer.get_name() == "headless"` tells.

Which copy am I in? `is_child` and `joined()` belong to `core/solo_split.gd`, and `role` to `core/net.gd`. All three are
static. **[code]**

| | `is_child` | `joined()` | `role` |
| --- | --- | --- | --- |
| Everything in one process | no | no | off |
| One player, the window | no | yes | client |
| One player, the battle | yes | no | host |
| Online, the host's battle | yes | no | host |
| Online, someone who joined | no | no | client |

So `role` alone doesn't say whether a game is online.

## Online games

- One computer runs the battle and the others receive the results. Soldiers and vehicles on the others are puppets
  (`net_puppet`), and what you set on them is overwritten. **[names]**
- The host sends each kind of thing with a script of its own (`core/net_*.gd`). A mod can't add to that, so what only one
  player has is either invisible to the others or makes the games differ. **[names]**
- Ask `api.is_online_mp()` before you change anything, **each time** and not just once at the start, because someone can
  join later. A mod for looks or panels can stay on. A mod that changes the battle should do nothing.
- To be sure, ask the game as well: if `role` isn't off, and `is_child` and `joined()` are both no, treat the game as
  online. The table in [A battle can run in a second process](#a-battle-can-run-in-a-second-process) shows why.

## What mod.json tells players

Two optional lines in `mod.json` say how a mod is limited. Defilade Mod Management shows them as tags beside the mod's name.
Without them it says that nobody knows, so write them once you have tried it, and leave a line out if you haven't.

| Line | Value | When it is true |
| --- | --- | --- |
| `"battle_process"` | `"works"` | You tried the mod in a solo battle with one process and with two |
| | `"one"` | It needs the battle and the window in one process |
| `"lobby_mods"` | `"visual"` | It only changes the picture on the PC that has it, and gives no advantage |
| | `"host"` | In an online match, only the host needs it |
| | `"everyone"` | In an online match, it works only if every player has the same version |
| | `"never"` | It has to stay out of online matches |

- `battle_process` is read by DefiladeSE 1.3.0 and newer. One mod that is on without `"works"` keeps all solo battles in one
  process, unless the player decides otherwise in the F9 menu. **[mods]** That is a limit and no fault.
- `lobby_mods` is read by the manager only. It switches nothing on or off, so keep asking `api.is_online_mp()`.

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
   - Units with your script can go missing from saves. See [Saved battles](#saved-battles). **[code]**
   - A function that waits at an `await` never finishes. **[tested]**
   - If nothing else works, do it on a new object from `node_added`, before the game sets it up. Call `super` and never
     rewrite a function whose code you can't see. Only functions the game's script has itself can be replaced, not its calls
     to Godot, such as `move_and_slide`. **[tested]**

What doesn't work **[tested]**: replacing a static function, making the game's own `X.new()` build your class, and giving
a game script new source with `reload`. That last one reports success, keeps the old code and resets the script's static
variables.

## Saved battles

Players can save in the middle of a battle. A mod can spoil that without any warning. **[code]** unless marked, and no real
save has been tried.

- The game writes down units by the path of their script, and only paths under `res://scripts/` count. **A soldier or squad
  that carries your script can be missing after loading**, or come back without its values.
- One way around it: give your script the path of the game's own with `set_path_cache(path)`, and check `resource_path`
  afterwards. Add only `static var`s to it, because every other variable goes into the save. **[tested]**
- Values you changed on a unit are saved with it. If your mod multiplies a value at the start of each battle, a loaded battle
  gets it twice. Mark what you changed, or set the value instead of multiplying it.
- Saving works in skirmish, Sandbox, Frontlines and Defend, but not in the tutorial, missions, replays or online games.
- Metadata you put on a unit is saved with it, unless its name starts with `__` or `_edit_`.
- True or false switches named `on` or `enabled`, or ending in `_on` or `_enabled`, are never saved. Other static variables of
  the game can be, and come back when the battle is loaded.
- If your mod replaces scripts, save and load a battle, with the mod and without it, before you publish it.

## What things cost

On a fast computer, in the real game with 400 soldiers. **[seen]**, one run:

| Question | Time |
| --- | --- |
| A ray | 1 to 2 µs |
| `game.smoke_blocks(a, b)`, with 100 clouds | 4 to 5 µs |
| `game.near(at, radius)` | 2 µs at 4 m, 4 µs at 12 m, 37 µs at 46 m |
| Whether a body can move somewhere | 3 to 8 µs |

An empty callback, a call or a new node costs about 1 µs or less. **[tested]** None of these is worth saving by itself. What
hurts is doing them for every pair of soldiers, or for all soldiers in one frame.

## What goes wrong most

- **Treating squad members as soldiers.** `squad.members[0].hp` gives nothing. It is `squad.members[0].body.hp`.
- **Keeping a unit too long.** Soldiers and vehicles are freed. Check `is_instance_valid(it)` each time. Check it before
  `it is Node` or any other class: with something freed, `is` silently ends your function. **[tested]**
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
- **A mod that does nothing at all.** DefiladeSE doesn't complain when a mod's folder has no `main.gd`. It does refuse a mod
  whose `depends` isn't loaded. **[mods]** (1.2.1)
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
- If you can't run anything yourself, ask the person you help to use **Look up names** in the developer mode of Defilade Mod
  Management. It lists the names in their own copy of the game, and what the last update changed.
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

- Don't put the game's files or code in your mod, and don't decrypt anyone's mod. The developer was asked before the
  **[code]** lines here were written. That okay was for us, so ask for your own if you want to read the scripts.
- Leave `Defilade.exe`, `Defilade.pck` and the saves alone. Keep your settings with `api.register_setting`.
- Never let text or files from other people become code. See [Files and text from others](#files-and-text-from-others).
- Another mod's licence decides what you may take from it. Some forbid any change.
