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
	if who == "battle":
		load("res://scripts/core/solo_split.gd").is_child = true
		load("res://scripts/core/mp_split.gd").child = true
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
	var solo = load("res://scripts/core/solo_split.gd")
	solo.i = solo.new()
	game.add_child(solo.i)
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


# ---- A normal lobby: the host's window, its battle in a process of its own, and a pal ----

const NONCE := "mp1700000000123456"
const WINDOW := 21
const PAL := 22
const CHATTER := 23
const LATE := 24

func _lobby() -> Node:
	return load("res://scripts/core/net_lobby.gd").i

func _enter(id: int) -> void:
	_lobby().enter(sync.path_join("steam"), id, WINDOW)

func _consent():
	return _helper()._asking.consent

# As the pop-up does it, once so many are in the lobby.
func _agree(people: int) -> bool:
	return await _until(func(): return _consent().people().size() == people and _consent().asks_me() and _consent().answer(true, _consent().question), 20.0)

func _window() -> void:
	var Split = load("res://scripts/core/mp_split.gd")
	_enter(WINDOW)
	_say("lobby")
	_check("missing mods can be got from here", _helper()._asking.get_missing.get_connections().size() == 1)
	_check("both are asked", await _agree(2))
	_check("both agreed", await _until(func(): return _consent().state() == "yes", 20.0))
	_check("nothing changes before a match", _state() == "off" and _all(false))
	await _heard("battle-up")
	_start(Split)
	_say("ready")
	_check("a good lobby", await _until(func(): return _state() == "good"))
	var heard := _answers()
	_check("the window runs what everybody has and what is for looks", heard.everywhere == false and heard.looks == false)
	_check("not what belongs to the battle", heard.hosted == true)
	_check("nor another version, nor the author's no", heard.differs == true and heard.refuses == true)
	await _heard("battle-good")
	await _heard("pal-good")

	_check("somebody comes into the lobby", _lobby().put_in(LATE, "Late", {}))
	_check("mods go off", await _until(func(): return _all(true), 2.0))
	await _heard("battle-off")
	await _heard("pal-off")
	_check("the lobby is bad when they don't answer", await _until(func(): return _state() == "bad"))
	_check("and says why", _helper()._why == "Somebody came in who wasn't asked.")
	_lobby().take_out(LATE)
	await _until(func(): return false, 1.0)
	_check("for the rest of the match", _state() == "bad" and _all(true))
	_stop(Split)
	_say("ended")
	_check("off after the match", await _until(func(): return _state() == "off") and _all(false))

	# Somebody without the manager answers in chat.
	_lobby().put_in(CHATTER, "Chatter", {})
	_check("asked again", await _agree(3) and _consent().state() == "wait")
	_check("the question is in the chat", await _until(func(): return _lobby().said.any(func(t): return "[Y]" in t), 20.0))
	await _until(func(): return false, 3.0) # Nobody reads and answers faster, so that wouldn't count.
	_lobby().link.lobby_message.emit(_lobby().lobby, CHATTER, "yes", 1)
	_check("a yes in chat counts", await _until(func(): return _consent().state() == "yes", 20.0))
	await _heard("battle-again")
	_start(Split)
	_say("ready-2")
	_check("good again", await _until(func(): return _state() == "good"))
	_check("without the mod that not everybody has", _answers().everywhere == true and _answers().looks == false)
	await _heard("battle-good-2")
	await _heard("pal-good-2")
	_stop(Split)
	await _until(func(): return _state() == "off")

	# The pal is in the match long before this window is.
	_lobby().take_out(CHATTER)
	_check("two are asked again", await _agree(2) and await _until(func(): return _consent().state() == "yes", 20.0))
	_say("pal-first")
	await _heard("pal-waits")
	_start(Split)
	_say("ready-3")
	_check("good for the third time", await _until(func(): return _state() == "good"))
	await _heard("pal-gave-up")
	_check("mods don't run here if they stay off at somebody else", await _until(func(): return _state() == "bad", 5.0) and _all(true))
	_stop(Split)
	_say("lobby-over")
	await _heard("battle-over")
	await _heard("pal-over")
	await _part_of_a_mod()
	_lobby().leave()
	await _until(func(): return _state() == "off")

