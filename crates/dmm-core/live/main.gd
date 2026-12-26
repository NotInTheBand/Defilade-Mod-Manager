extends Node

# Put here by Defilade Mod Management while a modded game runs. When you press Load now there,
# this loads that one mod into the running game. The other mods keep running. It only does so
# at the main menu and in a lobby whose match hasn't begun, and otherwise does nothing.
#
# It also carries messages between the manager's "Mod pages" and the mods: a changed setting, a
# pressed button, and what a mod wants to show there. See docs/mod-pages.md of the manager.

const REQUEST := "request.json"
const ANSWER := "answer.json"
const POLL_MS := 400
const PAGE_REQUEST := "page.json"
const PAGE_ANSWER := "page_answer.json"
const SHOWN := "shown.json"
# Why loading is off in this version of the game or of DefiladeSE, or nothing. And why it has to
# wait right now, and whether a lobby is open.
const STATE := "state.json"
# The mods that were started late or anew, in that order. Also those of which a part waits for the
# next start, and the names of those that left something behind.
const LATE := "late.json"
const LOBBY := "res://scripts/core/net_lobby.gd"
# Where the game has the process of a solo battle that it starts ahead (since v0.1.275).
const SPLIT := "res://scripts/core/solo_split.gd"
const SHOW_MS := 1000
const MOST_SHOWN := 1000000
# Loading files again stops the whole game for as long as it takes.
const REFRESH_MS := 4000

var _api
var _se: Node
var _next := 0
var _last := -1
var _last_page := -1
var _shown := {}
var _news := false
# The mods that are switched off until they are loaded, because their files are being moved.
var _held := []
# What the manager was told last about where the player is.
var _told := {}
var _problem := ""
# Whether the mod brings something that only the next start takes in.
var _stale := false
# What the mod or DefiladeSE wrote into the log as an error while it was loaded. It can run without
# one of its parts, and nothing else would say so.
var _errors := []
var _late := []
var _partly := []
var _remains := []
# Remembers how things were before the other mods, to tell what one left behind.
var _taken
var _looked := false
var _taking := false
## Until when (`Time.get_ticks_msec`) some mods may be out that come right back. Whoever looks at what
## runs waits for that, but never longer, whatever goes wrong here.
var sorting_until := 0
# Mods that are on and couldn't start, with the reason.
var _failed := {}
var _known := {}
# All that run, in the order in which they were started.
var _order := []
# When a mod left or was started anew, by id: those that had come after it and went on running. If one
# of them changes the same thing, the first has put back what it once found there, over the other's.
var _past := {}
# Ids of the mods that left something behind and run again. Another round would only add to it.
var _messy := []
# When each mod was started, by the object that DefiladeSE makes for it. Empty until all are.
var _started := {}
# The nodes that a mod put into the game while it was loaded.
var _made := {}
# Those that turned up in the moment after. Mods often leave adding to the end of a frame.
var _after := {}
var _next_show := 0
# What could not be written yet, by file.
var _unsaved := {}
# The process of a battle that the game has started ahead, and what the mods were like then. -1 before
# the first look: one that is there by then has read the mods before they were loaded again.
var _ahead := -1
var _ahead_mods := 0
# When such a process was sent away, for the last few.
var _renewed := []

func _mod_init(api) -> void:
	_api = api
	_se = api.get_se()
	process_mode = Node.PROCESS_MODE_ALWAYS
	# What was asked before this game, or before a reload, isn't done any more.
	var asked := _read(REQUEST)
	_last = int(asked.get("number", 0))
	_last_page = int(_read(PAGE_REQUEST).get("number", 0))
	_api.on("manager_show", _on_show)
	if DisplayServer.get_name() == "headless":
		_same_order()
		return
	_problem = _changed()
	_tell_where()
	# After a reload from the F9 menu the order is the usual one again, but what stayed behind stays.
	var before := _read(LATE)
	_partly = before.get("partly", [])
	_remains = before.get("remains", [])
	_messy = before.get("messy", [])
	_held = before.get("held", [])
	_note()
	_se.mods_changed.connect(_look_for_late)
	# Asked for a moment before a reload from the F9 menu. Nobody should wait for that in vain.
	if int(_read(ANSWER).get("number", 0)) != _last or not _read(ANSWER).has("problem"):
		var given_back = asked.get("release")
		for id in given_back if given_back is Array else []:
			_release(str(id))
		_save(ANSWER, {"number": _last, "problem": "Defilade reloaded its mods in the middle of that. Look at the list, and try again if it is needed."})
	var script = _api.load_script("taken.gd")
	if script:
		_taken = script.new(_se)
		_taken.begin()

