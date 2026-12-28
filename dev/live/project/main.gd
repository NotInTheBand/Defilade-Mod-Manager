extends Node
# Starts DefiladeSE as its native part would, then asks the helper to load mods as the manager does.

var se: Node
var rule = load("res://scripts/rule.gd")
var game: Node
var mods: String
var number := 0
var failed := 0
var said_there := []

func _ready() -> void:
	game = load("res://game.gd").new()
	game.name = "Main"
	get_tree().root.add_child.call_deferred(game)
	await get_tree().process_frame
	var Lobby = load("res://scripts/core/net_lobby.gd")
	Lobby.i = Lobby.new()
	game.add_child(Lobby.i)
	var Split = load("res://scripts/core/solo_split.gd")
	Split.i = Split.new()
	game.add_child(Split.i)
	mods = OS.get_executable_path().get_base_dir().path_join("mods")
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(mods.path_join("DefiladeSE/core/DefiladeSE.gd"))
	script.reload(false)
	se = script.new()
	se.name = "DefiladeSE"
	get_tree().root.add_child(se)
	await get_tree().process_frame
	if "random" in OS.get_cmdline_user_args():
		return add_child(load("res://random.gd").new())
	if "battle" in OS.get_cmdline_user_args():
		FileAccess.open("user://battle.json", FileAccess.WRITE).store_string(JSON.stringify({"order": _order(), "off": se.config.disabled_mods}))
		return get_tree().quit()
	print("DefiladeSE ", se.SE_VERSION)
	var plain: Node = se.mods.plain.instance
	if Lobby.i.get("state") == null:
		await _after_an_update()
		return
	_check("it finds what it relies on", _state() == "")
	_check("the manager can see which mod couldn't start, and why", _noted().failed.keys() == ["needy"] and "needs switched" in _noted().failed.needy)
	_check("and what the game knows, with names for those that run", _noted().known.get("plain") == "plain" and _noted().known.get("needy") == "" and not _noted().known.has("late"))
	se.toast_requested.connect(func(_who, text, _kind, _time): said_there.append(text))

	_turn_on("late")
	game.arena = Node.new()
	await get_tree().create_timer(0.6).timeout
	_check("the manager can see that it has to wait", "main menu" in _where().busy and _where().lobby == false)
	_check("not in a battle", "main menu" in await _ask("late") and not _runs("late"))
	game.arena.free()
	game.arena = null
	Lobby.i.lobby = 7
	for state in ["starting", "ready", "playing", "something new"]:
		Lobby.i.state = state
		_check("not once the match has begun: " + state, "begun" in await _ask("late") and "begun" in await _ask("late", "late", "hold") and not _runs("late"))
	Lobby.i.lobby = 0
	Lobby.i.state = "open"
	_check("loads at the main menu", await _ask("late") == "" and _runs("late"))
	_check("the other mod keeps running", is_instance_valid(plain) and se.mods.plain.instance == plain)
	_check("never twice", "already" in await _ask("late") and _copies("late") == 1)
	var ahead = load("res://scripts/core/solo_split.gd").i.ahead
	ahead.pid = 100
	await get_tree().create_timer(0.6).timeout
	_check("the process of a battle that was started ahead may stay", ahead.pid == 100)
	_turn_on("child")
	_check("one that builds on another", await _ask("child") == "" and _runs("child"))
	await _started_ahead(ahead)
	_check("it says that in the game, too", said_there.has("late is on now.") and said_there.has("child is on now."))
	_check("the manager's report can tell from the log when", se.log_lines.any(func(l): return l.ends_with("] [INFO] [dmm_live] Starting mod: late")))
	Lobby.i.lobby = 7
	await get_tree().create_timer(0.6).timeout
	_check("the manager can see that a lobby is open", _where().busy == "" and _where().lobby == true)
	var heard := []
	se.mods_changed.connect(func(): heard.append(true))
	_check("in an open lobby it is switched off while its files are moved", await _ask("lobbied", "lobbied", "hold") == "" and "lobbied" in _off())
	_turn_on("lobbied")
	_check("and then loads", await _ask("lobbied") == "" and _runs("lobbied") and not "lobbied" in _off())
	_check("the other mods hear of it", heard.size() == 1)
	_check("when the manager gives up", await _ask("given_up", "given_up", "hold") == "" and "given_up" in _off() and await _ask("given_up", "given_up", "", ["given_up"]) == "" and not "given_up" in _off())
	await _ask("one", "one", "hold")
	await _ask("two", "two", "hold")
	_turn_on("half")
	_check("a mod that starts without one of its parts says so", await _ask("half") == "" and _runs("half") and _read_answer("answer.json").errors[0].ends_with("in: part.gd"))
	_check("two at once", "one" in _off() and "two" in _off())
	_check("one is given back while the next is asked for", await _ask("three", "three", "hold", ["one"]) == "" and not "one" in _off() and "two" in _off() and "three" in _off())
	await _ask("", "", "", ["two", "three"])
	_check("and the others later", not "two" in _off() and not "three" in _off())
	_check("the player's own choice stays", await _ask("switched", "switched", "hold") == "" and await _ask("switched", "switched", "", ["switched"]) == "" and "switched" in _off())
	Lobby.i.lobby = 0
	var look: Gradient = load("res://look.tres")
	_pack("looks", "look.tres", '[gd_resource type="Gradient" format=3]\n\n[resource]\noffsets = PackedFloat32Array(0, 0.75)\n')
	_turn_on("looks")
	_check("a file the game already uses is loaded again", await _ask("looks") == "" and is_equal_approx(look.offsets[1], 0.75) and _later() == false)
	rule.kept = "something"
	_pack("rules", "scripts/rule.gd", "extends RefCounted\nstatic var kept := \"nothing\"\nstatic func says() -> String:\n\treturn \"new\"\n")
	_turn_on("rules")
	_check("a script isn't, and the manager is told", await _ask("rules") == "" and rule.kept == "something" and rule.says() == "old" and _later() == true and _noted().partly == ["rules"])
	_turn_on("broken")
	var said := await _ask("broken")
	_check("a mistake is told and leaves nothing behind", "main.gd" in said and "newer version" in said and not se.mods.has("broken") and not "broken" in se.mod_order)
	_check("one that was switched off under F9", se.mods.switched.status == "disabled" and await _ask("switched") == "" and _runs("switched"))
	_check("and stays on", not "switched" in _off())
	DirAccess.rename_absolute(mods.path_join("../mods_disabled/percent"), mods.path_join("100% more"))
	_check("a folder with an unusual name", await _ask("percent", "100% more") == "" and _runs("percent"))
	var other := OS.get_user_data_dir().path_join("mods/plain")
	DirAccess.make_dir_recursive_absolute(other)
	for file in ["mod.json", "main.gd"]:
		FileAccess.open(other.path_join(file), FileAccess.WRITE).store_string(FileAccess.get_file_as_string(mods.path_join("plain").path_join(file)).replace("plain", "twin"))
	_check("the right one of two folders with the same name", await _ask("twin", "plain") == "" and _runs("twin"))
	_check("nothing outside the mods folder", "can't be read" in await _ask("late2", "../late"))
	# As when the manager or a virus scanner has the file open on Windows.
	var in_the_way := mods.path_join("dmm_live/answer.json")
	DirAccess.remove_absolute(in_the_way)
	DirAccess.make_dir_absolute(in_the_way)
	get_tree().create_timer(1.0).timeout.connect(func(): DirAccess.remove_absolute(in_the_way))
	_check("an answer that can't be written comes a moment later", await _ask("", "", "") == "")
	await _pages()
	await _taking_out(rule)
	await _in_order()
	number += 1
	_check("a wish that the manager took back does nothing", await _send({"number": number, "do": "", "id": "", "loaded": [], "release": []}, "request.json", "answer.json") == "" and _runs("late"))
	var here := _order()
	OS.execute(OS.get_executable_path(), ["--headless", "--", "battle"])
	var there = JSON.parse_string(FileAccess.get_file_as_string("user://battle.json"))
	_check("a battle in its own process has the same order", here.find("late") > here.find("plain") and there.order == here)
	_check("and leaves the settings alone", there.off == se.config.disabled_mods and _off() == se.config.disabled_mods)
	se.reload_all_mods()
	await get_tree().create_timer(0.6).timeout
	number += 1
	_write({"number": number, "do": "hold", "id": "one", "folder": "one"}, "request.json")
	se.reload_all_mods()
	_check("what was asked for just before a reload gets an answer", "reloaded" in await _answer("answer.json", number))
	await _ask("two", "two", "hold")
	se.reload_all_mods()
	await _ask("", "", "", ["two"])
	_check("and what was held before one is given back", not "two" in _off())
	number += 1
	_write({"number": number, "do": "unload", "id": "child"}, "request.json")
	while _read_answer("answer.json").get("number") != number:
		await get_tree().process_frame
	se.reload_all_mods()
	_check("also in the middle of taking one out", "reloaded" in await _answer("answer.json", number))
	await _ask("child", "child", "load")
	_check("a reload keeps them, once each", ["plain", "late", "child", "lobbied", "switched"].all(func(id): return _runs(id) and _copies(id) == 1))
	_check("what stayed behind is still known, the late order isn't", _noted().remains == ["rules", "messy", "share_d"] and _noted().late == ["child"])
	se.set_mod_enabled("late", false)
	se.set_mod_enabled("late", true)
	_check("one that was off and on again in the F9 menu comes last, too", _noted().late == ["child", "late"])
	se.set_mod_enabled("child", false)
	_check("one that is off there no longer counts", _noted().late == ["late"])
	se.set_mod_enabled("child", true)
	_check("and what was asked before isn't done again", await _ask("child") == "It is already running.")
	_done()

