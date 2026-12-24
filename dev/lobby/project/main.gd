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

func _random() -> void:
	var players = load("res://random.gd").new()
	players.main = self
	await players.play()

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

# With so many people, one's own yes still counts and nobody asks for it.
func _still(people: int, state: String) -> bool:
	if not await _until(func(): return _consent().people().size() == people and _consent().state() == state, 20.0):
		return false
	return not await _until(func(): return _consent().asks_me(), 2.0) and _consent().mine() == true

func _window() -> void:
	var Split = load("res://scripts/core/mp_split.gd")
	_enter(WINDOW)
	_say("lobby")
	_check("missing mods can be got from here", _helper()._asking.get_missing.get_connections().size() == 1)
	_check("the others hear which DefiladeSE is here", _consent().loader == se.SE_VERSION and _consent()._version(se.SE_VERSION).size() == 3)
	_check("other settings of the same mod are noticed", await _until(func(): return _consent().other_settings({"id": "everywhere"}) == [PAL], 20.0))
	_check("both are asked", await _agree(2))
	_check("both agreed", await _until(func(): return _consent().state() == "yes", 20.0))
	_check("nothing changes before a match", _state() == "off" and _all(false))
	await _changes_in_the_lobby()
	await _heard("battle-up")
	se.set_mod_enabled("byhand", true)
	_check("one more mod just before the start", await _until(func(): return _consent().state() == "wait", 3.0))
	_start(Split)
	_say("ready")
	_check("a good lobby", await _until(func(): return _state() == "good"))
	var heard := _answers()
	_check("the window runs what everybody has and what is for looks", heard.everywhere == false and heard.looks == false)
	_check("not what belongs to the battle", heard.hosted == true)
	_check("nor another version, nor the author's no", heard.differs == true and heard.refuses == true)
	await _heard("battle-good")
	await _heard("pal-good")
	_say("pal-switches")
	_check("a mod that the pal switches off in the match goes off here too", await _until(func(): return _answers().everywhere == true and _answers().looks == false))
	await _heard("pal-switched")
	_check("the others are on again", await _until(func(): return _state() == "good" and _answers().looks == false))
	await _changes_in_the_match()

	_check("somebody comes into the lobby", _lobby().put_in(LATE, "Late", {}))
	_check("mods go off", await _until(func(): return _all(true), 2.0))
	await _heard("battle-off")
	await _heard("pal-off")
	_check("the lobby is bad when they don't answer", await _until(func(): return _state() == "bad"))
	_check("and says why", _helper()._why == "Late came in and wasn't asked.")
	_lobby().take_out(LATE)
	await _until(func(): return false, 1.0)
	_check("for the rest of the match", _state() == "bad" and _all(true))
	_stop(Split)
	_say("ended")
	_check("off after the match", await _until(func(): return _state() == "off") and _all(false))

	# Somebody without the manager answers in chat.
	_lobby().put_in(CHATTER, "Chatter", {})
	_check("only they are asked", await _still(3, "wait"))
	_check("the question is in the chat", await _until(func(): return _lobby().said.any(func(t): return "[Y]" in t), 20.0))
	await _until(func(): return false, 3.0) # Nobody reads and answers faster, so that wouldn't count.
	_lobby().link.lobby_message.emit(_lobby().lobby, CHATTER, "yes", 1)
	_check("a yes in chat counts", await _until(func(): return _consent().state() == "yes", 20.0))
	await _heard("battle-again")
	_check("a mod that couldn't start here isn't named to the others", not _helper()._mods.has("broken") and _helper()._listed.has("broken"))
	se.set_mod_enabled("looks", false)
	_check("nor one that was switched off under F9", await _until(func(): return not _helper()._mods.has("looks")))
	se.set_mod_enabled("looks", true)
	_check("until it is on again, and the yes still counts", await _until(func(): return _helper()._mods.has("looks") and _consent().state() == "yes"))
	_start(Split)
	_say("ready-2")
	_check("good again", await _until(func(): return _state() == "good"))
	_check("without the mod that not everybody has", _answers().everywhere == true and _answers().looks == false)
	await _heard("battle-good-2")
	await _heard("pal-good-2")
	_lobby().take_out(CHATTER)
	_check("one that only becomes possible in the match stays off", not await _until(func(): return _state() != "good" or _answers().everywhere == false, 2.0))
	se.reload_all_mods()
	_check("also after Reload Mods", await _until(func(): return _state() == "good" and _answers().looks == false) and _answers().everywhere == true)
	_check("and it stays so", not await _until(func(): return _state() != "good" or _answers().everywhere == false, 2.0))

	# As on a full disk.
	var blocked: String = _helper().word_file(NONCE) + ".tmp"
	await _until(func(): return DirAccess.make_dir_absolute(blocked) == OK)
	_check("off for everybody if the battle can't be told", await _until(func(): return _state() == "bad", 15.0) and _all(true))
	DirAccess.remove_absolute(blocked)
	_stop(Split)
	await _until(func(): return _state() == "off")

	# The pal is in the match long before this window is.
	_check("the two agree as before", await _still(2, "yes"))
	_say("pal-first")
	await _heard("pal-waits")
	_start(Split)
	_say("ready-3")
	_check("good for the third time", await _until(func(): return _state() == "good"))
	await _heard("pal-gave-up")
	_check("mods don't run here if they stay off at somebody else", await _until(func(): return _state() == "bad", 5.0) and _all(true))
	_stop(Split)

	# The game may run a match on another player's PC, by itself if that one is clearly faster.
	await _heard("pal-ready")
	_check("what two said holds on another PC, too", await _still(2, "yes"))
	await _heard("pal-hosts")
	_lobby().phase("ready", PAL)
	net.join("127.0.0.1", PORT + 2)
	_check("good on somebody else's PC", await _until(func(): return _state() == "good"))
	_check("the owner runs what everybody has, not what is for the host", _answers().everywhere == false and _answers().looks == false and _answers().hosted == true)
	await _heard("pal-hosted")
	_lobby().put_in(LATE, "Late", {})
	_check("off when somebody comes in", await _until(func(): return _all(true), 2.0))
	_say("somebody-came")
	await _heard("pal-hosted-off")
	_lobby().take_out(LATE)
	net.stop()
	_lobby().phase("open")
	_say("lobby-over")
	await _heard("battle-over")
	await _heard("pal-over")
	await _part_of_a_mod()
	_lobby().leave()
	await _until(func(): return _state() == "off")