func _exit_tree() -> void:
	if _taken:
		_taken.let_go()

func _process(_delta: float) -> void:
	var now := Time.get_ticks_msec()
	for file in _unsaved.keys():
		_save(file, _unsaved[file])
	# Battles can run in a process of their own, which reads the mods when it starts.
	if DisplayServer.get_name() == "headless":
		return
	_renew_ahead(now)
	if now < _next or _taking:
		return
	_next = now + POLL_MS
	# The mods can start before the game's main object is complete.
	if _taken and not _looked:
		_looked = true
		_taken.note(_others())
	_tell_where()
	_page()
	if _news and now >= _next_show:
		_next_show = now + SHOW_MS
		_write_shown()
	var request := _read(REQUEST)
	var number := int(request.get("number", 0))
	if number == _last or number == 0:
		return
	_last = number
	# Comes with whatever is asked next, so that it can't get lost.
	var done = request.get("release")
	for id in done if done is Array else []:
		_release(str(id))
	if request.get("do") in ["unload", "arrange"]:
		var out = request.get("out")
		var back = request.get("back")
		_take_out(out if out is Array else [str(request.get("id", ""))], back if back is Array else [], number)
		return
	_stale = false
	_errors = []
	var problem := _handle(request, number)
	_save(ANSWER, {"number": number, "problem": problem, "later": _stale, "errors": _errors.slice(0, 5)})

# While the player still chooses a battle, Defilade can already start the process that will run it. That
# one has read the mods and their settings by then, so a change after that would be missing in the
# battle. The game has its own way to send such a process away, for its own settings, and starts
# another one. If an update takes that away, nothing happens here.
func _renew_ahead(now: int) -> void:
	var split = load(SPLIT).get("i") if ResourceLoader.exists(SPLIT) else null
	var ahead = split.get("ahead") if is_instance_valid(split) else null
	var process = ahead.get("pid") if is_instance_valid(ahead) else null
	if not process is int or process <= 0 or not ahead.has_method("let_go"):
		_ahead = 0
		return
	var mods := [_se.mod_order]
	for part in ["mod_settings", "disabled_mods"]:
		mods.append(_se.config.get(part))
	for id in _se.mods:
		var api = _se.mods[id].get("api")
		mods.append([id, _se.mods[id].get("status"), api.get_instance_id() if is_instance_valid(api) else 0])
	var like := mods.hash()
	if process != _ahead and _ahead != -1:
		_ahead = process
		_ahead_mods = like
	elif like != _ahead_mods or _ahead == -1:
		_ahead = 0
		ahead.let_go("the mods or their settings changed")
		# A mod may change something all the time. Then the battle gets its process only when it starts.
		_renewed = _renewed.filter(func(at): return now - at < 30000) + [now]
		if _renewed.size() > 3:
			ahead.set("_spent", true)

