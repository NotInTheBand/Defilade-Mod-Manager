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
	static var past := []            # [time, everything that Steam hands around], the newest last
	var steam: Dictionary            # {lobby, owner, host, phase, people: {id: name}, data: {id: {}}}
	var id := 0
	var lag := 0.0                   # so much later this PC hears of the others
	func _then() -> Dictionary:
		if lag == 0.0:
			return steam
		for n in range(past.size() - 1, -1, -1):
			if past[n][0] <= Clock.now - lag and past[n][1].people.has(id):
				return past[n][1]
		return steam                 # Whoever comes in gets everything at once.
	func lobby() -> int: return steam.lobby if steam.people.has(id) or steam.get("blip") == id else 0
	func number() -> int: return lobby()
	func me() -> int: return id
	func owner() -> int: return _then().owner
	func host() -> int: return _then().host if _then().host != 0 else owner()
	func next_host() -> int: return owner()
	func phase() -> String: return "open" if _then().phase in ["ready", "playing"] and not _then().people.has(host()) else _then().phase
	func people() -> Array: return _then().people.keys().map(func(p): return {"id": p, "name": _then().people[p]})
	func mark_of(who: int, key: String) -> String:
		var now := steam if who == id else _then()
		return now.data.get(who, {}).get(key, "") if now.people.has(who) else ""
	func set_mark(key: String, value: String) -> void:
		if steam.people.has(id):
			steam.data.get_or_add(id, {})[key] = value

class Asking extends Node:           # what asking.gd is for main.gd
	var line
	var consent
	var waits := false
	func set_mods(list: Array) -> void: consent.set_mods(list)
	func nobody_came(_catchup: Node) -> void: pass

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
	var logged := []
	func log_info(text: String) -> void: logged.append(text)
	func notify(text: String, _kind := "", _seconds := 0.0) -> void: said.append([Clock.now, text])

class Loader extends Node:           # what DefiladeSE is
	var online := false
	func is_online_mp() -> bool: return online

class Connection extends MultiplayerPeerExtension:
	var number := generate_unique_id()
	func _get_unique_id() -> int: return number
	func _get_connection_status() -> ConnectionStatus: return CONNECTION_CONNECTED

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
var kept := {}                       # what each PC has in its folder for temporary files
var splits := false
var frozen := {}                     # id -> until when this PC's window stands still
var clock_change := 0.0              # somebody, or Windows, sets the clock
var slowest := 0.0                   # how late a PC may hear of the others
var failed := 0
var done := 0
var only := ""
var folder := ""

func _init() -> void:
	seed(7)
	var here := ProjectSettings.globalize_path("res://").path_join(PARTS)
	Consent = _script(FileAccess.get_file_as_string(here + "consent.gd"))
	var text := FileAccess.get_file_as_string(here + "main.gd")
	for change in [["Time.get_ticks_msec()", "int(clock.ms())"], ["Engine.get_process_frames()", "int(clock.frame())"], ["Time.get_unix_time_from_system()", "float(_c.unix())"],
			["func _value(path: String, name_of: String) -> Variant:\n", "func _value(path: String, name_of: String) -> Variant:\n\tif game != null:\n\t\treturn game.value(path, name_of)\n"],
			["get_tree().create_timer(1.0).timeout.connect(_asking.nobody_came.bind(_catchup))", "pass"], ["DisplayServer.get_name() != \"headless\"", "game != null and not game.child"], ["OS.get_temp_dir()", "str(clock.folder)"]]:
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
func unix() -> float: return 1.7e9 + Clock.now + clock_change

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
	kept = {}
	Line.past = []
	frozen = {}
	clock_change = 0.0

func _end(game: Game) -> void:
	if game != null:
		if is_instance_valid(game.main._asking):
			game.main._asking = null     # goes with main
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
	pc.consent.line.lag = randf() * slowest
	pc.consent.set_mods(mods)
	_give_file(pc)
	pc.window = _game(pc, false)
	pc.window.lobby.lobby = steam.lobby
	pcs[id] = pc

