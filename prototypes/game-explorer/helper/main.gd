extends Node

# Prototype. Writes down the names a mod can use in the game (reference.json), and answers
# questions from outside the game through two files: ask.json in, answer.json out.
# It uses only what Godot tells any mod about a script: names, types and constants. The
# game's code isn't available this way and isn't looked for.
# In an online game it answers nothing.

const POLL_S := 0.2
const MAX_TEXT := 200
const MAX_ITEMS := 60
const SCRIPTS := "res://scripts"

var _api
var _wait := 0.0
var _last_id = null
var _snapshot := {}
var _watched := []
var _samples: FileAccess
var _busy := false

func _mod_init(api) -> void:
	_api = api
	process_mode = Node.PROCESS_MODE_ALWAYS
	# A question left over from an earlier game isn't for this one.
	_last_id = _ask().get("id")
	# The game starts battles in processes of their own, which would answer as well.
	if DisplayServer.get_name() == "headless" and OS.get_environment("DMM_EXPLORER_TEST") == "":
		set_process(false)
		return
	var plan = _api.load_json("tour.json", {})
	if plan is Dictionary and plan.get("run", false):
		_tour.call_deferred(plan)

func _process(delta: float) -> void:
	_wait += delta
	if _wait < POLL_S:
		return
	_wait = 0.0
	if _api.is_online_mp():
		_stop_watching()
		return
	_sample()
	var ask := _ask()
	if _busy or ask.is_empty() or ask.get("id") == _last_id:
		return
	_last_id = ask.get("id")
	_busy = true
	var answer: Dictionary = await _reply(ask)
	_busy = false
	answer["id"] = _last_id
	_save("answer.json", answer)

func _ask() -> Dictionary:
	var ask = _api.load_json("ask.json", {})
	return ask if ask is Dictionary else {}

# Written beside the old file and then moved over it, so a reader never sees half of one.
func _save(name: String, data: Variant) -> void:
	var path: String = _api.mod_dir.path_join(name)
	var file := FileAccess.open(path + ".new", FileAccess.WRITE)
	if file == null:
		_api.log_error("Can't write " + path)
		return
	file.store_string(JSON.stringify(data, "\t", false))
	file.close()
	DirAccess.rename_absolute(path + ".new", path)

func _reply(ask: Dictionary) -> Dictionary:
	match str(ask.get("do", "")):
		"state":
			return {"ok": true, "value": _state()}
		"read":
			var found := _follow(ask.get("path", []))
			if not found["ok"]:
				return found
			return {"ok": true, "value": _describe(found["value"], int(ask.get("depth", 1)))}
		"set":
			return _put(ask.get("path", []), ask.get("value"))
		"tree":
			var from := _start(str(ask.get("from", "/root")))
			if not (from is Node):
				return {"ok": false, "error": "No such node"}
			return {"ok": true, "value": _tree(from, int(ask.get("depth", 6)))}
		"snapshot":
			var found := _follow(ask.get("path", []))
			if not found["ok"]:
				return found
			_snapshot = _flat(found["value"])
			return {"ok": true, "value": "%d values kept" % _snapshot.size()}
		"changes":
			var found := _follow(ask.get("path", []))
			if not found["ok"]:
				return found
			return {"ok": true, "value": _changes(_snapshot, _flat(found["value"]))}
		"watch":
			return _watch(ask.get("paths", []))
		"reference":
			return {"ok": true, "value": await _write_reference(bool(ask.get("all", false)))}
		"battle":
			return await _start_battle(ask.get("settings", {}), str(ask.get("map", "")))
		"picture":
			return await _picture(str(ask.get("name", "picture")))
	return {"ok": false, "error": "Unknown question"}

# --- Reading values ----------------------------------------------------------------------

