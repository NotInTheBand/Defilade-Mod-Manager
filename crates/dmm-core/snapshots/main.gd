extends Node

# Written by Defilade Mod Management while its developer mode is on. It saves a battle as a
# snapshot and starts one again, when the manager asks. The game's own saving does the work.
# Snapshots have a folder of their own, so they never mix with the player's saved battles.
# It does nothing by itself, and nothing in an online game. Turning developer mode off
# removes this folder, but not the snapshots.

const KEEP := "dmm_snapshots"
const REQUEST := "request.json"
const STATE := "state.json"
const FOLDER := "battle_snapshots"
const WAR := "campaign-not-kept.json"
const POLL_MS := 500
const MENU_S := 120
const SAVE_S := 180
const LOAD_S := 420
const BUILD_S := 420
# One of the battles on the game's own Performance page: two lines of riflemen.
const MADE := "inf500"
const ENDED := ["", "done", "failed"]

var _api
var _se: Node
var _next_poll := 0
# What is being done. Kept through a reload, which replaces this node.
var _job := {}
var _scripts := {}

func _mod_init(api) -> void:
	_api = api
	_se = api.get_se()
	process_mode = Node.PROCESS_MODE_ALWAYS
	if _se.has_meta(KEEP):
		_job = _se.get_meta(KEEP)
	else:
		_job = {"n": 0, "stage": "", "text": "", "testing": false}
		_se.set_meta(KEEP, _job)
	var split = _script("core/solo_split.gd")
	# Battles in a process of their own, online ones too, are left alone.
	var other: bool = DisplayServer.get_name() == "headless" and OS.get_environment("DMM_SNAPSHOTS_TEST") == ""
	set_process(not other and not (split and split.get("is_child") == true))

func _process(_delta: float) -> void:
	var now := Time.get_ticks_msec()
	if now < _next_poll:
		return
	_next_poll = now + POLL_MS
	var parsed = _api.load_json(REQUEST, {})
	var asked: Dictionary = parsed if parsed is Dictionary else {}
	if int(asked.get("n", 0)) > int(_job["n"]):
		_begin(asked)
	if not _job["stage"] in ENDED:
		_step()
	_tell()

func _begin(asked: Dictionary) -> void:
	if _job["stage"] == "saving" or _job["stage"] == "loading":
		return  # Its turn comes when that is over.
	var testing: bool = _job["testing"]
	_job.clear()
	_job.merge({"n": int(asked["n"]), "do": str(asked.get("do", "")), "id": str(asked.get("id", "")), "text": "",
		"name": str(asked.get("name", "")), "want": int(asked.get("men", 0)), "seconds": float(asked.get("seconds", 0)), "build": asked.get("build"),
		"close": asked.get("close", false) == true, "testing": testing})
	_stage("menu")
	match _job["do"]:
		"take":
			_stage("waiting")
		"stop":
			_stage("done")
		"close":
			_finish()
		"load", "make":
			# The game keeps one campaign and writes to it as soon as a battle starts.
			if _api.is_in_match() and not testing:
				_fail("Go back to the main menu first, so that the battle you are in isn't lost")
		_:
			_fail("This version of the helper can't do that")

func _stage(name: String) -> void:
	_job["stage"] = name
	_job["since"] = Time.get_ticks_msec()

func _fail(why: String) -> void:
	_job["text"] = why
	_stage("failed")
	_api.log_warn("Snapshot: %s." % why)
	if _job.get("close", false):
		_close()

func _seconds() -> float:
	return (Time.get_ticks_msec() - int(_job["since"])) / 1000.0

func _script(path: String):
	if not _scripts.has(path):
		var full := "res://scripts/" + path
		_scripts[path] = ResourceLoader.load(full) if ResourceLoader.exists(full) else null
	return _scripts[path]

# The parts of the game this needs. An update of the game can change them.
func _missing() -> bool:
	var game_save = _script("core/save_game.gd")
	var store = _script("core/save_store.gd")
	var campaign = _script("core/campaign_save.gd")
	if game_save and store and campaign and "busy" in game_save and "root" in store and "path" in campaign \
			and _takes(game_save, {"can_save": 1, "save": 4, "load_game": 3}) \
			and _takes(store, {"use_root": 1, "new_slot_id": 0, "generations": 1, "slot_dir": 1}):
		return false
	_fail("This version of Defilade saves battles in another way, so snapshots don't work with it yet")
	return true

func _takes(script: Script, wanted: Dictionary) -> bool:
	var found := 0
	for method in script.get_script_method_list():
		if wanted.get(method["name"], -1) == method["args"].size():
			found += 1
	return found == wanted.size()

func _folder() -> String:
	return _api.mod_dir.get_base_dir().get_base_dir().path_join(FOLDER)

func _step() -> void:
	if _api.is_online_mp():
		return _fail("Snapshots don't work in online games")
	match _job["stage"]:
		"menu":
			_at_menu()
		"making":
			_make()
		"waiting":
			_wait_for_men()
		"saving":
			# Only when the reply never came, such as after a reload in between.
			if _seconds() > SAVE_S:
				_own_saves_back()
				_fail("The game didn't finish saving")
		"loading":
			_wait_for_battle()
		"running":
			if _seconds() >= _job["seconds"]:
				_measure()
				_finish()