func _box() -> Node:
	return se.mods.scenario_box.instance

# The host wants the one part of a mod that is held back online. The battle runs in the window then.
func _part_of_a_mod() -> void:
	var id := "scenario_box/gods_eye"
	_lobby().put_in(CHATTER, "Chatter", {})
	_check("nobody was asked about a part that nobody wanted", await _until(func(): return _box().heard.get("state") == "none") and not _consent().rows().any(func(row): return row.id == id))
	_check("the last question is through", await _agree(3))
	var before: String = _consent().question
	_lobby().said.clear()
	_box().want(true)
	_check("a wish brings a new question", await _until(func(): return _consent().question != before and _consent().rows().any(func(row): return row.id == id)))
	_check("the mod hears that people are asked", await _until(func(): return _box().heard.get("state") == "wait" and _box().heard.all == 3))
	_check("the host has to agree, too", await _agree(3))
	_check("the chat says what it is", await _until(func(): return _lobby().said.any(func(t): return "Gods Eye View" in t and "sees the whole map" in t), 30.0))
	_check("and asks", await _until(func(): return _lobby().said.any(func(t): return "[Y]" in t), 20.0))
	await _until(func(): return false, 3.0)
	_check("two are not enough", _box().heard.state == "wait")
	_lobby().link.lobby_message.emit(_lobby().lobby, CHATTER, "y", 1)
	_check("everybody agreed", await _until(func(): return _box().heard.get("state") == "yes" and _box().heard.yes == 3, 20.0))
	_check("nothing changes before the match", _all(false) and _box().online() == false)
	_lobby().phase("ready")
	_check("hosts in the window", net.host(PORT + 2) == OK)
	_say("eye-up")
	_check("the part runs", await _until(func(): return _box().online() == false and _box().heard.get("state") == "on"))
	_check("DefiladeSE itself tells the truth", await _until(func(): return se.is_online_mp()))
	await _heard("pal-eye")
	_box().use(true)
	_check("the host doesn't need the line", await _until(func(): return _lobby().link.member_data(_lobby().lobby, _lobby().link.my_id, "dmm_use") == id) and _helper()._part_sign.shown() == "")
	_say("eye-used")
	await _heard("pal-saw")
	_box().use(false)
	_check("and it is taken back", await _until(func(): return _lobby().link.member_data(_lobby().lobby, _lobby().link.my_id, "dmm_use") == ""))
	_lobby().put_in(LATE, "Late", {})
	_check("off when somebody comes in who didn't agree", await _until(func(): return _box().online(), 2.0))
	_check("and the mod hears it", await _until(func(): return _box().heard.get("state") == "off" and _box().heard.why != ""))
	_lobby().take_out(LATE)
	net.stop()
	_lobby().phase("open")
	_say("eye-over")
	_check("asked about again after the match", await _until(func(): return _box().heard.get("state") == "wait"))
	_box().want(false)
	_check("and gone when the host doesn't want it any more", await _until(func(): return _box().heard.get("state") == "none" and not _consent().rows().any(func(row): return row.id == id)))
	_say("eye-done")
	await _heard("pal-done")

func _start(Split: Script) -> void:
	_lobby().phase("ready")
	Split.i.nonce = NONCE
	Split.i.active = true
	Split.owner_joining = true
	net.join("127.0.0.1", PORT + 1)

func _stop(Split: Script) -> void:
	net.stop()
	Split.i.active = false
	Split.owner_joining = false
	_lobby().phase("open")