# The first step is "game" (the game's main object), "menu" or a node's full path. Each step
# after it is a property, a key or a number in a list.
func _follow(path: Array) -> Dictionary:
	if path.is_empty():
		return {"ok": false, "error": "No path given"}
	var at: Variant = _start(str(path[0]))
	if at == null:
		return {"ok": false, "error": "Nothing called %s" % path[0]}
	for i in range(1, path.size()):
		var step: Variant = path[i]
		var missing := {"ok": false, "error": "%s has no %s" % [path[i - 1], step]}
		if at is Object:
			if not is_instance_valid(at) or not (str(step) in at):
				return missing
			at = at.get(str(step))
		elif at is Dictionary:
			var key: Variant = _key(at, step)
			if key == null:
				return missing
			at = at[key]
		elif typeof(at) >= TYPE_ARRAY:
			var index := int(step)
			if index < 0 or index >= at.size():
				return missing
			at = at[index]
		else:
			return missing
	return {"ok": true, "value": at}

func _start(name: String) -> Object:
	match name:
		"game":
			return _api.get_game()
		"menu":
			return _menu()
	return get_node_or_null(name) if name.begins_with("/") else null

# JSON turns every number into a float and every key into text.
func _key(from: Dictionary, step: Variant) -> Variant:
	for key in from:
		if str(key) == str(step) or (step is float and key is int and float(key) == step):
			return key
	return null

func _describe(value: Variant, depth: int) -> Variant:
	match typeof(value):
		TYPE_NIL, TYPE_BOOL, TYPE_INT:
			return value
		TYPE_FLOAT:
			return value if is_finite(value) else str(value)
		TYPE_STRING, TYPE_STRING_NAME, TYPE_NODE_PATH:
			return str(value).left(MAX_TEXT)
		TYPE_OBJECT:
			if not is_instance_valid(value):
				return "<freed>"
			var about := _name_of(value)
			if depth <= 0:
				return about
			var out := {"<object>": about}
			for name in _vars(value):
				out[name] = _describe(value.get(name), depth - 1)
			return out
		TYPE_DICTIONARY:
			if depth <= 0:
				return "<%d entries>" % value.size()
			var out := {}
			for key in value:
				if out.size() >= MAX_ITEMS:
					out["<more>"] = value.size() - MAX_ITEMS
					break
				out[str(key).left(MAX_TEXT)] = _describe(value[key], depth - 1)
			return out
	if typeof(value) >= TYPE_ARRAY:
		if depth <= 0:
			return "<%d items>" % value.size()
		var out := []
		for i in mini(value.size(), MAX_ITEMS):
			out.append(_describe(value[i], depth - 1))
		if value.size() > MAX_ITEMS:
			out.append("<%d more>" % (value.size() - MAX_ITEMS))
		return out
	return str(value).left(MAX_TEXT)

func _name_of(object: Object) -> String:
	var script = object.get_script()
	var kind: String = script.resource_path if script is Script and script.resource_path != "" else object.get_class()
	return "<%s %s>" % [object.name, kind] if object is Node else "<%s>" % kind

func _vars(object: Object) -> Array:
	var script = object.get_script()
	var list: Array = script.get_script_property_list() if script is Script else object.get_property_list()
	return list.filter(_is_value).map(func(p): return str(p["name"]))

func _is_value(property: Dictionary) -> bool:
	var headings := PROPERTY_USAGE_CATEGORY | PROPERTY_USAGE_GROUP | PROPERTY_USAGE_SUBGROUP
	return int(property["usage"]) & headings == 0

# One line per value, two levels down, for telling two moments apart.
func _flat(value: Variant) -> Dictionary:
	var out := {}
	_flatten("", _describe(value, 2), out)
	return out

func _flatten(at: String, value: Variant, out: Dictionary) -> void:
	if value is Dictionary:
		for key in value:
			_flatten(at + "/" + str(key), value[key], out)
	elif value is Array:
		for i in value.size():
			_flatten("%s/%d" % [at, i], value[i], out)
	else:
		out[at.trim_prefix("/")] = value