# ---- Taking one ----

func _wait_for_men() -> void:
	if not _api.is_in_match():
		return
	var men := _count()[0]
	if men > 0 and men >= int(_job["want"]):
		_save()

func _save() -> void:
	if _missing():
		return
	var game: Node = _api.get_game()
	var game_save = _script("core/save_game.gd")
	var store = _script("core/save_store.gd")
	if _api.is_solo_split_active():
		return _fail("This battle runs in a process of its own. Turn on DefiladeSE's single process for single player, and start the battle again")
	if game_save.busy or not game_save.can_save(game):
		return _fail("The game can't save this battle right now")
	_stage("saving")
	var job := _job
	var n := int(job["n"])
	var count := _count()
	var squads := _there("squads")
	var modded := _modded()
	DirAccess.make_dir_recursive_absolute(_folder())
	job["own_root"] = store.root
	store.use_root(_folder())
	var id: String = store.new_slot_id()
	var said = await game_save.save(game, id, str(job["name"]))
	if int(job["n"]) != n or job["stage"] != "saving":
		return
	var made: bool = not store.generations(id).is_empty()
	var place: String = store.slot_dir(id)
	_own_saves_back()
	job["said"] = str(said).left(500)
	if not made:
		return _fail("The game couldn't save this battle")
	var mods := []
	for mod in _se.mods.values():
		if mod["status"] == "loaded" and not str(mod["id"]).begins_with("dmm_"):
			mods.append({"id": str(mod["id"]), "version": str(mod["manifest"].get("version", ""))})
	job["id"] = id
	job["modded"] = modded
	_write(_folder().path_join(id + ".json"), {
		"id": id, "name": job["name"], "men": count[0], "vehicles": count[1], "squads": squads, "modded": modded, "made": int(Time.get_unix_time_from_system()),
		"battle_time": float(game.get("sim_time")), "folder": place.trim_prefix(_folder()).trim_prefix("/"), "build": job["build"], "mods": mods,
	})
	_api.notify("Snapshot taken with %d men" % count[0], "success")
	if modded > 0:
		_api.log_warn("Snapshot: a mod changed the script of %d soldiers, squads or vehicles. The game can leave those out." % modded)
	_finish()

func _own_saves_back() -> void:
	if _job.has("own_root"):
		_script("core/save_store.gd").root = _job["own_root"]
		_job.erase("own_root")

# ---- Starting one ----

func _menu() -> Node:
	var found: Array = _api.find_nodes_by_script("scripts/ui/tester_menu.gd")
	return found[0] if not found.is_empty() else null

func _at_menu() -> void:
	if _seconds() > MENU_S:
		return _fail("The game's main menu didn't come up")
	# From one battle to the next there is no menu in between.
	if not _api.is_in_match():
		var menu := _menu()
		if menu == null:
			_job["menu"] = 0
			return
		# It is still getting ready when it first shows.
		_job["menu"] = int(_job.get("menu", 0)) + 1
		if int(_job["menu"]) * POLL_MS < 4000:
			return
	if _missing():
		return
	var own_war := not bool(_job["testing"])
	_job["testing"] = true
	DirAccess.make_dir_recursive_absolute(_folder())
	_script("core/campaign_save.gd").path = _folder().path_join(WAR)
	if own_war:
		_api.log_info("This game is for testing. Until Defilade is started again, it doesn't touch your campaign.")
	if _job["do"] == "make":
		_begin_battle()
	else:
		_load()

func _load() -> void:
	_stage("loading")
	var job := _job
	var n := int(job["n"])
	var store = _script("core/save_store.gd")
	job["own_root"] = store.root
	store.use_root(_folder())
	if store.generations(job["id"]).is_empty():
		_own_saves_back()
		return _fail("That snapshot is gone")
	var said = await _script("core/save_game.gd").load_game(_api.get_game(), job["id"])
	if int(job["n"]) == n and job["stage"] == "loading" and said is String and said != "":
		_own_saves_back()
		_fail("Defilade didn't load it: " + said.left(500))

func _wait_for_battle() -> void:
	if _seconds() > LOAD_S:
		_own_saves_back()
		return _fail("The battle didn't start")
	var game: Node = _api.get_game()
	var time := float(game.get("sim_time")) if game and _api.is_in_match() else -1.0
	var count := _count()
	var moved: bool = time > float(_job.get("time", INF)) and count[0] > 0 and not _script("core/save_game.gd").busy
	_job["time"] = time
	# The clock of the map that is being built moves for a moment too.
	_job["moves"] = int(_job.get("moves", 0)) + 1 if moved else 0
	if int(_job["moves"]) < 3:
		return
	_own_saves_back()
	_compare()
	_job["load_seconds"] = _seconds()
	_job["men_first"] = count[0]
	_job["vehicles_first"] = count[1]
	_job["frames"] = Engine.get_process_frames()
	_job["ticks"] = Engine.get_physics_frames()
	_job["time_first"] = time
	_stage("running")

