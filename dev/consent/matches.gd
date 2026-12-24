extends SceneTree
# Plays whole matches from a lobby with several made-up PCs in one program and a clock of its own, so
# that an evening takes a second. What it tries is `main.gd` (what mods hear in a match) together
# with `consent.gd` (who agreed). Needs nothing from the game and no DefiladeSE:
#   godot --headless --path dev/consent --script matches.gd [-- part of a test's name]
#
# The made-up game does what Defilade does (read in v0.1.261): the map is built before anybody is
# connected. Who runs the battle may do it in the window or in a process of its own. After a match
# in the window, the joined players keep their connection while the lobby is open again.

const PARTS := "../../crates/dmm-core/lobby/"
const NET := "res://scripts/core/net.gd"
const LOBBY := "res://scripts/core/net_lobby.gd"
const MP_SPLIT := "res://scripts/core/mp_split.gd"
const SOLO_SPLIT := "res://scripts/core/solo_split.gd"
const STEP := 0.05

class Clock:
	static var now := 0.0
	static var frame := 0

class Line:                          # what lobby_line.gd is for one PC
	var steam: Dictionary            # {lobby, owner, host, phase, people: {id: name}, data: {id: {}}}
	var id := 0
	func lobby() -> int: return steam.lobby if steam.people.has(id) else 0
	func me() -> int: return id
	func owner() -> int: return steam.owner
	func host() -> int: return steam.host if steam.host != 0 else steam.owner
	func next_host() -> int: return steam.owner
	func phase() -> String: return steam.phase
	func people() -> Array: return steam.people.keys().map(func(p): return {"id": p, "name": steam.people[p]})
	func mark_of(who: int, key: String) -> String: return steam.data.get(who, {}).get(key, "") if steam.people.has(who) else ""
	func set_mark(key: String, value: String) -> void:
		if steam.people.has(id):
			steam.data.get_or_add(id, {})[key] = value

class Asking extends Node:           # what asking.gd is for main.gd
	var line
	var consent
	func set_mods(list: Array) -> void: consent.set_mods(list)

class Session:                       # the game's connection
	var clients := {}
	var stage := 0
	var bind_ip := ""
	var _address := ""
	var _peer = null

class Split:
	var active := false
	var child_pid := -1
	var nonce := ""

class Api:
	var folder := ""
	var said := []                   # [time, text] of what the player was told
	func resolve_path(file: String) -> String: return folder.path_join(file)
	func log_info(_text: String) -> void: pass
	func notify(text: String, _kind := "", _seconds := 0.0) -> void: said.append([Clock.now, text])

class Loader extends Node:           # what DefiladeSE is
	var online := false
	func is_online_mp() -> bool: return online

class Game:                          # one running program: a window or a battle
	var role := 0
	var session := Session.new()
	var split := Split.new()
	var child := false
	var owner_joining := false
	var api := Api.new()
	var loader := Loader.new()
	var main
	func value(path: String, name_of: String) -> Variant:
		match [path, name_of]:
			[NET, "role"]: return role
			[NET, "session"]: return session
			[LOBBY, "i"]: return lobby
			[MP_SPLIT, "i"], [SOLO_SPLIT, "i"]: return split
			[MP_SPLIT, "child"], [SOLO_SPLIT, "is_child"]: return child
			[MP_SPLIT, "owner_joining"]: return owner_joining
		return null
	var lobby := LobbyNumber.new()
	func online() -> bool:           # what DefiladeSE says
		return child or role != 0 or split.active or owner_joining
	# What a mod hears when it asks.
	func hears(id: String) -> bool:
		loader.online = online()
		return false if main.allows(id) else loader.online

class LobbyNumber:
	var lobby := 0

class PC:
	var id := 0
	var window: Game
	var battle: Game                 # the process of its own
	var consent
	var mods := []

var Main: GDScript
var Consent: GDScript
var steam := {}
var pcs := {}
var splits := false
var failed := 0
var done := 0
var only := ""
var folder := ""