# Such a process has read the mods when it was started, so it has to go when they change.
func _started_ahead(ahead) -> void:
	await get_tree().process_frame
	_check("a mod that loads after that sends it away", ahead.pid == -1 and ahead.told.size() == 1)
	var change := func(pid: int, what: Callable) -> bool:
		var before: int = ahead.told.size()
		ahead.pid = pid
		await get_tree().process_frame
		await get_tree().process_frame
		var stayed: bool = ahead.pid == pid
		what.call()
		await get_tree().process_frame
		await get_tree().process_frame
		return stayed and ahead.pid == -1 and ahead.told.size() == before + 1
	_check("so does a changed setting", await change.call(101, func(): se.set_setting("plain", "made_up", 5)))
	_check("and a mod that is switched off under F9", await change.call(102, func(): se.set_mod_enabled("switched", true)) and not ahead._spent)
	_check("a mod that changes things all the time doesn't make the game start one after the other",
			await change.call(103, func(): se.set_mod_enabled("switched", false)) and ahead._spent)

# The second run: the game's lobby has another name for its state.
func _after_an_update() -> void:
	_check("after an update it says that loading is off", "updated" in _state())
	_turn_on("late")
	_check("and refuses", "updated" in await _ask("late") and not _runs("late"))
	_check("the pages still work", await _tell({"do": "press", "mod": "paged", "key": "add", "row": "x1"}) == "")
	_done()