# As asking.gd does it.
func _give_file(pc: PC) -> void:
	pc.consent.keep.connect(func(answers: Dictionary) -> void:
		kept[pc.id] = JSON.stringify(answers))
	pc.consent.take_up(JSON.parse_string(kept.get(pc.id, "{}")))

func _game(pc: PC, child: bool) -> Game:
	var game := Game.new()
	game.child = child
	game.api.folder = folder
	game.main = _helper(pc, game)
	return game

func _helper(pc: PC, game: Game, asks := true) -> Node:
	var main = Main.new()
	main.game = game
	main.clock = self
	main._api = game.api
	main._se = game.loader
	for m in pc.mods:
		main._mods[m.id] = m
	main._listed = main._mods
	main._asked = main._mods
	if not game.child and asks:
		main._catchup = Node.new()
		main.add_child(main._catchup)
		main._asking = Asking.new()
		main.add_child(main._asking)
		main._asking.line = pc.consent.line
		main._asking.consent = pc.consent
	return main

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
	if slowest > 0.0:
		Line.past.append([Clock.now, steam.duplicate(true)])
		if Line.past.size() > slowest / STEP + 20:
			Line.past.pop_front()
	for id in pcs:
		if not _stands_still(id):
			pcs[id].consent.tick(Clock.now)
	for id in pcs:
		for game in [pcs[id].window, pcs[id].battle]:
			if game != null and (game.child or not _stands_still(id)):
				game.loader.online = game.online()
				game.main._process(STEP)

func _stands_still(id: int) -> bool:
	return Clock.now < frozen.get(id, 0.0)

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
		pcs[id].window.session._peer = Connection.new() # with a number of its own, as in Godot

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
	ok("and the third without asking again", on("maps", 5) and on("maps", 3) and on_in_battle("maps"))
	over()
	pcs[3].consent.answer(false, pcs[3].consent.question)
	run(1)
	match_of()
	run(2)
	ok("until somebody takes it back", not on("maps", 5) and not on("maps", 3) and not on_in_battle("maps"))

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

# Without the companion nothing that every PC needs can be asked, so there is no question any more.
func test_somebody_new_without_the_manager() -> void:
	start({5: [mod("maps")], 3: [mod("maps")]})
	all_agree()
	match_of()
	come(9, null)
	run(10)
	ok("somebody new without the manager: off", not on("maps", 5) and not on("maps", 3) and not on_in_battle("maps"))
	ok("and who it was", told(5)[-1].contains("Player 9"))

func test_no_tags_in_the_log() -> void:
	start({5: [mod("maps")], 3: [mod("maps")]})
	all_agree()
	match_of()
	come(9, null)
	steam.people[9] = "[b]Nine[/b]"
	run(10)
	var logged: Array = pcs[5].window.api.logged
	ok("a player's name is only text in the log", logged.any(func(l): return "(b)Nine(/b)" in l) and not logged.any(func(l): return "[" in l))

# The one who comes in counts as somebody new from the first moment, at whatever point of the quarter
# second between two looks at the lobby they come, and also with nobody else there to say so.
func test_somebody_new_at_any_moment() -> void:
	var late := []
	for n in 12:
		start({5: [mod("maps")], 8: null})
		run(8)
		pcs[5].mods = [mod("rules", "host")]
		pcs[5].consent.set_mods(pcs[5].mods)
		pcs[5].window.main._listed = {"rules": mod("rules", "host")}
		run(2)
		pcs[5].consent.answer(true, pcs[5].consent.question)
		pcs[5].consent.heard_in_chat(8, "yes", pcs[5].consent.question)
		run(1)
		match_of()
		if not on_in_battle("rules"):
			late.append("%d: never on" % n)
		run(n * STEP)
		come(3, null)
		for wait in [0.3, 1.0, 3.0, 8.0]:
			run(wait)
			if on_in_battle("rules"):
				late.append("%d: on after %s" % [n, wait])
	ok("somebody new: off at once, whenever they come", late.is_empty())
	if not late.is_empty():
		print(late.slice(0, 6))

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