# A mod that is switched off and on again in the F9 menu also comes last from then on.
func _look_for_late() -> void:
	var now := {}
	for id in _se.mods:
		var record = _se.mods[id]
		if record.get("status") == "loaded" and is_instance_valid(record.get("api")):
			now[id] = record.api.get_instance_id()
	var before := _late.duplicate()
	_late = _late.filter(func(id): return id in now)
	for id in now if not _started.is_empty() else {}:
		if _started.get(id) != now[id]:
			_late.erase(id)
			_late.append(id)
	var order: Array = _se.mod_order.filter(func(id): return id in now and not id in _late) + _late
	for i in _order.size():
		if now.get(_order[i]) != _started.get(_order[i]):
			var stayed := _order.slice(i + 1).filter(func(id): return now.get(id) == _started.get(id))
			var known_past: Array = _past.get_or_add(_order[i], [])
			known_past.append_array(stayed.filter(func(id): return not id in known_past))
	# Others read there who comes after whom.
	var next := order.duplicate()
	_se.mod_order.assign(_se.mod_order.map(func(id): return next.pop_front() if id in now else id))
	_started = now
	# By id, with the name. Before the first look nobody knows what is there.
	var known := {}
	for id in _se.mods:
		known[id] = str(_se.mods[id].get("manifest", {}).get("name", id)) if id in now else ""
	var failed := {}
	for id in _se.mods:
		if _se.mods[id].get("status") == "error":
			failed[id] = _why(str(_se.mods[id].get("error", "")))
	if _late != before or order != _order or failed != _failed or known != _known:
		_order = order
		_failed = failed
		_known = known
		_note()

# The manager or a virus scanner can be in the way for a moment. Then the next frame tries again.
func _save(file: String, data: Dictionary) -> void:
	if _api.save_json(file, data):
		_unsaved.erase(file)
	else:
		_unsaved[file] = data

func _note() -> void:
	_save(LATE, {"late": _late, "partly": _partly, "remains": _remains, "held": _held, "failed": _failed, "known": _known,
			"order": _order, "past": _past, "messy": _messy})

# So that the manager can say beforehand why something has to wait. Written only when it changes.
func _tell_where() -> void:
	var where := {"problem": _problem, "busy": "" if _problem != "" else _in_battle(), "lobby": _problem == "" and _in_lobby()}
	if where != _told:
		_told = where
		_save(STATE, where)

func _handle(request: Dictionary, number: int) -> String:
	var id := str(request.get("id", ""))
	if not request.get("do") in ["hold", "load"]:
		return ""
	var why := _busy()
	if why == "" and request.get("do") == "hold":
		_hold(id)
	elif why == "":
		# A large mod can stop the game for longer than the manager waits for a sign of life.
		_save(ANSWER, {"number": number, "begun": true})
		why = _load(id, str(request.get("folder", "")))
	return why

func _read(name_of_file: String) -> Dictionary:
	# Quiet about a file that is being written right now: the next look finds it whole.
	var json := JSON.new()
	var file: String = _api.resolve_path(name_of_file)
	if not FileAccess.file_exists(file) or json.parse(FileAccess.get_file_as_string(file)) != OK:
		return {}
	return json.data if json.data is Dictionary else {}

# Everything this relies on, looked up by name, because an update can take any of it away. A
# release build says nothing about a name that isn't there. "" if all is there.
func _changed() -> String:
	var loader := ["_load_single_mod", "unload_mod", "save_config", "is_in_match", "is_online_mp"].all(func(n): return _se.has_method(n))
	loader = loader and _se.get("mods") is Dictionary and _se.get("mod_order") is Array
	loader = loader and _se.get("mod_search_dirs") is Array and _se.get("config") is Dictionary and _se.has_signal("mods_changed")
	if not loader:
		return "This version of DefiladeSE can't load a single mod. Restart Defilade to use it."
	var script = load(LOBBY) if ResourceLoader.exists(LOBBY) else null
	var names: Array = script.get_script_property_list().map(func(p): return p.name) if script is Script else []
	if not script is Script or not "i" in script or not "lobby" in names or not "state" in names:
		return "Defilade was updated, and this can't tell any more whether a match has begun. Restart Defilade to use the mod."
	return ""

func _busy() -> String:
	var changed := _changed()
	return changed if changed != "" else _in_battle()

func _in_battle() -> String:
	if _api.is_in_match():
		return "Go to Defilade's main menu first. In a battle, only some units would get the change."
	if _api.is_online_mp() or _has_begun():
		return "The match has already begun. This works again after it, or in the next lobby before the start."
	return ""