func _taking_out(rule) -> void:
	# As after a battle. The released Godot stops a function that asks what such a thing is, or crashes.
	var gone := Node.new()
	rule.holder = gone
	rule.typed_holder = gone
	game.last_unit = gone
	gone.free()
	game.came_later = load("res://scripts/part.gd").new()
	_check("not one that another needs", "needs it" in await _ask("late", "late", "unload") and _runs("late"))
	_check("one can be taken out", await _ask("child", "child", "unload") == "" and not se.mods.has("child") and _copies("child") == 0 and _left() == [])
	_check("and is off until the manager has moved it", "child" in _off() and await _ask("child", "child", "", ["child"]) == "" and not "child" in _off())
	_check("and loaded again", await _ask("child") == "" and _runs("child") and _copies("child") == 1)
	DirAccess.make_dir_absolute(mods.path_join("same"))
	DirAccess.copy_absolute(mods.path_join("plain/main.gd"), mods.path_join("same/main.gd"))
	FileAccess.open(mods.path_join("same/mod.json"), FileAccess.WRITE).store_string('{"id": "same"}')
	await _ask("same")
	_check("the manager can see what runs", _noted().known.get("same") == "same")
	_check("one with the same script as another leaves nothing", await _ask("same", "same", "unload") == "" and _left() == [] and _copies("plain") == 1)
	_check("one that couldn't start can be taken out", await _ask("needy", "needy", "unload") == "" and "needy" in _off() and _left() == [] and _noted().failed.is_empty())
	_check("and starts once it has what it needs", await _ask("needy", "needy", "load", ["needy"]) == "" and _runs("needy"))
	_turn_on("parts")
	await _ask("parts")
	var before: Array = se.mods.parts.nodes[0].versions.duplicate()
	await _ask("parts", "parts", "unload")
	for file in ["main.gd", "part.gd", "other.gd", "look.tres"]:
		var path := mods.path_join("parts").path_join(file)
		var text := FileAccess.get_file_as_string(path).replace("VERSION := 1", "VERSION := 2").replace("0.5", "0.75")
		FileAccess.open(path, FileAccess.WRITE).store_string(text)
	await _ask("parts", "parts", "load", ["parts"])
	_check("an update brings all of its files", before == [1, 1, 1, 0.5] and se.mods.parts.nodes[0].versions == [2, 2, 2, 0.75])
	_check("one that brought files says so", await _ask("rules", "rules", "unload") == "" and _noted().remains == ["rules"] and _noted().partly == [] and _left().size() == 1 and "files" in _left()[0])
	await _ask("rules")
	# A sound channel that wasn't there before the first mod, like the ones of a radio mod.
	AudioServer.add_bus()
	AudioServer.set_bus_name(AudioServer.bus_count - 1, "RadioChannel")
	AudioServer.set_bus_volume_db(AudioServer.bus_count - 1, -5.0)
	_turn_on("messy")
	var fps := Engine.max_fps
	await _ask("messy")
	rule.ticks += 1
	Lobby_i().lobby = 7
	Lobby_i().state = "playing"
	_check("not during a match", "begun" in await _ask("messy", "messy", "unload") and _runs("messy"))
	Lobby_i().state = "open"
	_check("in an open lobby too", await _ask("messy", "messy", "unload") == "" and not se.mods.has("messy"))
	Lobby_i().lobby = 0
	_check("it finds what is left, and only that", _left() == ["net_lobby.gd: with_friends", "rule.gd: kept", "max_fps", "set_bus_volume_db MessyChannel", "Stray", "game.gd: deleted", "Part", "StrayLabel"])
	_check("what mods forget is put back", rule.shown and game.taken_for_good != null and game.came_later != null and game.part == game.get_node("Part") and game.smoke.cast_shadow == 1)
	_check("and what it surely made is gone", not game.has_node("Made") and not game.has_node("BuiltWhileLeaving"))
	_check("but not what the mod put back for the game", game.has_node("GameMenu") and game.get_node("GameMenu").get_child_count() == 1)
	Engine.max_fps = fps
	for stray in ["Stray", "StrayLabel", "GamesLabel"]:
		game.get_node(stray).free()