# What was answered before a crash is that player's word, but only for the match it was given for.
func test_a_crash_and_the_answer() -> void:
	start({5: [mod("maps")], 3: [mod("maps")]})
	all_agree()
	go(3)
	come(3, [mod("maps")])
	run(5)
	ok("gone and back in the open lobby: asked again", pcs[3].consent.mine() == null and pcs[3].consent.asks_me())
	pcs[3].consent.answer(true, pcs[3].consent.question)
	run(1)
	go(3)
	run(1)
	come(3, [mod("maps")])
	run(0.2)
	match_of()
	run(2)
	ok("also if the host starts at once: no old answer counts", pcs[3].consent.mine() == null and not on("maps", 5))
	over()
	run(5)
	all_agree()
	pcs[3].consent.answer(false, pcs[3].consent.question)
	match_of()
	go(3)
	run(3)
	come(3, [mod("maps")])
	join(3)
	run(5)
	ok("a no is still a no after a crash", pcs[3].consent.mine() == false and not on("maps", 5))
	over()
	run(5)
	all_agree()
	match_of()
	go(3)
	run(3)
	over()
	run(3)
	come(3, [mod("maps")])
	run(5)
	ok("back after that match: asked for the next one", pcs[3].consent.mine() == null and pcs[3].consent.asks_me())
	begin()
	everybody_joins()
	run(5)
	ok("and without an answer the mods stay off", not on("maps", 5) and not on("maps", 3))
	start({5: [mod("maps")], 3: [mod("maps")]})
	all_agree()
	match_of()
	kept[3] = kept[3].replace("true", "7")
	var bad: String = kept[3]
	go(3)
	kept[3] = bad
	come(3, [mod("maps")])
	join(3)
	run(5)
	ok("a damaged file counts as no answer", pcs[3].consent.mine() == null and not on("maps", 5))

# Somebody without the manager said yes in chat, and the one who asked them there crashes.
func test_the_asker_crashes() -> void:
	start({5: [mod("rules", "host")], 3: [mod("rules", "host")], 9: null})
	run(8)
	all_agree()
	pcs[5].consent.heard_in_chat(9, "yes", pcs[5].consent.question)
	run(1)
	match_of(3)
	ok("a yes in chat counts", pcs[3].consent.answer_of(9) == true and on_in_battle("rules"))
	_reload(pcs[5], pcs[5].mods)
	run(1)
	ok("also after the mods are loaded again", pcs[5].consent.answer_of(9) == true and pcs[3].consent.answer_of(9) == true and on_in_battle("rules"))
	go(5)
	run(1)
	ok("and when the asker's game crashes", pcs[3].consent.answer_of(9) == true and on_in_battle("rules"))
	come(5, [mod("rules", "host")])
	run(3)
	ok("and when they are back", pcs[5].consent.answer_of(9) == true and on_in_battle("rules"))
	go(9)
	run(1)
	come(9, null)
	run(8)
	ok("but not once that player has left", pcs[3].consent.answer_of(9) == null and not on_in_battle("rules"))

# The file that asking.gd keeps them in, on a real disk.
# What was off when the match began stays off, also if the helper that knew it is replaced.
func test_mods_loaded_anew_after_somebody_left() -> void:
	for who in [1, 2]:
		start({1: [mod("maps"), mod("odd", "")], 2: [mod("maps"), mod("odd", "")], 3: [mod("maps")]})
		all_agree()
		match_of()
		go(3)
		run(2.0)
		ok("a mod that the one who left didn't have stays off", on("maps", 1) and on("maps", 2) and not on("odd", 1) and not on("odd", 2))
		_reload(pcs[who], pcs[who].mods)
		var never := true
		for n in 100:
			tick()
			never = never and not on("odd", 1) and not on("odd", 2)
		ok("also after %d loaded all mods anew" % who, never and on("maps", 1) and on("maps", 2))
		over()
		match_of()
		ok("and in the next match it is on", on("odd", 1) and on("odd", 2))
		over()

