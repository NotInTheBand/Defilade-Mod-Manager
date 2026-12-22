extends Node

# Prototype. Loads the mods being worked on with checks added to their scripts by weave.mjs,
# and writes what the checks find to watch.jsonl. The files of those mods aren't changed.
# Does nothing in an online game.

var _api
var _se: Node
var _watch: Watch
var _woven: Dictionary

func _mod_init(api) -> void:
	_api = api
	_se = api.get_se()
	_woven = api.load_json("woven.json", {})
	if _woven.is_empty() or api.is_online_mp():
		return
	_watch = Watch.new(_woven["sites"], api.mod_dir.path_join("watch.jsonl"))
	_watch.builtins = api.load_json("builtins.json", {})
	Engine.set_meta(&"dmm_watch", _watch)
	# DefiladeSE holds on to this list while it loads the mods, so it skips ours.
	var off: Array = _se.config["disabled_mods"]
	for id in _woven["mods"]:
		if not id in off:
			off.append(id)
			_load.call_deferred(id)

# The same steps as DefiladeSE's own _load_single_mod.
func _load(id: String) -> void:
	_se.config["disabled_mods"].erase(id)
	var record: Dictionary = _se.mods.get(id, {})
	if record.is_empty():
		return
	var api = _api_for(id, record)
	record["api"] = api
	for pack in record["manifest"].get("packs", []):
		api.mount_pack(str(pack), true)
	var script = api.load_script(str(record["manifest"]["entry"]))
	if script == null:
		record["status"] = "error"
		record["error"] = "Failed to compile"
		return
	var node = script.new()
	record["script"] = script
	record["instance"] = node
	if node is Node:
		node.name = "Mod_" + id
		_se.add_child(node)
		record["nodes"].append(node)
	if node.has_method("_mod_init"):
		node.call("_mod_init", api)
	if node.has_method("_mod_ready"):
		node.call_deferred("_mod_ready", api)
	record["status"] = "loaded"
	_se.log_msg("INFO", "DefiladeSE", "Loaded mod, watched: %s" % id)

# DefiladeSE's own API, except that a mod's other scripts get their checks too.
func _api_for(id: String, record: Dictionary):
	var script := GDScript.new()
	script.source_code = _se._api_script.source_code.replace("func load_script(", "func _plain_load_script(") + """
var __woven := {}
func load_script(path: String) -> GDScript:
	if not __woven.has(path):
		return _plain_load_script(path)
	var made := GDScript.new()
	made.source_code = __woven[path]
	if made.reload(false) == OK:
		return made
	log_warn("Not watched, because the checks didn't fit: " + path)
	return _plain_load_script(path)
"""
	script.reload(false)
	var api = script.new(_se, id, record["dir"], record["manifest"])
	api.__woven = _woven["mods"][id]
	return api

func _exit_tree() -> void:
	if _watch:
		_watch.finish()