# Two players load the same mods in another order, and both get that of a normal start.
func _in_order() -> void:
	# What it comes to if the three start one after the other, as they belong.
	const RIGHT := (5 * 2 + 1) + 100
	var ids := ["share_a", "share_b", "share_c"]
	for id in ids:
		_turn_on(id)
	var ends := []
	var heard := []
	var hear := func(): heard.append(true)
	for way in [["share_b", "share_a", "share_c"], ["share_b", "share_c", "share_a"], ids]:
		for id in way:
			await _ask(id)
			await get_tree().create_timer(0.05).timeout
		var before: int = rule.shared
		_check("loaded as %s" % [way], _noted().order.slice(-3) == way and (before == RIGHT) == (way == ids))
		heard.clear()
		se.mods_changed.connect(hear)
		var last_first: Array = way.duplicate()
		last_first.reverse()
		_check("they are put in order", await _arrange(last_first, ids) == "" and _noted().order.slice(-3) == ids and se.mod_order.slice(-3) == ids)
		se.mods_changed.disconnect(hear)
		ends.append(rule.shared)
		_check("once each, and the others hear of it once", ids.all(func(id): return _runs(id) and _copies(id) == 1) and heard.size() == 1)
		_check("and nothing is left behind", _noted().messy == [] and _off().all(func(id): return not id in ids))
		_check("all are gone after that", await _arrange(["share_c", "share_b", "share_a"], []) == "" and rule.shared == 1)
		await _ask("", "", "", ids)
	_check("the same for every player", ends == [RIGHT, RIGHT, RIGHT])
	for id in ids:
		await _ask(id)
	_check("not without the one that needs it", "needs it" in await _arrange(["share_b"], ["share_b"]) and _runs("share_b"))
	_check("one that isn't there changes nothing", "Try again" in await _arrange(["share_a", "nobody"], ["share_a", "nobody"]) and _runs("share_a"))
	Lobby_i().lobby = 7
	Lobby_i().state = "starting"
	_check("not once the match has begun", "begun" in await _arrange(["share_c"], ["share_c"]))
	Lobby_i().state = "open"
	# As the manager asks for it when one goes that others came after.
	_check("one goes from under the others in an open lobby", await _arrange(["share_c", "share_b", "share_a"], ["share_b", "share_c"]) == ""
		and rule.shared == (1 * 2 + 1) + 100 and "share_a" in _off() and not _runs("share_a") and _runs("share_c"))
	Lobby_i().lobby = 0
	DirAccess.rename_absolute(mods.path_join("share_a"), mods.path_join("../mods_disabled/share_a"))
	await _ask("", "", "", ["share_a"])
	_check("the manager can't tell that anything went by", not _noted().past.has("share_a") or not "share_c" in _noted().past.share_a)
	se.set_mod_enabled("share_b", false)
	se.set_mod_enabled("share_b", true)
	_check("but it can when somebody does that in the F9 menu", "share_c" in _noted().past.share_b and _noted().order.slice(-2) == ["share_c", "share_b"])
	_turn_on("share_d")
	await _ask("share_d")
	_check("one that never cleans up runs again, and the manager is told", await _arrange(["share_d"], ["share_d"]) == "" and _runs("share_d") and _noted().messy == ["share_d"] and "share_d" in _noted().remains)
	FileAccess.open(mods.path_join("share_c/main.gd"), FileAccess.WRITE).store_string("this is wrong")
	_check("one whose files are broken by now is named", await _arrange(["share_c"], ["share_c"]) == "" and "main.gd" in _noted().failed.share_c and not _runs("share_c"))