# DefiladeSE only knows about a match that is under way. From the moment the host starts it,
# every player's game builds the map, and the host's starts a process that reads the mods.
func _has_begun() -> bool:
	if not _in_lobby():
		return false
	var lobbies = load(LOBBY).get("i")
	# Anything else, also something that an update of the game brought, counts as begun.
	return not lobbies.get("lobby") is int or not lobbies.get("state") is String or lobbies.get("state") != "open"

func _in_lobby() -> bool:
	var lobbies = load(LOBBY).get("i")
	return is_instance_valid(lobbies) and not (lobbies.get("lobby") is int and lobbies.get("lobby") == 0)

# The host can start the match while the manager moves the files. The battle's own process then
# must not find a mod that isn't running here.
func _hold(id: String) -> void:
	var off = _se.config.get("disabled_mods")
	if not off is Array:
		off = []
		_se.config["disabled_mods"] = off
	if not id in off:
		off.append(id)
		_se.save_config()
		_held.append(id)
		_note()

# The manager gave up, and the files are where they were.
func _release(id: String) -> void:
	var known = _se.mods.get(id)
	if known is Dictionary and known.get("status") == "loaded":
		# It was only slower than the manager waited.
		_se.unload_mod(id)
		_se.mods.erase(id)
		_se.mod_order.erase(id)
		_free(_made.get(id, []))
		_made.erase(id)
		_late.erase(id)
		_note()
		_se.mods_changed.emit()
		_refresh_menu()
	var off = _se.config.get("disabled_mods")
	if id in _held and off is Array:
		off.erase(id)
		_se.save_config()
		_held.erase(id)
		_note()

# "" if the mod runs now, or why it doesn't.
func _load(id: String, folder: String) -> String:
	var dir := ""
	var manifest := {}
	# Only a plain name. Godot's own check for that also refuses "%", which a folder may have.
	var plain := folder != "" and not folder.begins_with(".") and not "/" in folder and not "\\" in folder and not ":" in folder
	# Both mods folders can have one of that name, with different mods in them.
	for root in _se.mod_search_dirs if plain else []:
		var file := str(root).path_join(folder).path_join("mod.json")
		var json := JSON.new()
		if FileAccess.file_exists(file) and json.parse(FileAccess.get_file_as_string(file).trim_prefix("\ufeff")) == OK \
				and json.data is Dictionary and str(json.data.get("id", folder)) == id:
			dir = file.get_base_dir()
			manifest = json.data
			break
	var known = _se.mods.get(id)
	if known is Dictionary and known.get("status") == "loaded":
		return "It is already running." if known.get("dir") == dir else "Another mod with the same id is running."
	if dir == "":
		return "Its files can't be read."
	var why := _start(id, dir, manifest)
	if why == "":
		_look_after([id])
		_say("%s is on now." % _se.mods[id].manifest.name)
	else:
		_se.mods.erase(id)
		_se.mod_order.erase(id)
	_se.mods_changed.emit()
	_refresh_menu()
	return why

# The same without telling anybody, so that several can start in one go.
func _start(id: String, dir: String, manifest: Dictionary) -> String:
	# What DefiladeSE fills in itself when it looks for mods.
	manifest.merge({"id": id, "name": id, "version": "0.1.0", "author": "Unknown", "description": "", "priority": 100, "depends": [], "entry": "main.gd"})
	var record := {"id": id, "dir": dir, "manifest": manifest, "status": "pending", "error": "", "script": null, "instance": null, "api": null, "nodes": []}
	_se.mods[id] = record
	_se.mod_order.erase(id)
	_se.mod_order.append(id)
	_forget(dir)
	if _taken:
		_taken.note(_others())
	var there := _nodes()
	if _se.has_signal("log_added"):
		_se.log_added.connect(_hear)
	# The manager's report goes by this line: what the log says about an earlier try is over.
	_api.log_info("Starting mod: " + id)
	_se._load_single_mod(record)
	if _se.has_signal("log_added"):
		_se.log_added.disconnect(_hear)
	_errors = _errors.map(func(e): return e.replace(dir + "/", ""))
	_made[id] = _new_nodes(there)
	if record["status"] == "loaded":
		_refresh(dir, manifest.get("packs"))
		_late.erase(id)
		_late.append(id)
		_partly.erase(id)
		if _stale:
			_partly.append(id)
		_held.erase(id)
		_note()
		# Otherwise it would be off again after a reload, and in a battle's own process.
		var off = _se.config.get("disabled_mods")
		if off is Array and id in off:
			off.erase(id)
			_se.save_config()
		return ""
	_se.unload_mod(id)
	_free(_not_the_games(_made[id]))
	_made.erase(id)
	return _why(str(record["error"]))