func _changes(before: Dictionary, after: Dictionary) -> Dictionary:
	var out := {}
	for key in after:
		if not before.has(key):
			out[key] = [null, after[key]]
		elif before[key] != after[key]:
			out[key] = [before[key], after[key]]
	for key in before:
		if not after.has(key):
			out[key] = [before[key], null]
	return out

# Nodes with their class and script. Children alike in both are counted after the first few,
# because a battle holds thousands.
func _tree(node: Node, depth: int) -> Dictionary:
	var script = node.get_script()
	var out := {"name": str(node.name), "class": node.get_class()}
	if script is Script and script.resource_path != "":
		out["script"] = script.resource_path
	if node.get_child_count() == 0:
		return out
	if depth <= 0:
		out["child_count"] = node.get_child_count()
		return out
	var seen := {}
	var children := []
	for child in node.get_children():
		var child_script = child.get_script()
		var kind: String = child_script.resource_path if child_script is Script else child.get_class()
		seen[kind] = int(seen.get(kind, 0)) + 1
		if seen[kind] <= 3 and children.size() < 300:
			children.append(_tree(child, depth - 1))
	out["children"] = children
	var more := {}
	for kind in seen:
		if seen[kind] > 3:
			more[kind] = seen[kind]
	if not more.is_empty():
		out["counts"] = more
	return out

func _put(path: Array, value: Variant) -> Dictionary:
	if path.size() < 2:
		return {"ok": false, "error": "No value named"}
	var last: String = str(path[-1])
	var owner := _follow(path.slice(0, -1))
	if not owner["ok"]:
		return owner
	var at: Variant = owner["value"]
	if not (at is Object) or not is_instance_valid(at) or not (last in at):
		return {"ok": false, "error": "%s has no %s" % [path[-2], last]}
	var before: Variant = at.get(last)
	if not (typeof(before) in [TYPE_BOOL, TYPE_INT, TYPE_FLOAT, TYPE_STRING]):
		return {"ok": false, "error": "Only numbers, text and switches can be set"}
	if (before is String) != (value is String) or (before is bool) != (value is bool):
		return {"ok": false, "error": "%s holds another kind of value" % last}
	at.set(last, type_convert(value, typeof(before)))
	return {"ok": true, "value": {"before": before, "after": at.get(last)}}

func _state() -> Dictionary:
	var game: Node = _api.get_game()
	var out := {
		"in_battle": _api.is_in_match(),
		"fps": Engine.get_frames_per_second(),
		"memory_mb": int(Performance.get_monitor(Performance.MEMORY_STATIC) / 1048576.0),
		"nodes": int(Performance.get_monitor(Performance.OBJECT_NODE_COUNT)),
		"orphans": int(Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT)),
		"mods": {},
	}
	for list in ["soldiers", "squads", "vehicles"]:
		var items = game.get(list) if game else null
		out[list] = items.size() if items is Array else 0
	var se: Node = _api.get_se()
	for id in se.mods:
		out["mods"][id] = se.mods[id]["status"]
	return out

# --- Watching values change --------------------------------------------------------------

func _watch(paths: Array) -> Dictionary:
	_stop_watching()
	if paths.is_empty():
		return {"ok": true, "value": "stopped"}
	for path in paths:
		var found := _follow(path)
		if not found["ok"]:
			return found
	_watched = paths
	_samples = FileAccess.open(_api.mod_dir.path_join("samples.csv"), FileAccess.WRITE)
	var names := PackedStringArray(["ms"])
	for path in paths:
		names.append("/".join(path.map(func(step): return str(int(step)) if step is float else str(step))))
	_samples.store_csv_line(names)
	return {"ok": true, "value": "watching %d" % paths.size()}

func _stop_watching() -> void:
	_watched = []
	_samples = null

func _sample() -> void:
	if _watched.is_empty():
		return
	var line := PackedStringArray([str(Time.get_ticks_msec())])
	for path in _watched:
		var found := _follow(path)
		line.append(str(_describe(found["value"], 0)) if found["ok"] else "")
	_samples.store_csv_line(line)
	_samples.flush()