func _arrange(out: Array, back: Array) -> String:
	number += 1
	return await _send({"number": number, "do": "arrange", "id": out[0], "out": out, "back": back, "loaded": [], "release": []}, "request.json", "answer.json")

func Lobby_i():
	return load("res://scripts/core/net_lobby.gd").i

func _left():
	return JSON.parse_string(FileAccess.get_file_as_string(mods.path_join("dmm_live/answer.json"))).left

# In which the mods started.
func _order() -> Array:
	return se.get_children().filter(func(n): return n.get("whose") != null and not n.is_queued_for_deletion()).map(func(n): return n.whose)

func _later():
	return JSON.parse_string(FileAccess.get_file_as_string(mods.path_join("dmm_live/answer.json"))).later

# The second file keeps Godot from going to the exported version of the first.
func _pack(id: String, file: String, text: String) -> void:
	var zip := ZIPPacker.new()
	zip.open(mods.path_join("../mods_disabled").path_join(id).path_join("files.zip"))
	for part in [[file, text], [file + ".remap", '[remap]\n\npath="res://%s"\n' % file]]:
		zip.start_file(part[0])
		zip.write_file(part[1].to_utf8_buffer())
		zip.close_file()
	zip.close()

func _where() -> Dictionary:
	return JSON.parse_string(FileAccess.get_file_as_string(mods.path_join("dmm_live/state.json")))

func _noted() -> Dictionary:
	return JSON.parse_string(FileAccess.get_file_as_string(mods.path_join("dmm_live/late.json")))

func _state() -> String:
	return _where().problem

func _off() -> Array:
	return JSON.parse_string(FileAccess.get_file_as_string("user://defiladese_config.json")).disabled_mods

func _done() -> void:
	print("All good." if failed == 0 else "%d failed." % failed)
	get_tree().quit(mini(failed, 1))

func _check(what: String, good: bool) -> void:
	failed += 0 if good else 1
	print("ok      " if good else "FAILED  ", what)