func _init() -> void:
	seed(7)
	var here := ProjectSettings.globalize_path("res://").path_join(PARTS)
	Consent = _script(FileAccess.get_file_as_string(here + "consent.gd"))
	var text := FileAccess.get_file_as_string(here + "main.gd")
	for change in [["Time.get_ticks_msec()", "int(clock.ms())"], ["Engine.get_process_frames()", "int(clock.frame())"], ["Time.get_unix_time_from_system()", "float(clock.unix())"],
			["func _value(path: String, name_of: String) -> Variant:\n", "func _value(path: String, name_of: String) -> Variant:\n\tif game != null:\n\t\treturn game.value(path, name_of)\n"],
			["DisplayServer.get_name() != \"headless\"", "game != null and not game.child"], ["OS.get_temp_dir()", "str(clock.folder)"]]:
		if not change[0] in text:
			print("FAILED  main.gd has no %s any more" % change[0])
			quit(1)
			return
		text = text.replace(change[0], change[1])
	text += "\nvar game\nvar clock\nstatic var _c\n"
	text = text.replace("static func folder() -> String:\n", "static func folder() -> String:\n\tvar clock = _c\n")
	Main = _script(text)
	if failed > 0:
		quit(1)
		return
	folder = OS.get_temp_dir().path_join("dmm-matches-%d" % OS.get_process_id())
	DirAccess.make_dir_recursive_absolute(folder)
	Main._c = self
	for arg in OS.get_cmdline_user_args():
		only = arg
	for test in get_method_list():
		if test.name.begins_with("test_") and (only == "" or only in test.name):
			for split in [false, true]:
				splits = split
				call(test.name)
	stop()
	DirAccess.make_dir_recursive_absolute(folder.path_join("dmm-lobby"))
	for file in DirAccess.get_files_at(folder.path_join("dmm-lobby")):
		DirAccess.remove_absolute(folder.path_join("dmm-lobby").path_join(file))
	DirAccess.remove_absolute(folder.path_join("dmm-lobby"))
	for file in DirAccess.get_files_at(folder):
		DirAccess.remove_absolute(folder.path_join(file))
	DirAccess.remove_absolute(folder)
	print("All good, %d checks" % done if failed == 0 and done > 0 else "%d failed of %d" % [failed, done])
	quit(1 if failed > 0 or done == 0 else 0)

# The clock that main.gd gets.
func ms() -> int: return int(Clock.now * 1000)
func frame() -> int: return Clock.frame
func unix() -> float: return 1.7e9 + Clock.now

func _script(text: String) -> GDScript:
	var made := GDScript.new()
	made.source_code = text
	if made.reload() != OK:
		print("FAILED  a script doesn't compile")
		failed += 1
	return made

func ok(what: String, good: bool) -> void:
	done += 1
	if not good:
		failed += 1
		print("FAILED  %s (battle in %s)" % [what, "a process of its own" if splits else "the window"])
	elif only != "":
		print("ok      " + what)


# --- The made-up PCs -----------------------------------------------------------------------------

func mod(id: String, kind := "everyone", files := "a", asks := 1) -> Dictionary:
	return {"id": id, "name": id.capitalize(), "version": "1.0", "print": files.sha256_text().left(12), "kind": kind, "asks": asks, "page": 7, "hint": "", "reached": true}

func start(with: Dictionary) -> void:
	stop()
	steam = {"lobby": 77, "owner": with.keys()[0], "host": 0, "phase": "open", "people": {}, "data": {}}
	for id in with:
		come(id, with[id])

func stop() -> void:
	for id in pcs.keys():
		_end(pcs[id].window)
		_end(pcs[id].battle)
	pcs = {}

func _end(game: Game) -> void:
	if game != null:
		if is_instance_valid(game.main._asking):
			game.main._asking.free()
		game.main.free()
		game.loader.free()

func come(id: int, mods) -> void:
	steam.people[id] = "Player %d" % id
	if mods == null:
		return                       # without the companion
	var pc := PC.new()
	pc.id = id
	pc.mods = mods
	pc.consent = Consent.new()
	pc.consent.line = Line.new()
	pc.consent.line.steam = steam
	pc.consent.line.id = id
	pc.consent.set_mods(mods)
	pc.window = _game(pc, false)
	pc.window.lobby.lobby = steam.lobby
	pcs[id] = pc

func _game(pc: PC, child: bool) -> Game:
	var game := Game.new()
	game.child = child
	game.api.folder = folder
	game.main = Main.new()
	game.main.game = game
	game.main.clock = self
	game.main._api = game.api
	game.main._se = game.loader
	for m in pc.mods:
		game.main._mods[m.id] = m
	if not child:
		game.main._asking = Asking.new()
		game.main._asking.line = pc.consent.line
		game.main._asking.consent = pc.consent
	return game

# Out of the lobby at once. Whoever ran the battle ends it for all, as a crash does.
func go(id: int) -> void:
	steam.people.erase(id)
	steam.data.erase(id)
	if not pcs.has(id):
		_unlink(id)
		return
	var pc: PC = pcs[id]
	if pc.window.role == 1 or pc.battle != null:
		for other in pcs:
			if other != id:
				_leave_match(pcs[other])
	pcs.erase(id)
	_unlink(id)
	if steam.owner == id and not steam.people.is_empty():
		steam.owner = steam.people.keys()[0]
	_end(pc.window)
	_end(pc.battle)