func test_the_file_with_the_answer() -> void:
	var asking = _script(FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join(PARTS + "asking.gd")).replace("OS.get_temp_dir()", "\"%s\"" % folder)).new()
	start({5: [mod("maps")], 3: [mod("maps")]})
	all_agree()
	match_of()
	asking.line = pcs[3].consent.line
	var answers: Dictionary = JSON.parse_string(kept[3])
	asking._keep(answers.duplicate(true))
	var back: Dictionary = asking._kept()
	ok("what was answered comes back from the disk", back.get("answers") == answers.answers and back.get("running") == true)
	kept[3] = JSON.stringify(back)
	var again := kept[3] as String
	go(3)
	kept[3] = again
	come(3, [mod("maps")])
	join(3)
	run(3)
	ok("and counts in the same match", pcs[3].consent.mine() == true and on("maps", 5) and on("maps", 3))
	asking.line = pcs[3].consent.line
	for text in ["", "{", "[]", "7", "{\"answers\": 3}"]:
		FileAccess.open(asking._file(), FileAccess.WRITE).store_string(text)
		pcs[3].consent.take_up(asking._kept())
		pcs[3].consent.tick(Clock.now + 1)
	ok("a damaged one does no harm", pcs[3].consent.mine() == true)
	asking._keep({})
	ok("nothing is left behind", not FileAccess.file_exists(asking._file()))
	asking.free()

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

# Whole evenings with people who come, go, crash, agree, change their mind and start again whenever they
# like. It keeps book itself of who agreed to what, and looks after every step.
var said_yes := {}                   # id -> [{key of a mod: id}] that they agreed to since their last no
var before_crash := {}
var in_match := false
var quiet := 0.0                     # seconds since anything happened
var began := {}                      # the mods that ran first in this match
var first_on := INF
var ended_at := -INF
var at_start := []               # mods that everybody had at START, or that only the host needs
var not_agreed := 0.0                # how long somebody's yes has been missing
var too_long := false
var doubt := false
var wrong := {}
var seen := {"on": 0, "calm": 0, "matches": 0}

# A window can stand still for long: it loads a map, or somebody holds its frame with the mouse.
func test_a_window_stands_still() -> void:
	for who in [1, 2]:
		start({1: [mod("maps"), mod("rules", "host")], 2: [mod("maps")], 3: [mod("maps")]})
		all_agree()
		match_of()
		frozen[who] = Clock.now + 30.0
		run(29.5)
		come(4, [mod("maps")])
		run(2.0)
		ok("%d stood still, and mods pause for somebody who came in meanwhile" % who, not on("maps", 1) and not on("maps", 2) and not on("maps", 3))
		go(4)
		run(2.0)
		ok("%d stood still, and once they have gone everybody goes on" % who, on("maps", 1) and on("maps", 2) and on("maps", 3) and on_in_battle("rules"))
		over()

# Out of the lobby, and then alone, in a quick match, with a friend by address, or in a lobby where nobody was asked.
func test_what_is_played_afterwards() -> void:
	for ended in [true, false]:
		start({1: [mod("maps"), mod("looks", "visual")], 2: [mod("maps"), mod("looks", "visual")], 3: [mod("maps")]})
		all_agree()
		match_of()
		var was := on("maps", 2)
		if ended:
			over()
		var pc: PC = pcs[2]
		_unlink(2)
		_leave_match(pc)
		steam.people.erase(2)
		steam.data.erase(2)
		pc.window.lobby.lobby = 0
		var name := "after a match" if ended else "after leaving one"
		tick()
		ok(name + ", offline is what a mod hears alone", was and not pc.window.hears("maps") and pc.window.main._state == "off")
		pc.window.role = 1
		pc.window.session.clients = {}
		run(0.3)
		ok(name + ", a match of one's own by address: online", pc.window.hears("maps") and pc.window.hears("looks"))
		pc.window.role = 0
		run(0.3)
		# A quick match has a lobby in the game that isn't one for us.
		pc.window.lobby.lobby = 99
		pc.window.role = 2
		var always := true
		for n in 100:
			tick()
			always = always and pc.window.hears("maps") and pc.window.hears("looks")
		ok(name + ", a quick match: online all the time", always)
		pc.window.role = 0
		pc.window.lobby.lobby = 0
		run(0.3)
		pc.window.split.active = true # A battle alone, in a process of its own.
		ok(name + ", what was agreed is gone", pc.consent.mine() == null and kept.get(2, "{}") == "{}")
		pc.window.split.active = false
		# In again, without a word: the yes ended with leaving.
		if ended:
			steam.people[2] = "Player 2"
			pc.window.lobby.lobby = steam.lobby
			run(1.0)
			begin()
			everybody_joins()
			ok("back in the lobby without a new answer: nothing is on", not on("maps", 2) and not on("maps", 1))
			over()

