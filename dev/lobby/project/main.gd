extends Node
# One of three copies of a made-up game on one PC: a host, a friend who has the helper and the
# same mods (one in another version), and a stranger who has nothing. The host leads, and tells
# the others through files what to do next.

const PORT := 24711
var se: Node
var game: Node
var net: Node
var Net: Script
var who := ""
var sync := ""
var failed := 0

func _ready() -> void:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--who="):
			who = arg.trim_prefix("--who=")
		if arg.begins_with("--sync="):
			sync = arg.trim_prefix("--sync=")
	game = load("res://game.gd").new()
	game.name = "Main"
	get_tree().root.add_child.call_deferred(game)
	await get_tree().process_frame
	Net = load("res://scripts/core/net.gd")
	net = Net.new()
	net.name = "NetSession"
	Net.session = net
	game.net_game = Node.new()
	game.add_child(game.net_game)
	game.net_game.add_child(net)
	for part in ["net_lobby", "mp_split"]:
		var script = load("res://scripts/core/%s.gd" % part)
		script.i = script.new()
		game.add_child(script.i)
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(_mods().path_join("DefiladeSE/core/DefiladeSE.gd"))
	script.reload(false)
	se = script.new()
	se.name = "DefiladeSE"
	get_tree().root.add_child(se)
	await get_tree().process_frame
	await call("_" + who)
	print("%s: %s" % [who, "All good." if failed == 0 else "%d failed." % failed])
	get_tree().quit(mini(failed, 1))

func _mods() -> String:
	return OS.get_executable_path().get_base_dir().path_join("mods")

func _check(what: String, good: bool) -> void:
	failed += 0 if good else 1
	print("ok      " if good else "FAILED  ", who, ": ", what)

func _say(word: String) -> void:
	FileAccess.open(sync.path_join(word), FileAccess.WRITE).store_string("x")

func _heard(word: String) -> void:
	_check("hears " + word, await _until(func(): return FileAccess.file_exists(sync.path_join(word)), 40.0))

func _until(what: Callable, seconds := 10.0) -> bool:
	var end := Time.get_ticks_msec() + int(seconds * 1000)
	while not what.call():
		if Time.get_ticks_msec() > end:
			return false
		await get_tree().process_frame
	return true

# What the mods hear, asked the way each of them does it. True is "online".
func _answers() -> Dictionary:
	var out := {}
	for id in ["everywhere", "looks", "hosted", "differs", "refuses"]:
		out[id] = se.mods[id].instance.online()
	return out

func _all(value: bool) -> bool:
	return _answers().values().all(func(v): return v == value)

func _helper() -> Node:
	return se.mods.dmm_lobby.instance

func _state() -> String:
	return _helper()._state