# The game can add something in the same moment. So these are never freed, only named if they stay
# (`_still_there`).
func _look_after(ids: Array) -> void:
	var there := _nodes()
	for id in ids:
		_after.erase(id)
	await get_tree().process_frame
	await get_tree().process_frame
	var made := _not_the_games(_new_nodes(there))
	made = made.filter(func(number):
		var parent = instance_from_id(number).get_parent()
		return parent == null or not parent.get_instance_id() in made)
	for id in ids:
		_after[id] = made

# Only what surely belongs to the mod: it names it, or it lies beside the game's own main object.
func _still_there(id: String, texts: Array) -> Array:
	var left := []
	for number in _after.get(id, []):
		var node = instance_from_id(number)
		if node is Node and node.is_inside_tree() and not node.is_queued_for_deletion() \
				and (node.get_parent() == get_tree().root or texts.any(func(t): return "\"%s\"" % node.name in t)):
			left.append(node.get_class() if str(node.name).begins_with("@") else str(node.name))
	_after.erase(id)
	return left

# Godot keeps scripts and some other files that it loaded once. Without this, an update that comes
# into the running game would go on with parts of the version before. What still uses the old ones
# keeps them, under no name.
func _forget(dir: String) -> void:
	for file in DirAccess.get_files_at(dir):
		var path := dir.path_join(file)
		if ResourceLoader.has_cached(path):
			var old := ResourceLoader.get_cached_ref(path)
			if old:
				old.resource_path = ""
	for folder in DirAccess.get_directories_at(dir):
		_forget(dir.path_join(folder))

func _hear(entry) -> void:
	var text := str(entry)
	if "[ERROR]" in text:
		_errors.append(text.get_slice("[ERROR]", 1).strip_edges())

# What DefiladeSE noted, with what the player can do about it.
func _why(error: String) -> String:
	var last := error.get_slice(": ", error.get_slice_count(": ") - 1)
	if error.begins_with("Missing or inactive dependency"):
		var needed = _se.mods.get(last)
		return "It needs %s, which isn't running. Load that first." % str(needed.manifest.get("name", last) if needed is Dictionary else last)
	if error.begins_with("Failed to mount pack"):
		return "Its file %s can't be opened. Download the mod again." % last
	if error.begins_with("Failed to compile "):
		return "DefiladeSE can't read its script %s. A restart won't change that, so look for a newer version of the mod." % error.trim_prefix("Failed to compile ")
	return "DefiladeSE couldn't load it: %s" % error

# In the game, because the player may be back there before the manager has finished.
func _say(text: String) -> void:
	if _se.has_method("show_toast"):
		_se.show_toast("Mod manager", text, "info", 4.0)

func _free(nodes: Array) -> void:
	for number in nodes:
		var node = instance_from_id(number)
		if is_instance_valid(node) and not node.is_queued_for_deletion():
			node.queue_free()

# A battle in a process of its own starts all mods anew. Those that came late in the window have
# to come last here too, or two that change the same thing would end up differently. This mod
# is the first, and DefiladeSE holds on to its list of switched off mods while it goes through
# the others. So the late ones are on that list until then, but not in the settings, which
# another mod could save meanwhile.
func _same_order() -> void:
	var late = _read(LATE).get("late")
	var list = _se.config.get("disabled_mods")
	if not late is Array or not list is Array or not _se.has_method("_load_single_mod"):
		return
	late = late.filter(func(id): return id is String and not id in list)
	if late.is_empty():
		return
	_se.config["disabled_mods"] = list.duplicate()
	list.append_array(late)
	# From 1.3.0 on, DefiladeSE has read that list by now and goes by what it noted for each mod.
	for id in late:
		var record = _se.mods.get(id)
		if record is Dictionary and record.get("status") == "pending":
			record["status"] = "disabled"
	_se.mods_changed.connect(_load_late.bind(late), CONNECT_ONE_SHOT)