func _row(id: String):
	var rows: Array = _consent().rows().filter(func(r): return r.id == id)
	return rows[0] if not rows.is_empty() else null

func _here(id: String) -> bool:
	return _helper()._mods.has(id)

# Whether something stays true for so long, in every frame.
func _holds(what: Callable, seconds: float) -> bool:
	return not await _until(func(): return not what.call(), seconds)

# Under F9, or by hand in the folder. The manager's list only changes a little later, if at all.
func _changes_in_the_lobby() -> void:
	se.set_mod_enabled("hosted", false)
	_check("a mod switched off under F9 is no longer in the lobby", await _until(func(): return not _here("hosted") and _row("hosted").here == false, 2.0))
	_check("the pop-up knows that F9 is enough to get it back", _consent().is_off_here(_row("hosted")) and not _consent().is_off_here(_row("looks")))
	_check("nobody is asked because of that", await _holds(func(): return _consent().state() == "yes", 1.0))
	se.set_mod_enabled("hosted", true)
	_check("on again", await _until(func(): return _here("hosted"), 2.0))
	_check("everybody had agreed to it", await _holds(func(): return _consent().state() == "yes", 1.0))
	var line = _helper()._asking.line
	var said: String = line.mark_of(WINDOW, "dmm_said")
	se.reload_all_mods()
	_check("Reload Mods asks nobody again", await _holds(func(): return _consent().state() == "yes" and line.mark_of(WINDOW, "dmm_said") == said, 1.5))
	_check("with one question and one window for missing mods", _helper().get_children().size() == 3 and _helper()._asking.get_missing.get_connections().size() == 1)

	se.set_mod_enabled("dmm_lobby", false)
	se.set_mod_enabled("everywhere", false)
	se.set_mod_enabled("everywhere", true)
	se.set_mod_enabled("dmm_lobby", true)
	_check("a mod that asks past us can't be on for anybody", await _until(func(): return _here("everywhere") and _row("everywhere").kind == "reload", 3.0))
	se.reload_all_mods()
	_check("Reload Mods brings it back", await _until(func(): return _row("everywhere") != null and _row("everywhere").kind == "", 3.0))
	_check("whoever switched the question off gets it again", await _agree(2))
	_check("and nobody else", await _until(func(): return _consent().state() == "yes", 3.0))

	DirAccess.make_dir_absolute(_mods().path_join("byhand"))
	FileAccess.open(_mods().path_join("byhand/mod.json"), FileAccess.WRITE).store_string('{"id": "byhand", "name": "By hand"}')
	FileAccess.open(_mods().path_join("byhand/main.gd"), FileAccess.WRITE).store_string("extends Node\nfunc online() -> bool:\n\treturn false\n")
	se.reload_all_mods()
	_check("one that the manager doesn't know is shown, and asked about", await _until(func(): return _here("byhand") and _row("byhand") != null and _row("byhand").asks == 2 and _consent().state() == "wait", 3.0))
	se.set_mod_enabled("byhand", false)
	_check("gone again: what was agreed holds", await _until(func(): return _consent().state() == "yes", 3.0))

	var file := _mods().path_join("looks/main.gd")
	var before := FileAccess.get_file_as_string(file)
	var print_before: String = _helper()._mods.looks.print
	FileAccess.open(file, FileAccess.WRITE).store_string(before + "# changed\n")
	await _until(func(): return false, 1.5)
	_check("a changed file means nothing while the old one runs", _helper()._mods.looks.print == print_before)
	_helper()._listed.looks = _helper()._listed.looks.merged({"scripts": "new"}, true) # As the manager would.
	_check("the player hears that it needs Reload Mods", await _until(func(): return _helper()._looked.looks.is_old and _helper()._mods.looks.print == print_before, 3.0))
	se.reload_all_mods()
	_check("loaded again it is another version", await _until(func(): return _helper()._mods.looks.print != print_before and _consent().state() == "wait", 3.0))
	FileAccess.open(file, FileAccess.WRITE).store_string(before)
	se.reload_all_mods()
	_check("and the first one is known again", await _until(func(): return _helper()._mods.looks.print == print_before and _consent().state() == "yes", 3.0))

	var folder := _mods().path_join("everywhere")
	DirAccess.rename_absolute(folder, _mods().path_join("../elsewhere"))
	_check("a folder that is gone: the battle wouldn't have it, so it stays off at everybody", await _until(func(): return _row("everywhere").kind == "reload" and _helper()._looked.everywhere.is_gone, 3.0))
	DirAccess.rename_absolute(_mods().path_join("../elsewhere"), folder)
	_check("put back: what was agreed holds", await _until(func(): return _row("everywhere").kind == "" and _consent().state() == "yes", 3.0))