func _runs(id: String) -> bool:
	return se.mods.has(id) and se.mods[id].status == "loaded" and is_instance_valid(se.mods[id].instance)

func _copies(id: String) -> int:
	return se.get_children().filter(func(n): return n.get("whose") == id and not n.is_queued_for_deletion()).size()

func _turn_on(id: String) -> void:
	DirAccess.rename_absolute(mods.path_join("../mods_disabled").path_join(id), mods.path_join(id))

func _ask(id: String, folder := id, what := "load", release := []) -> String:
	number += 1
	return await _send({"number": number, "do": what, "id": id, "folder": folder, "loaded": [], "release": release}, "request.json", "answer.json")

func _send(what: Dictionary, request: String, reply: String) -> String:
	_write(what, request)
	return await _answer(reply, what.number)

func _write(what: Dictionary, request: String) -> void:
	var file := mods.path_join("dmm_live").path_join(request)
	var f := FileAccess.open(file + ".tmp", FileAccess.WRITE)
	f.store_string(JSON.stringify(what))
	f.close()
	DirAccess.rename_absolute(file + ".tmp", file)

func _read_answer(reply: String) -> Dictionary:
	var answer := mods.path_join("dmm_live").path_join(reply)
	var said = JSON.parse_string(FileAccess.get_file_as_string(answer)) if FileAccess.file_exists(answer) else null
	return said if said is Dictionary else {}

func _answer(reply: String, wanted: int) -> String:
	for i in 100:
		await get_tree().create_timer(0.05).timeout
		var said := _read_answer(reply)
		if int(said.get("number", 0)) == wanted and said.has("problem"):
			return said.problem
	return "no answer"

# What the manager's "Mod pages" ask for.
func _pages() -> void:
	var paged: Node = se.mods.paged.instance
	game.arena = Node.new() # Unlike a new mod, all of this also works in a battle.
	_check("a setting reaches the mod", await _tell({"do": "set", "mod": "paged", "key": "count", "value": 7, "kind": "int"}) == "" and typeof(paged.count) == TYPE_INT and paged.count == 7)
	var config = JSON.parse_string(FileAccess.get_file_as_string("user://defiladese_config.json"))
	_check("and is saved", config.mod_settings.paged.count == 7)
	_check("a setting of a mod that is off is saved too", await _tell({"do": "set", "mod": "elsewhere", "key": "a", "value": true, "kind": "bool"}) == "" and se.config.mod_settings.elsewhere.a == true)
	_check("a button from the F9 menu", await _tell({"do": "action", "mod": "paged", "key": "go"}) == "" and paged.gone == 1)
	_check("only a button", "button" in await _tell({"do": "action", "mod": "paged", "key": "count"}))
	_check("a button on the page", await _tell({"do": "press", "mod": "paged", "key": "add", "row": "x1"}) == "" and paged.pressed == [["add", "x1"]])
	_check("a mod whose function fails still gives an answer", await _tell({"do": "press", "mod": "paged", "key": "fail", "row": ""}) == "")
	_check("a mod that isn't there", "running" in await _tell({"do": "press", "mod": "nobody", "key": "add", "row": ""}))
	_check("nothing else can be asked for", "ask" in await _tell({"do": "", "mod": "paged"}))
	await get_tree().create_timer(1.6).timeout
	var shown = JSON.parse_string(FileAccess.get_file_as_string(mods.path_join("dmm_live/shown.json")))
	_check("the page gets what a mod shows", shown is Dictionary and shown.paged.men == 12 and shown.paged.rows[0].id == "x1" and shown.paged.later == true)
	_check("and nothing strange", not "strange" in shown)
	_check("the example counts", shown.example_page_mod.seconds > 0)
	_check("and keeps a time", await _tell({"do": "press", "mod": "example_page_mod", "key": "restart", "row": ""}) == "" and JSON.parse_string(FileAccess.get_file_as_string(mods.path_join("example_page_mod/times.json"))).all.size() == 1)
	game.arena.free()
	game.arena = null

var asked := 0
func _tell(what: Dictionary) -> String:
	asked += 1
	what.number = asked
	return await _send(what, "page.json", "page_answer.json")