func _load_late(late: Array) -> void:
	# All of them first, because a mod can ask which others there are.
	for id in late:
		var record = _se.mods.get(id)
		if record is Dictionary and record.get("status") == "disabled":
			record["status"] = "pending"
	for id in late:
		var record = _se.mods.get(id)
		if record is Dictionary and record.get("status") == "pending":
			_se.mod_order.erase(id)
			_se.mod_order.append(id)
			_se._load_single_mod(record)

# Takes mods out of the running game, in this order. Each cleans up after itself, DefiladeSE removes
# what it knows of, and then `taken.gd` looks for what is left. Battles are over by then, and with
# them most of what mods change.
#
# Those in `back` start again right after that, in the order given. That is how mods get the order of a
# normal start: a mod that changes the same thing as others takes along those that came after it, so
# that each puts back what it found, and then all of them go in as they belong.
func _take_out(out: Array, back: Array, number: int) -> void:
	var problem := _busy()
	out = out.map(func(id): return str(id))
	back = back.map(func(id): return str(id)).filter(func(id): return id in out)
	for id in out if problem == "" else []:
		problem = _still_needed(id, out)
		if problem != "":
			break
	var runs := func(id) -> bool: return _se.mods.has(id) and _se.mods[id].get("status") == "loaded"
	if problem == "" and not back.all(runs):
		problem = "Other mods run by now. Try again."
	if problem != "":
		_save(ANSWER, {"number": number, "problem": problem, "left": []})
		return
	_taking = true
	_save(ANSWER, {"number": number, "begun": true})
	var off := out.filter(func(id): return not id in back)
	var titles := off.map(func(id): return _title(id) if _se.mods.has(id) else "").filter(func(t): return t != "")
	# Off until the manager has moved it, in case a match starts in between.
	for id in off:
		if _se.mods.has(id):
			_hold(id)
	# And a battle's own process that starts now has the others in their new order.
	if not back.is_empty():
		_late = _late.filter(func(id): return not id in out) + back
		_note()
	_stale = false
	_errors = []
	sorting_until = 0 if back.is_empty() else Time.get_ticks_msec() + 10000
	var before: Dictionary = _taken.now() if _taken and not back.is_empty() else {}
	var dirs := {}
	var left := []
	var left_by := {}
	for id in out:
		if not runs.call(id):
			# One that is on but couldn't start. There is nothing to clean up, and it goes off like any other.
			_se.mods.erase(id)
			_se.mod_order.erase(id)
			continue
		dirs[id] = str(_se.mods[id].dir)
		left_by[id] = await _take(id)
		if id in off:
			_partly.erase(id)
			left.append_array(left_by[id].filter(func(what): return not what in left))
			if not left_by[id].is_empty() and not titles[0] in _remains:
				_remains.append(titles[0])
	# In one go, as at the start of the game. What they do at the end of the frame then comes in order, too.
	var started := []
	for id in back:
		var known := _manifest(dirs[id])
		var partly: bool = id in _partly
		_start(id, dirs[id], known)
		if partly and not id in _partly:
			_partly.append(id)
		started.append(id)
	if not back.is_empty():
		await _look_after(started)
	sorting_until = 0
	_se.mods_changed.emit()
	_refresh_menu()
	# What it left and has now set again, to the same as before, is as it would be without all this.
	var again: Dictionary = _taken.now() if _taken and not back.is_empty() else {}
	for id in back:
		if left_by[id].any(func(what): return not again.has(what) or again[what] != before.get(what)):
			_messy.append(id)
			if not _title(id) in _remains:
				_remains.append(_title(id))
	_note()
	if not titles.is_empty():
		_say("%s is out." % titles[0])
	elif not back.is_empty():
		_say("Your mods are in their usual order again.")
	_save(ANSWER, {"number": number, "problem": "", "left": left})
	_taking = false