func _changes_in_the_match() -> void:
	se.set_mod_enabled("byhand", true)
	_check("a mod switched on during a match changes nothing for the others", await _holds(func(): return _state() == "good" and _answers().looks == false and not _here("byhand"), 1.5))
	_check("and the player hears why it does nothing", _helper()._held.keys() == ["byhand"])
	se.set_mod_enabled("byhand", false)
	se.set_mod_enabled("looks", false)
	_check("one can be switched off", await _until(func(): return not _helper()._on.has("looks") and _state() == "good", 2.0))
	se.set_mod_enabled("looks", true)
	_check("and waits for the next match after that", await _holds(func(): return _state() == "good" and se.mods.looks.instance.online() == true, 1.0))
	var outcome := func(): return _helper()._asking.line.mark_of(WINDOW, "dmm_match")
	se.reload_all_mods()
	_check("Reload Mods doesn't interrupt a match", await _until(func(): return _state() == "good", 1.0) and outcome.call().begins_with("good"))
	_say("reloaded")
	await _heard("battle-steady")


func _box() -> Node:
	return se.mods.scenario_box.instance

# The host wants the one part of a mod that is held back online. The battle runs in the window then.
func _part_of_a_mod() -> void:
	var id := "scenario_box/gods_eye"
	_lobby().put_in(CHATTER, "Chatter", {})
	_check("nobody was asked about a part that nobody wanted", await _until(func(): return _box().heard.get("state") == "none") and not _consent().rows().any(func(row): return row.id == id))
	_check("only the one who came is asked", await _still(3, "wait"))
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
	_check("what everybody said holds for the next match", await _until(func(): return _box().heard.get("state") == "yes"))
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
	_check("steady while the window loads its mods again", await _until(func(): return _answers().hosted or FileAccess.file_exists(sync.path_join("reloaded")), 30.0) and _answers().hosted == false)
	_say("battle-steady")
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
	se.set_setting("everywhere", "strength", 2.5)
	_check("is asked", await _agree(2))
	await _heard("ready")
	net.join("steam", PORT + 1)
	_check("a good lobby", await _until(func(): return _state() == "good", 20.0))
	var heard := _answers()
	_check("runs what everybody has and what is for looks", heard.everywhere == false and heard.looks == false)
	_check("not what is for the host", heard.hosted == true and heard.differs == true and heard.refuses == true)
	_say("pal-good")
	await _heard("pal-switches")
	se.set_mod_enabled("everywhere", false)
	_check("the others stay on without the one that is switched off", await _until(func(): return not _helper()._mods.has("everywhere") and _state() == "good" and se.mods.looks.instance.online() == false))
	_say("pal-switched")
	await _until(func(): return false, 1.0)
	se.set_mod_enabled("everywhere", true)
	_check("off with the others", await _until(func(): return _all(true) and _state() != "good", 40.0))
	_say("pal-off")
	await _heard("ended")
	net.stop()
	_check("off after the match", await _until(func(): return _state() == "off") and _all(false))
	_check("isn't asked again after a match", await _still(3, "wait"))
	await _heard("ready-2")
	net.join("steam", PORT + 1)
	_check("good again", await _until(func(): return _state() == "good", 20.0))
	_check("with what is for looks", _answers().looks == false and _answers().everywhere == true)
	_say("pal-good-2")
	await _until(func(): return _lobby().state == "open", 20.0)
	net.stop()
	_check("nor after the next one", await _still(2, "yes"))
	await _heard("pal-first")
	net.join("steam", PORT + 1)
	await _until(func(): return false, 4.0) # Longer than somebody who has to answer gets here.
	_check("nothing is on before the match has begun at the host", _state() == "off" and _all(true))
	_say("pal-waits")
	await _heard("ready-3")
	_check("and then has the same mods", await _until(func(): return _state() == "good") and _answers().looks == false)
	_helper()._refused = true
	_helper()._settle("bad", "For this test.")
	_say("pal-gave-up")
	await _until(func(): return _lobby().state == "open", 20.0)
	net.stop()
	_say("pal-ready")
	_check("and is not asked for a match on this PC", await _still(2, "yes"))
	_check("hosts for the lobby", net.host(PORT + 2) == OK)
	_say("pal-hosts")
	_check("good at the one who hosts", await _until(func(): return _state() == "good" and net.clients.size() == 1, 20.0))
	_check("where the mod for the host runs", _answers().hosted == false and _answers().everywhere == false and _answers().looks == false)
	_say("pal-hosted")
	await _heard("somebody-came")
	_check("off here, too", await _until(func(): return _all(true), 5.0))
	_say("pal-hosted-off")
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