# Not freed: scripts still point to it while the game closes.
class Watch extends Object:
	const TIMES := 3
	const OFTEN := 2000
	const SKIP := 20

	# What Array, Dictionary, Vector3 and so on can do, with how many arguments.
	var builtins := {}
	var _sites: Array
	var _file: FileAccess
	var _told := {}
	var _arguments := {}
	var _lock := Mutex.new()

	func _init(sites: Array, path: String) -> void:
		_sites = sites
		_file = FileAccess.open(path, FileAccess.WRITE)
		for s in _sites:
			if s.get("last") is Array:
				s["last"][1] = StringName(s["last"][1]) if s["last"][1] is String else int(s["last"][1])

	func ran(site: int) -> void:
		var s: Dictionary = _sites[site]
		if not s.has("times"):
			s["times"] = 0
		s["times"] += 1

	func at(site: int, root: Variant, values: Array) -> void:
		var s: Dictionary = _sites[site]
		if s.has("done"):
			return
		# A line that was fine this often is only looked at now and then, to keep the game playable.
		var passes: int = s.get("passes", 0)
		s["passes"] = passes + 1
		if passes > OFTEN and passes % SKIP:
			return
		var on: Variant = root
		var name: String = s["root"]
		for step in s["steps"]:
			if not _there(site, on, name):
				return
			match step[0]:
				"prop":
					if on is Object and not step[1] in on:
						return _known(site, on, name, StringName(step[1]))
					if on is Dictionary and not on.has(step[1]):
						return _tell(site, "error", "%s has no \"%s\"" % [name, step[1]])
					if not (on is Object or on is Dictionary):
						return
					on = on.get(step[1])
					name += "." + step[1]
				"index":
					var key: Variant = values[int(step[1])]
					if not _in_range(site, on, name, key):
						return
					on = on[key]
					name += "[%s]" % step[2]
				"call":
					if not on is Object or not on.has_method(step[1]):
						return
					on = on.call(step[1])
					name += ".%s()" % step[1]
		if s["last"] == null or not _there(site, on, name):
			return
		var last: Array = s["last"]
		match last[0]:
			"prop":
				if on is Object and not last[1] in on:
					_known(site, on, name, last[1])
				elif on is Dictionary and not on.has(last[1]) and not on.has(String(last[1])):
					_tell(site, "error", "%s has no \"%s\"" % [name, last[1]])
			"index":
				_in_range(site, on, name, values[last[1]])
			"call", "call_named":
				if on is Object:
					_can_call(site, on, name, last[1], int(last[2]))
				elif last[0] == "call":
					_builtin(site, on, name, String(last[1]), int(last[2]))
			"get_named":
				if on is Object and not last[1] in on:
					_tell(site, "warn", "%s (%s) has no \"%s\", so this gives null%s" % [name, _what(on), last[1], _near(on, last[1])])
			"set_named":
				if on is Object and not last[1] in on:
					_tell(site, "error", "%s (%s) has no \"%s\", so nothing is set%s" % [name, _what(on), last[1], _near(on, last[1])])
			"get_game", "set_game":
				var game = on.get_game() if on is Object and on.has_method("get_game") else null
				if game and not last[1] in game:
					_tell(site, "error" if last[0] == "set_game" else "warn", "The game has no \"%s\"%s" % [last[1], _near(game, last[1])])

	# False when there is nothing to look at.
	func _there(site: int, on: Variant, name: String) -> bool:
		# A freed object also equals null in a release build.
		if on == null and str(on) != "<Freed Object>":
			if not _sites[site]["guarded"]:
				_tell(site, "error", "%s is null, so this line does nothing" % name)
			return false
		if typeof(on) == TYPE_OBJECT and not is_instance_valid(on):
			if not _sites[site]["guarded"]:
				_tell(site, "error", "%s is gone (freed). The released game can crash here" % name)
			return false
		return true

	func _in_range(site: int, on: Variant, name: String, key: Variant) -> bool:
		if not _there(site, on, name):
			return false
		var fits := true
		if on is Dictionary:
			fits = on.has(key)
		elif typeof(on) >= TYPE_ARRAY:
			fits = key is int and key < on.size() and key >= -on.size()
		else:
			return false
		if not fits and not _sites[site]["guarded"]:
			_tell(site, "error", "%s has no [%s]%s" % [name, str(key), "" if on is Dictionary else ", it holds %d" % on.size()])
		return fits

	func _known(site: int, on: Object, name: String, wanted: StringName) -> void:
		if _sites[site].get("asked", false) or on.has_method(wanted) or on.has_signal(wanted):
			return
		var script: Script = on.get_script()
		while script:
			if script.get_script_constant_map().has(wanted):
				return
			script = script.get_base_script()
		_tell(site, "error", "%s (%s) has no \"%s\"%s" % [name, _what(on), wanted, _near(on, wanted)])

	func _can_call(site: int, on: Object, name: String, method: StringName, given: int) -> void:
		if not on.has_method(method):
			if on is Script and method == &"new" or _sites[site].get("asked", false):
				return
			_tell(site, "error", "%s (%s) has no %s(), so this call does nothing%s" % [name, _what(on), method, _near(on, method)])
			return
		var key := [on.get_script(), on.get_class(), method]
		if not _arguments.has(key):
			_arguments[key] = [0, 999]
			for m in on.get_method_list():
				if m["name"] == String(method):
					var most: int = m["args"].size()
					var least := most - int(m["default_args"].size())
					_arguments[key] = [least, 999 if m["flags"] & METHOD_FLAG_VARARG else most]
					break
		var wants: Array = _arguments[key]
		if given < wants[0] or given > wants[1]:
			_tell(site, "error", "%s.%s() takes %s, but gets %d, so this call does nothing" % [name, method, _count(wants), given])

	func _builtin(site: int, on: Variant, name: String, method: String, given: int) -> void:
		var type := type_string(typeof(on))
		if not builtins.has(type):
			return
		if not builtins[type].has(method):
			_tell(site, "error", "%s (%s) has no %s(), so this call does nothing" % [name, type, method])
			return
		var wants: Array = builtins[type][method]
		if given < wants[0] or given > wants[1]:
			_tell(site, "error", "%s.%s() takes %s, but gets %d, so this call does nothing" % [name, method, _count(wants), given])

	func _count(wants: Array) -> String:
		return "%d" % wants[0] if wants[0] == wants[1] else "%d to %d" % wants

	func _what(on: Object) -> String:
		var script: Script = on.get_script()
		return script.resource_path if script and script.resource_path != "" else on.get_class()

	func _near(on: Object, wanted: String) -> String:
		var best := ""
		var score := 0.6
		for list in [on.get_property_list(), on.get_method_list()]:
			for p in list:
				var like: float = wanted.similarity(p["name"])
				if like > score:
					best = p["name"]
					score = like
		return ". Did you mean \"%s\"?" % best if best != "" else ""

	func _tell(site: int, level: String, text: String) -> void:
		var s: Dictionary = _sites[site]
		if _told.get(site, 0) >= TIMES:
			s["done"] = true
			return
		_told[site] = _told.get(site, 0) + 1
		if _told[site] > 1:
			return
		_write({"level": level, "mod": s["mod"], "file": s["file"], "line": int(s["line"]), "text": text})

	func _write(entry: Dictionary) -> void:
		_lock.lock()
		_file.store_line(JSON.stringify(entry))
		# At once, because a crash loses whatever is still in memory.
		_file.flush()
		_lock.unlock()

	func finish() -> void:
		for s in _sites:
			if s.has("ran") and not s.has("times"):
				_write({"level": "info", "mod": s["mod"], "file": s["file"], "line": int(s["line"]), "text": "%s never ran" % s["ran"]})