func _title(id: String) -> String:
	return str(_se.mods[id].get("manifest", {}).get("name", id)) if _se.mods.has(id) else id

func _manifest(dir: String) -> Dictionary:
	var json := JSON.new()
	var good := json.parse(FileAccess.get_file_as_string(dir.path_join("mod.json")).trim_prefix("\ufeff")) == OK
	return json.data if good and json.data is Dictionary else {}

func _still_needed(id: String, out: Array) -> String:
	for other in _se.mods:
		var needs = _se.mods[other].get("manifest", {}).get("depends")
		if not other in out and _se.mods[other].get("status") == "loaded" and needs is Array and id in needs:
			return "%s needs it. Take that out first." % _title(other)
	return ""

# Returns what it left behind.
func _take(id: String) -> Array:
	var known: Dictionary = _se.mods[id]
	var texts := []
	_scripts_of(str(known.dir), texts)
	var left := []
	# Godot can't take a pack away again.
	var packs = known.get("manifest", {}).get("packs")
	if packs is Array and not packs.is_empty() or texts.any(func(t): return "load_resource_pack" in t or "mount_pack" in t):
		left.append("files that take the place of the game's")
	var own: Array = known.get("nodes", []).duplicate()
	known = {}
	var was: Dictionary = _taken.now() if _taken else {}
	var there := _nodes()
	_se.unload_mod(id)
	_se.mods.erase(id)
	# Mods made from the same example often share a file.
	var others := _others()
	if _taken:
		_taken.put_back(texts, others)
	# They are only deleted at the end of the frame, and would work on until then.
	for node in own:
		if is_instance_valid(node):
			node.process_mode = Node.PROCESS_MODE_DISABLED
	# Some mods build their things anew while they clean up.
	var made: Array = _made.get(id, [])
	made.append_array(_not_the_games(_new_nodes(there)))
	_made.erase(id)
	_se.mod_order.erase(id)
	# What was freed is gone at the end of a frame, and mods may finish something in the next.
	for i in 5:
		await get_tree().process_frame
	# Nobody else can have made these, so they go too.
	_free(made)
	await get_tree().process_frame
	if _taken:
		left.append_array(_taken.left(texts, others, was))
	else:
		left.append("something this couldn't check")
	for what in _still_there(id, texts):
		if not what in left:
			left.append(what)
	return left

# Everything outside DefiladeSE, which looks after its own.
func _nodes(from: Node = get_tree().root, into := {}) -> Dictionary:
	if from != _se:
		into[from.get_instance_id()] = true
		for child in from.get_children(true):
			_nodes(child, into)
	return into

func _new_nodes(before: Dictionary) -> Array:
	return _nodes().keys().filter(func(n): return not before.has(n))

# A mod that replaced something of the game may build it again while it cleans up, such as a menu.
# Without that, the player would have none. So what has a script or a scene of the game stays, and
# everything under it.
func _not_the_games(nodes: Array) -> Array:
	return nodes.filter(func(number):
		var node = instance_from_id(number)
		while node is Node:
			var script = node.get_script()
			if node.scene_file_path.begins_with("res://") or (script is Script and script.resource_path.begins_with("res://")):
				return false
			node = node.get_parent()
			if node != null and not node.get_instance_id() in nodes:
				break
		return true)

# Everything in the scripts of the mods that run, one text for each script, mod by mod.
func _others() -> Array:
	var mods := []
	for other in _se.mods.values():
		if other.get("status") == "loaded" and other.get("api") != _api:
			var texts := []
			_scripts_of(str(other.get("dir", "")), texts)
			mods.append(texts)
	return mods