func _unlink(id: int) -> void:
	for pc in pcs.values():
		for game in [pc.window, pc.battle]:
			if game != null:
				game.session.clients.erase(id)

func _leave_match(pc: PC) -> void:
	pc.window.role = 0

func run(seconds: float) -> void:
	for n in int(round(seconds / STEP)):
		tick()

func tick() -> void:
	Clock.now += STEP
	Clock.frame += 1
	for id in pcs:
		pcs[id].consent.tick(Clock.now)
	for id in pcs:
		for game in [pcs[id].window, pcs[id].battle]:
			if game != null:
				game.loader.online = game.online()
				game.main._process(STEP)

func all_agree(yes := true) -> void:
	run(1.5)
	for id in pcs:
		pcs[id].consent.answer(yes, pcs[id].consent.question)
	run(0.6)

func runner() -> PC:
	return pcs[steam.host]

# START in the lobby, up to where the map is up. `on_building` is called while the map is built.
func begin(host := 0, on_building := Callable()) -> void:
	steam.host = host if host != 0 else steam.owner
	steam.phase = "starting"
	for pc in pcs.values():
		pc.window.role = 0           # leftovers of the match before
		pc.window.session.clients.clear()
	var pc := runner()
	if splits:
		pc.window.split.nonce = "mp%d" % randi()
		pc.window.split.child_pid = 4321
		run(0.3)
		pc.battle = _game(pc, true)
		pc.battle.split.nonce = pc.window.split.nonce
	run(2.0)
	if on_building.is_valid():
		on_building.call()
	run(1.0)
	if splits:
		pc.battle.role = 1
		run(0.2)
		pc.window.split.active = true
		steam.phase = "ready"
		pc.window.owner_joining = true
		pc.window.role = 2
		pc.battle.session.clients[pc.id] = {}
	else:
		pc.window.role = 1
		steam.phase = "ready"

func battle_of(pc: PC) -> Game:
	return pc.battle if pc.battle != null else pc.window

func join(id: int) -> void:
	battle_of(runner()).session.clients[id] = {}
	if pcs.has(id):
		pcs[id].window.role = 2

func everybody_joins() -> void:
	for id in steam.people:
		if id != steam.host:
			join(id)
			run(0.3)
	steam.phase = "playing"
	run(1.0)

# The host goes back to the menu.
func over() -> void:
	var pc := runner()
	if pc.battle != null:
		_end(pc.battle)
		pc.battle = null
		pc.window.split.active = false
		pc.window.split.child_pid = -1
		pc.window.owner_joining = false
		for other in pcs.values():
			other.window.role = 0
	steam.phase = "open"             # In the window, everybody stays connected.
	run(0.6)

func match_of(host := 0) -> void:
	begin(host)
	everybody_joins()

# Everything that runs the match: the windows and the battle.
func on(id: String, who: int) -> bool:
	return not pcs[who].window.hears(id)

func on_in_battle(id: String) -> bool:
	return not battle_of(runner()).hears(id)

func told(who: int) -> Array:
	return pcs[who].window.api.said.map(func(s): return s[1])


# --- What it tries --------------------------------------------------------------------------------

func test_a_match() -> void:
	start({5: [mod("maps"), mod("rules", "host"), mod("looks", "visual")], 3: [mod("maps")]})
	all_agree()
	match_of()
	ok("everybody agreed: the same runs at both", on("maps", 5) and on("maps", 3) and on_in_battle("maps") and on_in_battle("rules") and on("looks", 5))
	over()
	ok("afterwards nothing is left of it", pcs.values().all(func(pc): return pc.window.main._state == "off" and pc.window.main._on.is_empty()))

func test_on_another_pc() -> void:
	start({5: [mod("maps")], 3: [mod("maps"), mod("rules", "host")]})
	all_agree()
	if splits:
		return                       # The game only does that for the lobby's owner.
	match_of(3)
	ok("the match runs on another player's PC", on("maps", 5) and on("maps", 3) and on_in_battle("rules"))

func test_from_the_start() -> void:
	start({5: [mod("maps"), mod("rules", "host")], 3: [mod("maps")]})
	all_agree()
	var heard := []
	begin(0, func(): heard.append(on_in_battle("maps") and on_in_battle("rules")))
	ok("mods that look while the map is built hear it, too", heard == [true])
	ok("and in the first frame of the match", on_in_battle("maps") and on("maps", 5))
	join(3)
	ok("and at whoever joins", on("maps", 3))
	for n in 20:
		tick()
		if not (on("maps", 5) and on("maps", 3) and on_in_battle("maps")):
			ok("without a gap", false)