func _host() -> void:
	var Lobby = load("res://scripts/core/net_lobby.gd")
	var Split = load("res://scripts/core/mp_split.gd")
	_check("mods get the truth in the menu", _all(false) and _state() == "off")
	net.bind_ip = "127.0.0.1"
	_check("hosts", net.host(PORT) == OK)
	await _until(func(): return false, 0.5)
	_say("hosting")
	_check("a friend joins", await _until(func(): return net.clients.size() == 1, 20.0))
	_check("until they agreed, mods stay off", _all(true))
	_check("a good lobby", await _until(func(): return _state() == "good"))
	var heard := _answers()
	_check("the same mod on both runs", heard.everywhere == false)
	_check("one for looks and one for the host run", heard.looks == false and heard.hosted == false)
	_check("another version stays off", heard.differs == true)
	_check("the author's no counts", heard.refuses == true)
	_check("DefiladeSE itself tells the truth", se.is_online_mp() == true)
	_check("the reason is there to read", _helper()._left_out == {"differs": "not everyone has the same version"})
	_say("good")
	await _heard("friend-checked")

	# The game asks in the same frame in which somebody came in.
	var before: Array = net.clients.keys()
	net.clients[77] = {"stage": 1}
	await get_tree().process_frame
	_check("off at once when somebody comes in", _all(true))
	net.clients.erase(77)
	_check("and on again if they are gone", await _until(func(): return _answers().everywhere == false) and net.clients.keys() == before)

	# The manager loaded a mod into the running game.
	var file := _mods().path_join("dmm_lobby/lobby.json")
	var list = JSON.parse_string(FileAccess.get_file_as_string(file))
	var old: String = _helper()._match
	list.mods.differs.print = list.mods.everywhere.print
	await _until(func(): return false, 1.1) # The time of a file has whole seconds.
	FileAccess.open(file, FileAccess.WRITE).store_string(JSON.stringify(list))
	_check("a new list needs a new yes", await _until(func(): return _helper()._match != old and _state() == "good"))

	Lobby.i.lobby = 9
	_check("never with people from a Steam lobby", _all(true) and await _until(func(): return _state() == "bad") and "two copies" in _helper()._why)
	Lobby.i.lobby = 0
	_check("back", await _until(func(): return _state() == "good"))
	Split.i.active = true
	_check("nor where the battle runs elsewhere", _all(true))
	Split.i.active = false
	net.bind_ip = ""
	_check("nor if others could join from outside", _all(true))
	net.bind_ip = "127.0.0.1"
	await _until(func(): return _state() == "good")

	se.reload_all_mods()
	_check("a reload keeps it", await _until(func(): return _state() == "good" and _answers().everywhere == false))
	_check("with one helper", se.get_children().filter(func(n): return n.has_method("allows") and not n.is_queued_for_deletion()).size() == 1)
	_check("that is asked once", se._api_script.source_code.count("func __is_online_mp(") == 1)

	_say("stranger")
	_check("a stranger joins", await _until(func(): return net.clients.size() == 2, 20.0))
	_check("mods are off at once", _all(true))
	_check("and the lobby is bad when they don't answer", await _until(func(): return _state() == "bad") and _all(true))
	_say("bad")
	await _heard("friend-off")
	_say("stranger-leave")
	await _until(func(): return net.clients.size() == 1, 20.0)
	await _until(func(): return false, 1.5)
	_check("for the rest of the match", _state() == "bad" and _all(true))
	net.stop()
	_check("off after the match", await _until(func(): return _state() == "off") and _all(false))
	_say("over")
	await _heard("friend-over")

	_check("the next match", net.host(PORT) == OK)
	_say("again")
	_check("is judged anew", await _until(func(): return _state() == "good" and _answers().everywhere == false, 20.0))
	_say("no")
	_check("a no turns them off", await _until(func(): return _state() == "bad") and _all(true) and "agreed" in _helper()._why)
	_say("done")
	await _heard("friend-done")
	_helper().free()
	_check("without the helper mods hear the truth", _all(true))
	se.reload_all_mods.call_deferred()
	net.stop()

func _friend() -> void:
	await _heard("hosting")
	net.join("127.0.0.1", PORT)
	await _heard("good")
	_check("a good lobby", await _until(func(): return _state() == "good"))
	var heard := _answers()
	_check("the same mod runs, and the one for looks", heard.everywhere == false and heard.looks == false)
	_check("one for the host doesn't", heard.hosted == true)
	_check("nor another version, nor the author's no", heard.differs == true and heard.refuses == true)
	_say("friend-checked")
	await _heard("bad")
	_check("off with the host", await _until(func(): return _state() == "bad") and _all(true))
	_say("friend-off")
	await _heard("over")
	net.stop()
	_check("off after the match", await _until(func(): return _state() == "off") and _all(false))
	_say("friend-over")
	await _heard("again")
	net.join("127.0.0.1", PORT)
	_check("good again", await _until(func(): return _state() == "good" and _answers().everywhere == false, 20.0))
	await _heard("no")
	_helper()._agree = false
	_check("a no of one's own", await _until(func(): return _state() != "good") and _all(true))
	await _heard("done")
	_say("friend-done")
	net.stop()

func _stranger() -> void:
	await _heard("stranger")
	net.join("127.0.0.1", PORT)
	await _heard("stranger-leave")
	net.stop()
	await _until(func(): return false, 0.5)