func _scripts_of(dir: String, texts: Array) -> void:
	for file in DirAccess.get_files_at(dir):
		if file.get_extension() == "gd":
			texts.append(FileAccess.get_file_as_string(dir.path_join(file)))
	for folder in DirAccess.get_directories_at(dir):
		_scripts_of(dir.path_join(folder), texts)

func _refresh_menu() -> void:
	var menu = _se.get("_mod_menu")
	if is_instance_valid(menu) and menu.has_method("refresh_all"):
		menu.refresh_all()

# What the game loaded before the mod's packs came stays as it was, although the battle's own
# process finds the new files. So those are loaded again, into the same objects, and whatever
# uses them changes at once. Not scripts: that would reset what the game keeps in them, and
# objects that already run would mix old and new.
func _refresh(dir: String, packs) -> void:
	var until := Time.get_ticks_msec() + REFRESH_MS
	var seen := {}
	for pack in packs if packs is Array else []:
		var zip := ZIPReader.new()
		if zip.open(dir.path_join(str(pack))) != OK:
			_stale = true # A .pck, which can't be looked into.
			continue
		for inside in zip.get_files():
			var path := "res://" + inside.trim_suffix(".remap").trim_suffix(".import")
			if path.ends_with(".gdc"):
				path = path.trim_suffix("c")
			if seen.has(path) or not ResourceLoader.has_cached(path):
				continue
			seen[path] = true
			var old := ResourceLoader.get_cached_ref(path)
			if old == null:
				continue
			if old is Script or Time.get_ticks_msec() > until:
				_stale = true
			elif ResourceLoader.load(path, "", ResourceLoader.CACHE_MODE_REPLACE) != old:
				_stale = true
		zip.close()

# A setting goes the same way as from the F9 menu, so a mod can't tell the two apart.
func _page() -> void:
	var asked := _read(PAGE_REQUEST)
	var number := int(asked.get("number", 0))
	if number == _last_page or number == 0:
		return
	_last_page = number
	# If a mod's own function fails, this one still goes on, so the manager gets its answer.
	_save(PAGE_ANSWER, {"number": number, "problem": _do(asked)})

func _do(asked: Dictionary) -> String:
	var id := str(asked.get("mod", ""))
	var key := str(asked.get("key", ""))
	var record = _se.mods.get(id) if _se.get("mods") is Dictionary else null
	var runs: bool = record is Dictionary and record.get("status") == "loaded"
	match str(asked.get("do", "")):
		"set":
			if not _se.has_method("set_setting"):
				return "This version of DefiladeSE can't change settings from outside. Use its F9 menu."
			var value = asked.get("value")
			# JSON knows only one kind of number.
			if asked.get("kind") == "int":
				value = int(value)
			_se.set_setting(id, key, value)
			return ""
		"action":
			if not runs:
				return "The mod isn't running."
			var all = _se.get("registered_settings")
			for spec in all.get(id, []) if all is Dictionary else []:
				var done = spec.get("callback")
				if spec.get("key") == key and spec.get("type") == "action" and done is Callable and done.is_valid():
					done.call(true)
					return ""
			return "The mod doesn't have that button right now."
		"press":
			if not runs:
				return "The mod isn't running."
			_api.emit("manager_pressed", {"mod": id, "button": key, "row": str(asked.get("row", ""))})
			return ""
	return "This isn't something the manager can ask for."

func _on_show(said) -> void:
	if not said is Dictionary or not said.get("values") is Dictionary or not said.get("mod") is String:
		return
	# A copy, because the mod may go on changing its own.
	_shown.get_or_add(said.mod, {}).merge(said.values.duplicate(true), true)
	_news = true

func _write_shown() -> void:
	_news = false
	var text := JSON.stringify(_shown)
	if text.length() > MOST_SHOWN:
		push_warning("A mod sent too much to its page in the manager, so nothing new is shown there.")
		return
	# Put in place whole, because the manager can look at any moment.
	var file: String = _api.resolve_path(SHOWN)
	var out := FileAccess.open(file + ".tmp", FileAccess.WRITE)
	if out == null:
		return
	out.store_string(text)
	out.close()
	DirAccess.rename_absolute(file + ".tmp", file)