func test_nobody_agreed() -> void:
	start({5: [mod("maps"), mod("rules", "host")], 3: [mod("maps")]})
	run(2)
	begin()
	everybody_joins()
	ok("no answer: off for all", not on("maps", 5) and not on("maps", 3) and not on_in_battle("rules"))
	run(25)
	ok("and still off", not on("maps", 5) and not on("maps", 3) and not on_in_battle("rules"))

func test_rematch() -> void:
	start({5: [mod("maps")], 3: [mod("maps")]})
	run(2)
	match_of()
	run(25)
	ok("the first without a yes is off", not on("maps", 3) and pcs[3].window.main._state == "bad")
	over()
	var before := told(3).size()
	run(30)
	ok("nobody is told anything about a match in the open lobby", told(3).size() == before and pcs[3].window.main._state == "off")
	all_agree()
	match_of()
	ok("the next one with a yes is on", on("maps", 5) and on("maps", 3) and on_in_battle("maps"))
	over()
	run(3)
	begin()
	everybody_joins()
	ok("and the third needs a new yes", not on("maps", 5) and not on("maps", 3))

func test_somebody_leaves() -> void:
	start({5: [mod("maps"), mod("more")], 3: [mod("maps"), mod("more")], 8: [mod("maps")]})
	all_agree()
	match_of()
	ok("what one doesn't have is off", on("maps", 5) and not on("more", 5) and not on("more", 3) and not on_in_battle("more"))
	go(8)
	run(3)
	ok("they leave: what ran goes on", on("maps", 5) and on("maps", 3) and on_in_battle("maps"))
	ok("and nothing comes on in the middle of a battle", not on("more", 5) and not on("more", 3) and not on_in_battle("more"))
	go(3)
	run(3)
	ok("the last one leaves: it still goes on for the host", on("maps", 5) and on_in_battle("maps") and not on_in_battle("more"))

func test_somebody_new() -> void:
	start({5: [mod("maps")], 3: [mod("maps")]})
	all_agree()
	match_of()
	come(8, [mod("maps")])
	run(0.4)
	ok("somebody new: off", not on("maps", 5) and not on("maps", 3) and not on_in_battle("maps"))
	run(3)
	ok("and everybody is told that it's a pause", told(5)[-1].contains("Player 8") and told(3)[-1].contains("Player 8"))
	go(8)
	run(3)
	ok("gone again: on again", on("maps", 5) and on("maps", 3) and on_in_battle("maps"))
	ok("which everybody is told, too", told(5)[-1].contains("on") and not told(5)[-1].contains("Player 8"))
	come(8, [mod("maps")])
	run(30)
	ok("they stay: off for the rest", pcs[5].window.main._state == "bad" and not on("maps", 3) and not on_in_battle("maps"))
	go(8)
	run(5)
	ok("also when they leave later", not on("maps", 5) and not on("maps", 3) and not on_in_battle("maps"))

func test_a_crash() -> void:
	start({5: [mod("maps")], 3: [mod("maps")], 8: [mod("maps")]})
	all_agree()
	match_of()
	go(3)
	run(5)
	ok("a crash: the others go on", on("maps", 5) and on("maps", 8) and on_in_battle("maps"))
	come(3, [mod("maps")])
	run(4)
	join(3)
	run(2)
	ok("back with the same files: on for all", on("maps", 5) and on("maps", 3) and on("maps", 8) and on_in_battle("maps"))
	go(3)
	run(2)
	come(3, [mod("maps", "everyone", "b")])
	run(1)
	join(3)
	run(30)
	ok("back with other files: off", not on("maps", 5) and not on("maps", 3) and not on_in_battle("maps"))

func test_back_after_the_match() -> void:
	start({5: [mod("maps")], 3: [mod("maps")]})
	all_agree()
	match_of()
	go(3)
	run(2)
	over()
	run(2)
	come(3, [mod("maps")])
	run(3)
	ok("whoever comes back after the match is asked like everybody", pcs[3].consent.asks_me() and pcs[3].consent.mine() == null)

func test_the_host_crashes() -> void:
	start({5: [mod("maps")], 3: [mod("maps")], 8: [mod("maps")]})
	all_agree()
	match_of()
	go(5)
	run(1)
	ok("the host is gone: nothing goes on", pcs.values().all(func(pc): return pc.window.main._state == "off"))