func test_forgotten_files() -> void:
	var there := folder.path_join("dmm-lobby")
	DirAccess.make_dir_recursive_absolute(there)
	for file in ["76561.answer", "mp5.battle", "1.json.tmp", "other.txt"]:
		FileAccess.open(there.path_join(file), FileAccess.WRITE).store_string("{}")
	clock_change = Time.get_unix_time_from_system() - 1.7e9 - Clock.now
	Main.sweep()
	ok("files of today stay", DirAccess.get_files_at(there).size() >= 4)
	clock_change += 90000.0
	Main.sweep()
	ok("old ones go, but only ours", DirAccess.get_files_at(there) == PackedStringArray(["other.txt"]))
	DirAccess.remove_absolute(there.path_join("other.txt"))
	clock_change = 0.0

# Windows sets the clock right by itself, also in the middle of a battle.
# Somebody's window hangs from before the end of a match until after the next START.
func test_a_window_misses_the_lobby_between_two_matches() -> void:
	for next in [1, 2]:
		start({1: [mod("maps")], 2: [mod("maps")], 3: [mod("maps")]})
		all_agree()
		match_of()
		ok("mods are on in the first match", on("maps", 3))
		come(4, [mod("maps")])
		run(25)
		ok("somebody came in, and nobody waits for them for ever", not on("maps", 3) and pcs[3].window.main._state == "bad")
		frozen[3] = Clock.now + 18.0
		over()
		pcs[4].consent.answer(true, pcs[4].consent.question)
		run(3)
		match_of(next)
		run(16)
		ok("the next one, on the PC of player %d, has its own answer, also at somebody who missed the lobby" % next, [1, 2, 3, 4].all(func(id): return on("maps", id)) and on_in_battle("maps"))
		over()

# Steam loses somebody for a moment. The others see them leave and come back, the game goes on.
func test_somebody_leaves_and_the_host_is_late() -> void:
	start({1: [mod("maps"), mod("odd")], 2: [mod("maps"), mod("odd")], 4: [mod("maps")]})
	all_agree()
	match_of()
	go(4)
	run(5)
	ok("what one player lacked stays off when they leave", on("maps", 2) and not on("odd", 1) and not on("odd", 2))
	come(3, [mod("maps"), mod("odd")])
	run(1)
	join(3)
	run(2)
	pcs[3].consent.answer(true, pcs[3].consent.question)
	run(3)
	come(4, [mod("maps")])
	run(3)
	ok("the host names it, also while it isn't possible", "odd" in steam.data[1].dmm_match)
	over()

func test_steam_loses_somebody_for_a_moment() -> void:
	for who in [3, 2, 1]:
		for seconds in [1.0, 6.0, 15.0]:
			for playing in [true, false]:
				start({1: [mod("maps")], 2: [mod("maps")], 3: [mod("maps")]})
				all_agree()
				if playing:
					match_of(2)
					ok("mods are on", on("maps", 3))
				_blip(who, seconds)
				run(3)
				if not playing:
					match_of(2)
				ok("Steam loses player %d for %d seconds %s, and the mods are on again" % [who, seconds, "in the match" if playing else "in the lobby"], [1, 2, 3].all(func(id): return on("maps", id)) and on_in_battle("maps"))
				if not [1, 2, 3].all(func(id): return on("maps", id)): print("   ", pcs.values().map(func(p): return [p.id, p.window.main._state, p.window.main._why, p.consent.mine(), p.consent.state()]))
				over()