# What was in the battle when it was saved and isn't now. Men who fell since still count.
func _compare() -> void:
	var parsed = JSON.parse_string(FileAccess.get_file_as_string(_folder().path_join(str(_job["id"]) + ".json")))
	var then: Dictionary = parsed if parsed is Dictionary else {}
	for name in ["men", "vehicles", "squads"]:
		_job["missing_" + name] = maxi(int(then.get(name, 0)) - _there("soldiers" if name == "men" else name), 0)

func _measure() -> void:
	var seconds := _seconds()
	if seconds < 1.0:
		return
	var count := _count()
	_job["men_last"] = count[0]
	_job["vehicles_last"] = count[1]
	_job["frames_a_second"] = (Engine.get_process_frames() - int(_job["frames"])) / seconds
	_job["ticks_a_second"] = (Engine.get_physics_frames() - int(_job["ticks"])) / seconds
	_job["speed"] = (float(_api.get_game().get("sim_time")) - float(_job["time_first"])) / seconds

func _finish() -> void:
	_stage("done")
	if _job["close"] or _job["do"] == "close":
		_close()

func _close() -> void:
	_tell()
	get_tree().quit()

# ---- Making a battle to take one of ----

func _begin_battle() -> void:
	var bench = _script("modes/bench_battles.gd")
	var menu := _menu()
	if bench == null or menu == null or not menu.has_signal("benchmark_pressed") or not "men_override" in bench:
		return _fail("This version of Defilade has no battles to start by itself. Start one and take a snapshot of it")
	_stage("making")
	menu.emit_signal("benchmark_pressed")

func _make() -> void:
	if _seconds() > BUILD_S:
		return _fail("The battle didn't get that many men")
	var game: Node = _api.get_game()
	if not _api.is_in_match() or float(game.get("sim_time")) < 3.0:
		return
	if not _job.has("staged"):
		var bench = _script("modes/bench_battles.gd")
		var before = bench.men_override
		bench.men_override = ceili(int(_job["want"]) / 2.0)
		var refused: String = bench.why_not(game)
		var ran: bool = refused == "" and bench.run(game, MADE)
		_job["staged"] = 0.0
		_job["override"] = before
		if not ran:
			_fail("Defilade didn't start its battle. " + refused.left(300))
	elif float(_job["staged"]) == 0.0:
		# A few fall before the last ones stand.
		if _count()[0] >= int(_job["want"]) * 0.9:
			_job["staged"] = float(game.get("sim_time"))
			_script("modes/bench_battles.gd").men_override = _job["override"]
	elif float(game.get("sim_time")) > float(_job["staged"]) + 3.0:
		_save()

# ---- Telling the manager ----

# Living men and vehicles.
func _count() -> Array[int]:
	var game: Node = _api.get_game()
	if game == null or not _api.is_in_match():
		return [0, 0]
	var men := 0
	for man in _list(game, "soldiers"):
		if is_instance_valid(man) and not man.get("dead") and not man.get("downed"):
			men += 1
	var vehicles := 0
	for vehicle in _list(game, "vehicles"):
		if is_instance_valid(vehicle) and not vehicle.get("dead"):
			vehicles += 1
	return [men, vehicles]

func _there(name: String) -> int:
	return _list(_api.get_game(), name).filter(is_instance_valid).size()

# Soldiers, squads and vehicles that run a mod's script. The game's save goes by where a
# script comes from and silently leaves out what isn't its own, unless the mod sees to it.
func _modded() -> int:
	var game: Node = _api.get_game()
	var found := 0
	for name in ["soldiers", "squads", "vehicles"]:
		for thing in _list(game, name):
			if is_instance_valid(thing) and (_from_mod(thing) or _from_mod(thing.get("brain"))):
				found += 1
	return found

func _from_mod(thing) -> bool:
	if not is_instance_valid(thing) or not thing is Object:
		return false
	var script = thing.get_script()
	if not script is Script:
		return false
	# A class inside another script has no path either, but no text of its own.
	return script.has_source_code() if script.resource_path == "" else not script.resource_path.begins_with("res://scripts/")

func _list(game: Node, name: String) -> Array:
	var list = game.get(name)
	return list if list is Array else []

func _tell() -> void:
	var count := _count()
	var state := {"pid": OS.get_process_id(), "at": int(Time.get_unix_time_from_system()), "in_battle": _api.is_in_match(), "men": count[0], "vehicles": count[1]}
	for key in ["n", "stage", "text", "id", "want", "testing", "said", "load_seconds", "men_first", "vehicles_first", "modded", "missing_men", "missing_vehicles", "missing_squads", "men_last", "vehicles_last", "frames_a_second", "ticks_a_second", "speed"]:
		if _job.has(key):
			state[key] = _job[key]
	_write(_api.mod_dir.path_join(STATE), state)

# Moved into place when it is complete, so nobody reads half of it.
func _write(path: String, data: Dictionary) -> void:
	var file := FileAccess.open(path + ".tmp", FileAccess.WRITE)
	if file == null:
		return
	var stored := file.store_string(JSON.stringify(data))
	file.close()
	if stored:
		DirAccess.rename_absolute(path + ".tmp", path)