# --- The reference -----------------------------------------------------------------------

# With `all` it also loads the scripts the game hasn't needed yet. Loading one sets its static
# variables up, as the game would, so that is only for a game that is closed afterwards.
func _write_reference(all: bool) -> Dictionary:
	var paths := []
	_scripts_under(SCRIPTS, paths)
	paths.sort()
	var out := {}
	var left := []
	var started := Time.get_ticks_msec()
	for path in paths:
		if not all and not ResourceLoader.has_cached(path):
			left.append(path)
			continue
		var script = ResourceLoader.load(path)
		if script is GDScript:
			out[path] = _about(script, 0)
		else:
			left.append(path)
		if Time.get_ticks_msec() - started > 30:
			await get_tree().process_frame
			started = Time.get_ticks_msec()
	var actions := []
	for action in InputMap.get_actions():
		if not str(action).begins_with("ui_"):
			actions.append(str(action))
	_save("reference.json", {
		"format": 1,
		"godot": Engine.get_version_info()["string"],
		"version": str(ProjectSettings.get_setting("application/config/version", "")),
		"made": Time.get_datetime_string_from_system(true),
		"in_battle": _api.is_in_match(),
		"scripts": out,
		"not_loaded": left,
		"singletons": Array(Engine.get_singleton_list()),
		"actions": actions,
	})
	return {"scripts": out.size(), "not_loaded": left.size()}

func _scripts_under(dir: String, out: Array) -> void:
	for name in ResourceLoader.list_directory(dir):
		if name.ends_with("/"):
			_scripts_under(dir.path_join(name.trim_suffix("/")), out)
		elif name.ends_with(".gd"):
			out.append(dir.path_join(name))

func _about(script: GDScript, depth: int) -> Dictionary:
	var base: Script = script.get_base_script()
	var out := {
		"extends": base.resource_path if base and base.resource_path != "" else str(script.get_instance_base_type()),
		"methods": _own(script.get_script_method_list(), base.get_script_method_list() if base else []).map(_method),
		"vars": _own(script.get_script_property_list(), base.get_script_property_list() if base else []).filter(_is_value).map(_typed),
		"statics": _statics(script),
		"signals": _own(script.get_script_signal_list(), base.get_script_signal_list() if base else []).map(_method),
		"constants": {},
		"classes": {},
	}
	var constants := script.get_script_constant_map()
	for name in constants:
		var value: Variant = constants[name]
		if value is GDScript and value.resource_path == "":
			if depth < 3:
				out["classes"][str(name)] = _about(value, depth + 1)
		elif value is Resource:
			out["constants"][str(name)] = value.resource_path if value.resource_path != "" else "<%s>" % value.get_class()
		else:
			out["constants"][str(name)] = _without_secrets(_describe(value, 3))
	return out

# A long word without spaces could be an address or a password, and is no use to a modder.
func _without_secrets(value: Variant) -> Variant:
	if value is Dictionary:
		for key in value:
			value[key] = _without_secrets(value[key])
	elif value is Array:
		for i in value.size():
			value[i] = _without_secrets(value[i])
	elif value is String and not value.begins_with("res://"):
		if value.contains("://") or (value.length() > 32 and not value.contains(" ")):
			return "<text>"
	return value

# Godot lists what a script adds first, followed by what it takes over from its base script.
func _own(all: Array, inherited: Array) -> Array:
	return all.slice(0, all.size() - inherited.size())

func _statics(script: GDScript) -> Array:
	var out := []
	var after := false
	for property in script.get_property_list():
		if property["name"] == "script/source":
			after = true
		elif after and property["name"] != "script" and _is_value(property):
			out.append(_typed(property))
	return out