func _blip(who: int, seconds: float) -> void:
	steam.blip = who
	steam.people.erase(who)
	steam.data.erase(who)
	if steam.owner == who:
		steam.owner = steam.people.keys()[0]
	run(seconds)
	steam.people[who] = "Player %d" % who
	steam.blip = 0

func test_the_clock_is_set() -> void:
	for change in [300.0, -300.0]:
		start({1: [mod("maps"), mod("rules", "host")], 2: [mod("maps")]})
		all_agree()
		match_of()
		clock_change = change
		var always := on_in_battle("rules")
		for n in 100:
			tick()
			always = always and on_in_battle("rules") and on("maps", 1) and on("maps", 2)
		ok("the clock is set by %d seconds, and nothing goes off" % change, always)
		over()

func test_evenings() -> void:
	wrong = {}
	seen = {"on": 0, "calm": 0, "matches": 0}
	var from := int(OS.get_environment("EVENING")) if OS.has_environment("EVENING") else 0
	for n in (1 if from > 0 else int(OS.get_environment("EVENINGS")) if OS.has_environment("EVENINGS") else 5):
		seed(from if from > 0 else n + 1 + (1000 if splits else 0))
		_evening(from if from > 0 else n + 1 + (1000 if splits else 0))
	seed(7)
	ok("evenings at random: %s" % seen, wrong.is_empty() and seen.on > 0 and seen.calm > 0)
	for what in wrong:
		print("        ", what, ": ", wrong[what].size(), " times, first ", wrong[what][0])