func _battle() -> void:
	load("res://scripts/core/solo_split.gd").i.nonce = NONCE
	_check("nobody is asked here", _helper()._asking == null and _helper()._catchup == null)
	await _heard("lobby")
	_check("hosts", net.host(PORT + 1) == OK)
	_say("battle-up")
	_check("the truth until the window has spoken", await _until(func(): return _state() == "wait") and _all(true))
	_check("good, as the window says", await _until(func(): return _state() == "good", 20.0))
	_check("both are in", await _until(func(): return net.clients.size() == 2, 20.0))
	var heard := _answers()
	_check("the mod for the host runs here", heard.hosted == false and heard.everywhere == false and heard.looks == false)
	_check("not another version, nor the author's no", heard.differs == true and heard.refuses == true)
	net.clients[77] = {"stage": 1}
	await get_tree().process_frame
	_check("off at once when a third comes in", _all(true))
	net.clients.erase(77)
	_check("back when they are gone", await _until(func(): return _answers().hosted == false))
	_say("battle-good")
	_check("off with the window", await _until(func(): return _all(true) and _state() != "good", 40.0))
	_say("battle-off")
	await _heard("ended")
	net.stop()
	await _until(func(): return _state() == "off")
	_check("the word is gone", await _until(func(): return not FileAccess.file_exists(_helper().word_file(NONCE))))
	net.host(PORT + 1)
	_say("battle-again")
	_check("the next match", await _until(func(): return _state() == "good", 60.0))
	_check("with the mod for the host", _answers().hosted == false and _answers().everywhere == true)
	_say("battle-good-2")
	await _heard("lobby-over")
	_check("off when the window has left", await _until(func(): return _state() != "good" and _all(true)))
	_say("battle-over")
	net.stop()

func _pal() -> void:
	await _heard("lobby")
	_enter(PAL)
	_check("is asked", await _agree(2))
	await _heard("ready")
	net.join("steam", PORT + 1)
	_check("a good lobby", await _until(func(): return _state() == "good", 20.0))
	var heard := _answers()
	_check("runs what everybody has and what is for looks", heard.everywhere == false and heard.looks == false)
	_check("not what is for the host", heard.hosted == true and heard.differs == true and heard.refuses == true)
	_say("pal-good")
	_check("off with the others", await _until(func(): return _all(true) and _state() != "good", 40.0))
	_say("pal-off")
	await _heard("ended")
	net.stop()
	_check("off after the match", await _until(func(): return _state() == "off") and _all(false))
	_check("is asked again", await _agree(3))
	await _heard("ready-2")
	net.join("steam", PORT + 1)
	_check("good again", await _until(func(): return _state() == "good", 20.0))
	_check("with what is for looks", _answers().looks == false and _answers().everywhere == true)
	_say("pal-good-2")
	await _until(func(): return _lobby().state == "open", 20.0)
	net.stop()
	_check("agrees once more", await _agree(2))
	await _heard("pal-first")
	net.join("steam", PORT + 1)
	await _until(func(): return false, 4.0) # Longer than somebody who has to answer gets here.
	_check("waits until the host is there", _state() == "wait" and _all(true))
	_say("pal-waits")
	await _heard("ready-3")
	_check("and then has the same mods", await _until(func(): return _state() == "good") and _answers().looks == false)
	_helper()._refused = true
	_helper()._settle("bad", "For this test.")
	_say("pal-gave-up")
	await _heard("lobby-over")
	net.stop()
	_say("pal-over")
	# The host may want the part before or after the answer to the next match's question.
	_check("agrees to the part that the host wants", await _until(func():
		if _consent().asks_me():
			_consent().answer(true, _consent().question)
		return _consent().mine() == true and _consent().rows().any(func(row): return row.id == "scenario_box/gods_eye"), 30.0))
	_box().want(true)
	await _heard("eye-up")
	_check("it can't be wanted where the match doesn't run", _box().heard.get("state") == "none" and _box().heard.why != "")
	net.join("steam", PORT + 2)
	_check("a good lobby", await _until(func(): return _state() == "good", 20.0))
	_check("but the part runs only at the host", _box().online() == true)
	_check("no line before the host goes up", _helper()._part_sign.shown() == "")
	_say("pal-eye")
	_check("the others see that the host is up there", await _until(func(): return _helper()._part_sign.shown() == "The host is in Gods Eye View"))
	_say("pal-saw")
	_check("and that they came back", await _until(func(): return _helper()._part_sign.shown() == ""))
	await _heard("eye-over")
	net.stop()
	await _heard("eye-done")
	_lobby().leave()
	_say("pal-done")
	await _until(func(): return _state() == "off")