func _method(method: Dictionary) -> Dictionary:
	var args := []
	var first_default: int = method["args"].size() - method["default_args"].size()
	for i in method["args"].size():
		var arg := _typed(method["args"][i])
		if i >= first_default:
			arg["default"] = _describe(method["default_args"][i - first_default], 1)
		args.append(arg)
	var out := {"name": str(method["name"]), "args": args, "returns": _type(method["return"])}
	if int(method["flags"]) & METHOD_FLAG_STATIC:
		out["static"] = true
	return out

func _typed(property: Dictionary) -> Dictionary:
	return {"name": str(property["name"]), "type": _type(property)}

# "" means that the script doesn't say.
func _type(property: Dictionary) -> String:
	var type := int(property["type"])
	if type == TYPE_NIL:
		return ""
	if str(property["class_name"]) != "":
		return str(property["class_name"])
	if type == TYPE_ARRAY and int(property["hint"]) == PROPERTY_HINT_ARRAY_TYPE:
		return "Array[%s]" % property["hint_string"]
	return type_string(type)

# --- A battle in one step ----------------------------------------------------------------

func _menu() -> Node:
	var found: Array = _api.find_nodes_by_script("scripts/ui/tester_menu.gd")
	return found[0] if not found.is_empty() else null

# Presses Play for the player: the game's menu sends `play_pressed` with a map's number.
func _start_battle(settings: Dictionary, map: String) -> Dictionary:
	if _api.is_online_mp() or _api.is_in_match():
		return {"ok": false, "error": "Only from the main menu, outside online games"}
	var menu := _menu()
	if menu == null or not menu.has_signal("play_pressed"):
		return {"ok": false, "error": "The main menu isn't there, or works differently now"}
	for name in settings:
		var done := _put(["menu", name], settings[name])
		if not done["ok"]:
			return done
	var maps = menu.get_script().get_script_constant_map().get("Map", {})
	# Without a name, the map that is chosen in the menu.
	if map == "" and maps is Dictionary:
		map = str(maps.find_key(menu.get("map_idx")))
	if not (maps is Dictionary) or not maps.has(map):
		return {"ok": false, "error": "No map called %s" % map, "maps": maps}
	menu.emit_signal("play_pressed", int(maps[map]))
	var until := Time.get_ticks_msec() + 180000
	while not _api.is_in_match():
		if Time.get_ticks_msec() > until:
			return {"ok": false, "error": "No battle after three minutes"}
		await get_tree().create_timer(0.5, true, false, true).timeout
	var state := _state()
	state["map"] = map
	return {"ok": true, "value": state}

func _picture(name: String) -> Dictionary:
	if not name.is_valid_filename():
		return {"ok": false, "error": "Not a file name"}
	await RenderingServer.frame_post_draw
	var texture := get_viewport().get_texture()
	var image: Image = texture.get_image() if texture else null
	if image == null or image.is_empty():
		return {"ok": false, "error": "No picture"}
	image.save_png(_api.mod_dir.path_join(name + ".png"))
	return {"ok": true, "value": name + ".png"}

# --- A run without anyone at the keyboard ------------------------------------------------

# tour.json: {"run": true, "steps": [question, ...], "quit": true}. {"wait": seconds} pauses.
# Everything learned goes to tour-answers.json after each step, in case the game stops.
func _tour(plan: Dictionary) -> void:
	_busy = true
	# Once only, or the next start of the game would do it again.
	_save("tour.json", {"run": false})
	var answers := []
	for step in plan.get("steps", []):
		var answer := {"ok": true}
		if step.has("wait"):
			await get_tree().create_timer(float(step["wait"]), true, false, true).timeout
		elif _api.is_online_mp():
			answer = {"ok": false, "error": "Online game"}
		else:
			answer = await _reply(step)
		if step.get("do") == "reference" and step.has("as"):
			DirAccess.rename_absolute(_api.mod_dir.path_join("reference.json"), _api.mod_dir.path_join(str(step["as"])))
		answers.append({"step": step, "ms": Time.get_ticks_msec(), "answer": answer})
		_save("tour-answers.json", answers)
	_busy = false
	if plan.get("quit", false):
		get_tree().quit()