func _evening(number: int) -> void:
	var pool := [mod("maps"), mod("rules", "host"), mod("looks", "visual"), mod("odd", ""), mod("maps", "everyone", "b"), mod("no", "never")]
	var some := func() -> Array:
		var out := []
		for m in [pool[4] if randi() % 8 == 0 else pool[0]] + pool.slice(1, 4) + pool.slice(5):
			if randi() % 4 > 0:
				out.append(m)
		return out
	said_yes = {}
	before_crash = {}
	in_match = false
	doubt = false
	slowest = [0.0, 0.0, 0.5, 2.0].pick_random()
	var most: int = [5, 5, 10].pick_random()
	start({1: some.call(), 2: some.call(), 3: some.call()})
	for id in range(4, most - 1):
		come(id, null if id % 5 == 0 else some.call())
	for turn in 60:
		quiet = 0.0
		var what := randi() % 19
		var who: int = steam.people.keys().pick_random()
		match what:
			0, 1:
				for id in range(1, most + 1):
					if not steam.people.has(id):
						come(id, null if id % 5 == 0 else some.call() if not before_crash.has(id) or randi() % 3 == 0 else before_crash[id].mods)
						# A crash in a match isn't leaving. Whether it counts right after the match is left open.
						if before_crash.has(id) and before_crash[id].crashed:
							before_crash[id].back = Clock.now
							# In the chat, a yes ends with leaving, whatever the reason was.
							if pcs.has(id):
								said_yes[id] = before_crash[id].yes
							doubt = doubt or not in_match or before_crash[id].unsure
						if in_match and randi() % 4 > 0:
							join(id)
						break
			2, 3:
				if steam.people.size() > 1 and (pcs.size() > 1 or not pcs.has(who)):
					# One that hangs hasn't noticed the end of the match.
					var again: Dictionary = before_crash.get(who, {})
					var just_ended: bool = not in_match and Clock.now - ended_at < 1.0 + 3.0 * slowest
					if not (again.get("crashed", false) and Clock.now - again.get("back", 0.0) < 5.0): # or it crashes twice
						again = {}
					before_crash[who] = {"crashed": in_match or _stands_still(who) or not again.is_empty() or just_ended, "unsure": not in_match, "yes": said_yes.get(who, again.get("yes", [])), "mods": pcs[who].mods if pcs.has(who) else null}
					said_yes.erase(who)
					var ran: bool = in_match and steam.host == who
					go(who)
					if ran:
						run([0.0, 0.5, 3.0].pick_random())
						steam.phase = "open" # as soon as the new owner is back at the menu
						_ended()
			4:
				if pcs.has(who) and pcs[who].consent.question != "" and pcs[who].consent.answer(false, pcs[who].consent.question):
					said_yes.erase(who)
			5, 6:
				if in_match:
					over()
					_ended()
			7, 8:
				if not in_match:
					# Mostly they wait for each other before START.
					for n in 2 if randi() % 3 > 0 else 0:
						run(8.0)
						_all_who_are_asked()
						run(1.0 + 2.0 * slowest)
					began = {}
					first_on = INF
					at_start = []
					for pc in pcs.values():
						for m in pc.mods:
							# START can come before the last answer. Then what is new waits for the next match.
							if pcs.values().any(func(p): return p.consent.state() != "yes"):
								continue
							if m.kind == "host" or (pcs.size() == steam.people.size() and pcs.values().all(func(p): return p.mods.any(func(o): return Consent._key(o) == Consent._key(m)))):
								at_start.append(Consent._key(m))
					not_agreed = 0.0
					too_long = false
					in_match = true
					seen.matches += 1
					begin(pcs.keys().pick_random() if randi() % 3 == 0 else (steam.owner if pcs.has(steam.owner) else pcs.keys()[0]))
					everybody_joins()
			9:
				# Back to the lobby, while the others play on, or in again.
				if in_match and pcs.has(who) and who != steam.host:
					if pcs[who].window.role == 2:
						_unlink(who)
						_leave_match(pcs[who])
					else:
						join(who)
			10:
				# START is taken back, or didn't work.
				if not in_match:
					steam.host = 0
					steam.phase = "starting"
					run(randf() * 12.0)
					steam.phase = "open"
			11:
				if pcs.has(who):
					if in_match:
						_reload(pcs[who], pcs[who].mods)
					else:
						_reload(pcs[who], some.call())
			16:
				# Longer than a few seconds nobody can tell it from a program that hangs.
				frozen[who] = Clock.now + randf() * 25.0
				if randi() % 2 == 0:
					run(frozen[who] - Clock.now)
			18:
				# If Steam loses the host in a match, the others can't tell that from the host leaving.
				if pcs.has(who) and steam.people.size() > 1 and not (in_match and who == steam.host):
					_blip(who, randf() * 10.0)
			17:
				clock_change += randf_range(-200, 200)
			_:
				run(1.5)
				_all_who_are_asked()
		if OS.has_environment("EVENING"):
			print("%d.%d %s %d  %s %s %s" % [turn, what, "match" if in_match else "lobby", who, steam.phase, steam.people.keys(), pcs.values().map(func(p): return "%d:%s%s %s" % [p.id, p.consent.mine(), " " + p.window.main._state, "+".join(p.mods.map(func(m): return m.id))])])
		for n in ([4, 20, 60, 600].pick_random() if in_match else [4, 60].pick_random()):
			tick()
			quiet += STEP
			_look_around(number, turn)
	stop()
	slowest = 0.0

# DefiladeSE loads every mod again, ours too. The question goes from one helper to the next.
func _reload(pc: PC, mods: Array) -> void:
	pc.mods = mods
	var game := pc.window
	var was = game.main
	was._hand_on()
	was._asking = null
	game.main = _helper(pc, game, false)
	var got: bool = game.main._take_over(true)
	assert(got)
	game.main._look_at_mods()
	was.free()

func _all_who_are_asked() -> void:
	for pc in pcs.values():
		var c = pc.consent
		# Now and then somebody also changes their mind.
		if c.asks_me() or (steam.phase == "open" and c.mine() == false and randi() % 2 == 0):
			if c.answer(true, c.question):
				said_yes.get_or_add(pc.id, []).append(c._mine[-1].asked.merged(c._mine[-1].listed))
		if c.i_am_asker() and steam.phase == "open" and c.question != "":
			for p in c.chat_people():
				if c.answer_of(p.id) == null:
					c.heard_in_chat(p.id, "yes", c.question)
					said_yes.get_or_add(p.id, []).append(c._known[c.question].mods.duplicate())

# A yes holds until its player leaves the lobby, for every match in it.
func _ended() -> void:
	in_match = false
	doubt = false
	ended_at = Clock.now

func _wrong(what: String, where: Array) -> void:
	wrong.get_or_add(what, []).append(where)

func _look_around(number: int, turn: int) -> void:
	for id in frozen:
		if _stands_still(id):
			quiet = 0.0
	# What is asked is up to consent.gd, but whatever runs has to be in one yes of everybody.
	var asked: Array = pcs.values()[0].consent._known.get(pcs.values()[0].consent.question, {"mods": {}}).mods.keys()
	var agreed_to := func(keys: Array) -> bool: return steam.people.keys().all(func(id): return said_yes.get(id, []).any(func(a): return a.has_all(keys)))
	var agreed: bool = agreed_to.call(asked) and not asked.is_empty()
	not_agreed = 0.0 if agreed else not_agreed + STEP
	if quiet < 0.3 + 3.0 * slowest:
		return
	var at := [number, turn, snappedf(quiet, 0.01), steam.people.keys(), "host %d" % steam.host]
	var games := []
	for pc in pcs.values():
		for game in [pc.window, pc.battle]:
			if game != null:
				games.append([pc, game])
	if not in_match:
		if quiet > 1.0 + 3.0 * slowest and games.any(func(g): return g[1].main._state != "off" or not g[1].main._on.is_empty()):
			_wrong("something is left after a match", at)
		return
	too_long = too_long or not_agreed > 15.0 or pcs.values().any(func(pc): return pc.consent.mine() == false)
	var on := {}                     # mod -> where it runs
	for g in games:
		for m in g[0].mods:
			if m.asks > 0 and g[1].online() and not g[1].hears(m.id):
				on.get_or_add(m.id, []).append(g)
				seen.on += 1
				if not agreed_to.call(asked + [Consent._key(m)]) and (not g[1].child or quiet > 0.8 + 3.0 * slowest): # It reads the window's word now and then.
					_wrong("on without everybody's yes", at + [g[0].id, m.id, "battle" if g[1].child else "window", g[1].main._state, g[1].main._why, g[0].consent.state(), g[0].window.main._state, g[0].window.main._agreed.keys(), splits, Consent._key(m), asked, said_yes])
				if m.kind == "never":
					_wrong("the author's no", at)
				# One for looks comes on at whoever has it. The others all at once, give or take a moment.
				if m.kind != "visual":
					first_on = minf(first_on, Clock.now)
					if Clock.now - first_on < 1.5 + 4.0 * slowest:
						began[m.id] = true
					elif not began.has(m.id):
						_wrong("came on in the middle", at + [g[0].id, m.id, g[0].consent.state(), Clock.now - first_on, splits])
	if quiet < 24.0:
		return
	seen.calm += 1
	if agreed and not too_long and not doubt and pcs.has(steam.host) and games.all(func(g): return g[1].online()):
		for m in runner().mods:
			var everywhere: bool = pcs.size() == steam.people.size() and pcs.values().all(func(pc): return pc.mods.any(func(o): return Consent._key(o) == Consent._key(m)))
			if first_on == INF and not on.has(m.id) and at_start.has(Consent._key(m)) and m.asks > 0 and m.kind != "never" and (everywhere or m.kind == "host"):
				_wrong("everybody agrees, and it never came on", at + [m.id, runner().window.main._state, runner().window.main._why, battle_of(runner()).main._state, runner().consent.state(), splits])
			if began.has(m.id) and not on.has(m.id) and (everywhere or m.kind == "host"):
				_wrong("everybody agrees, and still it is off", at + [m.id, runner().window.main._state, runner().window.main._why, battle_of(runner()).main._state, splits])
	for id in on:
		var kinds := {}
		for pc in pcs.values():
			for m in pc.mods:
				if m.id == id:
					kinds[m.kind] = true
		if kinds.keys() in [["everyone"], [""]]:
			for g in games:
				if g[1].online() and not on[id].any(func(x): return x[1] == g[1]):
					_wrong("runs at some and not at others", at + [id, g[0].id])
		if kinds.keys() == ["host"] and on[id].any(func(g): return g[1] != battle_of(runner())):
			_wrong("a mod for the host runs elsewhere", at + [id])
