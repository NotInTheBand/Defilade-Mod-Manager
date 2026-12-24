extends Node

# Written by Defilade Mod Management while its developer mode is on. It writes what mods log
# to a file the manager reads, with the script and line each message came from, and reloads
# mods when the manager asks or a script changes. It changes nothing else in the game.
# Turning developer mode off removes this folder.

const KEEP := "dmm_developer"
const REQUEST := "request.json"
const POLL_MS := 500

var _api
var _se: Node
var _state: Recorder
var _watch
var _next_poll := 0

func _mod_init(api) -> void:
	_api = api
	_se = api.get_se()
	process_mode = Node.PROCESS_MODE_ALWAYS
	var request := _request()
	# Kept through a reload, which replaces this node, so nothing goes missing in between.
	if _se.has_meta(KEEP):
		_state = _se.get_meta(KEEP)
		_state.forget_files()
	else:
		_state = Recorder.new()
		_state.start(_se, api.mod_dir)
		_state.asked = int(request.get("reload", 0))
		_se.set_meta(KEEP, _state)
		OS.add_logger(_state)
	if request.get("find_mistakes", false) and not _online_or_headless():
		_take_over(request.get("watch", []))

func _process(_delta: float) -> void:
	var now := Time.get_ticks_msec()
	if _watch and now >= _next_poll:
		_watch.paused = _api.is_online_mp()
	# Battles that run in a process of their own, online ones too, are only listened to.
	if now < _next_poll or DisplayServer.get_name() == "headless":
		return
	_next_poll = now + POLL_MS
	var request := _request()
	if request.is_empty():
		return  # The manager is writing it right now.
	var asked := int(request.get("reload", 0))
	var stamp := _stamp(request.get("watch", [])) if request.get("auto", false) else ""
	var why := "the manager asked for it" if asked != _state.asked else ""
	_state.asked = asked
	if stamp == "" or _state.stamp == "":
		_state.stamp = stamp
	elif stamp != _state.stamp and stamp == _state.pending:
		# Unchanged since the last look, so the editor has finished saving.
		why = _changed(_state.stamp, stamp)
	_state.pending = stamp
	if why == "":
		return
	_state.stamp = stamp
	if _api.is_online_mp():
		_api.log_warn("Not reloaded, because this is an online game.")
		return
	_api.log_info("Reloading, because %s." % why)
	# DefiladeSE reloads the mods of the window only.
	if _api.has_method("where") and _api.where() == "window":
		_api.log_warn("The battle that is running has a process of its own, so it keeps the mods as they were. The next battle starts with the new ones.")
	_se.reload_all_mods.call_deferred()

func _changed(before: String, after: String) -> String:
	var old := before.split("\n")
	var new := after.split("\n")
	if old[0] != new[0]:
		return "the list of mods you work on changed"
	for line in new:
		if not line in old:
			return "%s changed" % line.get_slice("\t", 1).get_file()
	return "a file was removed"

func _exit_tree() -> void:
	if _watch:
		_watch.finish()

# ---- Finding hidden mistakes ----

func _online_or_headless() -> bool:
	return DisplayServer.get_name() == "headless" or _api.is_online_mp()

# DefiladeSE reads the scripts itself, so it has to leave the loading to this helper. It holds
# on to its list of switched off mods while it goes through them, and this mod is the first.
func _take_over(ids: Array) -> void:
	if ids.is_empty():
		return
	var off = _se.config.get("disabled_mods")
	var script = _api.load_script("watch.gd")
	if script == null or not off is Array or not _se._api_script is GDScript or not _se.has_method("_load_single_mod"):
		_api.log_warn("Can't look for hidden mistakes with this version of DefiladeSE.")
		return
	_watch = script.new()
	_watch.start(_state, _api.load_json("builtins.json", {}))
	Engine.set_meta(&"dmm_watch", _watch)
	var waiting := []
	for id in _ids():
		if id != KEEP and not id in off:
			waiting.append(id)
	off.append_array(waiting)
	# From 1.3.0 on, DefiladeSE has read that list by now and goes by what it noted for each mod.
	for id in waiting:
		var record = _se.mods.get(id)
		if record is Dictionary and record.get("status") == "pending":
			record["status"] = "disabled"
	_state.waiting = true
	_load_all.call_deferred(waiting, ids)

func _ids() -> Array:
	var ids := []
	for dir in _se.mod_search_dirs:
		for folder in DirAccess.get_directories_at(dir):
			var file: String = dir.path_join(folder).path_join("mod.json")
			if FileAccess.file_exists(file):
				var manifest = JSON.parse_string(FileAccess.get_file_as_string(file))
				if manifest is Dictionary:
					ids.append(str(manifest.get("id", folder)))
	return ids

func _load_all(waiting: Array, ids: Array) -> void:
	_state.waiting = false
	var off: Array = _se.config["disabled_mods"]
	for id in waiting:
		off.erase(id)
	for id in _se.mod_order:
		if id in waiting:
			if id in ids:
				_load_checked(_se.mods[id])
			else:
				_se._load_single_mod(_se.mods[id])
	_se.mods_changed.emit()

func _load_checked(record: Dictionary) -> void:
	var manifest: Dictionary = record["manifest"]
	var entry := str(manifest.get("entry", "main.gd"))
	var plain: GDScript = _se._api_script
	var api := GDScript.new()
	# The mod's other scripts come through here.
	api.source_code = plain.source_code.replace("func load_script(", "func __load_script(") + """
func load_script(path: String) -> GDScript:
	var checked = Engine.get_meta(&"dmm_watch").load_checked(mod_id, path, resolve_path(path))
	return checked if checked else __load_script(path)
"""
	if api.reload(false) != OK or entry == "" or not FileAccess.file_exists(record["dir"].path_join(entry)):
		_se._load_single_mod(record)
		return
	# DefiladeSE does everything except the script.
	manifest["entry"] = ""
	_se._api_script = api
	_se._load_single_mod(record)
	_se._api_script = plain
	manifest["entry"] = entry
	if record["status"] != "loaded":
		return
	var script: GDScript = record["api"].load_script(entry)
	var node = script.new() if script else null
	if node == null:
		record["status"] = "error"
		record["error"] = "Failed to compile " + entry
		return
	record["script"] = script
	record["instance"] = node
	if node is Node:
		node.name = "Mod_" + str(record["id"])
		_se.add_child(node)
		record["nodes"].append(node)
	if node.has_method("_mod_init"):
		node.call("_mod_init", record["api"])
	if node.has_method("_mod_ready"):
		node.call_deferred("_mod_ready", record["api"])

func _request() -> Dictionary:
	var parsed = _api.load_json(REQUEST, {})
	return parsed if parsed is Dictionary else {}

# The scripts of the mods being worked on, and when they changed. Other files are left out,
# because a mod may write those itself.
func _stamp(ids: Array) -> String:
	var parts := PackedStringArray([str(ids)])
	for id in ids:
		if _se.mods.has(id):
			var dir: String = _se.mods[id]["dir"]
			for file in Recorder.scripts_in(dir, ["gd", "gdshader"]) + ["mod.json"]:
				var path := dir.path_join(file)
				parts.append("%s\t%s\t%d" % [id, path, FileAccess.get_modified_time(path)])
	return "\n".join(parts)


class Recorder extends Logger:
	const MAX_BYTES := 20 * 1024 * 1024
	const MAX_TEXT := 4000
	const MAX_FILES := 500
	const WINDOW_MS := 5000
	const PER_WINDOW := 5

	var asked := 0
	var stamp := ""
	var pending := ""
	var waiting := false

	var _se: Node
	var _own_dir := ""
	var _file: FileAccess
	var _lock := Mutex.new()
	var _writing := false
	var _battle := false
	var _line := RegEx.create_from_string("(?s)^\\[\\d\\d:\\d\\d:\\d\\d\\] \\[(INFO|WARN|ERROR)\\] \\[([^\\]]*)\\] (.*)$")
	# Text of a script -> [mod, file]. Mods are compiled from text, so Godot doesn't know the file.
	var _files := {}
	var _listed := {}
	var _scripts := {}
	var _recent := {}
	var _catching := false
	var _caught := []

	func start(se: Node, dir: String) -> void:
		_se = se
		_own_dir = dir
		_battle = DisplayServer.get_name() == "headless"
		_file = FileAccess.open(dir.path_join("log-%d.jsonl" % OS.get_process_id()), FileAccess.WRITE)

	# While on, errors are kept for the caller and not logged. Gives the lines of those so far.
	func catch_errors(on: bool) -> Array:
		_lock.lock()
		var caught := _caught
		_caught = []
		_catching = on
		_lock.unlock()
		return caught

	# A script whose text isn't the one in the mod's file.
	func name_script(text: String, id: String, file: String) -> void:
		_lock.lock()
		_files[text] = [id, file]
		_lock.unlock()

	func found(entry: Dictionary) -> void:
		_lock.lock()
		if _file and not _writing:
			_writing = true
			entry.merge({"time": Time.get_time_string_from_system(), "battle": _battle})
			_store(entry)
			_writing = false
		_lock.unlock()

	func forget_files() -> void:
		_lock.lock()
		_files.clear()
		_listed.clear()
		_lock.unlock()

	func _log_message(message: String, error: bool) -> void:
		var text := message.strip_edges()
		if text == "":
			return
		var level := "error" if error else "info"
		var source := ""
		var found := _line.search(text)
		if found:
			level = {"INFO": "info", "WARN": "warn", "ERROR": "error"}[found.get_string(1)]
			source = found.get_string(2)
			text = found.get_string(3)
			# They aren't switched off. This helper loads them in a moment.
			if waiting and text.begins_with("Skipping disabled mod"):
				return
		_add(level, source, text, "", 0, Engine.capture_script_backtraces(false), false)

	func _log_error(_function: String, file: String, line: int, code: String, rationale: String, _editor: bool, type: int, traces: Array[ScriptBacktrace]) -> void:
		if _catching:
			_caught.append(line)
			return
		var text := rationale if rationale != "" else code
		_add("warn" if type == ERROR_TYPE_WARNING else "error", "", text, file, line, traces, true)

	# Can be called from any thread, and by anything that goes wrong in here.
	func _add(level: String, source: String, text: String, file: String, line: int, traces: Array, blame: bool) -> void:
		_lock.lock()
		if not _writing and _file:
			_writing = true
			_write(level, source, text, file, line, traces, blame)
			_writing = false
		_lock.unlock()

	func _write(level: String, source: String, text: String, file: String, line: int, traces: Array, blame: bool) -> void:
		var entry := {"time": Time.get_time_string_from_system(), "level": level, "mod": source, "text": text.left(MAX_TEXT), "battle": _battle}
		var frames := []
		var place := _place(file)
		if place[0] != "":
			frames.append({"mod": place[0], "file": place[1], "line": line, "function": ""})
		else:
			for trace in traces:
				for i in mini(trace.get_frame_count(), 24):
					var at := _place(trace.get_frame_file(i))
					if at[0] != KEEP:
						frames.append({"mod": at[0], "file": at[1], "line": trace.get_frame_line(i), "function": trace.get_frame_function(i)})
		# DefiladeSE passes on what a mod logs, so look past it.
		for i in frames.size():
			var frame: Dictionary = frames[i]
			if frame["mod"] == "DefiladeSE" and i + 1 < frames.size():
				continue
			if frame["mod"] == "" and not blame:
				break
			if frame["mod"] != "" and (source == "" or source == frame["mod"]):
				entry["mod"] = frame["mod"]
				entry["file"] = frame["file"]
				entry["line"] = frame["line"]
				break
		if blame:
			entry["trace"] = frames
		# A message in every frame would soon fill the file.
		var now := Time.get_ticks_msec()
		var key := "%s|%s|%s|%s" % [entry["mod"], entry.get("file", ""), entry.get("line", 0), text]
		if _recent.size() > 2000:
			_recent.clear()
		var seen: Array = _recent.get(key, [now, 0])
		if now - int(seen[0]) > WINDOW_MS:
			if int(seen[1]) > PER_WINDOW:
				entry["skipped"] = int(seen[1]) - PER_WINDOW
			seen = [now, 0]
		seen[1] += 1
		_recent[key] = seen
		if int(seen[1]) > PER_WINDOW:
			return
		_store(entry)

	func _store(entry: Dictionary) -> void:
		_file.store_line(JSON.stringify(entry))
		if _file.get_position() > MAX_BYTES:
			entry = {"time": entry["time"], "level": "warn", "mod": "", "text": "The log is full, so nothing more is written until the next game."}
			_file.store_line(JSON.stringify(entry))
			_file = null
			return
		# At once, because a crash loses whatever is still in memory.
		_file.flush()

	# The mod and file a script belongs to. The mod is empty for the game itself.
	func _place(path: String) -> Array:
		if not path.begins_with("gdscript://"):
			return ["", path if path.begins_with("res://") else ""]
		if not _scripts.has(path):
			var script = instance_from_id(path.trim_prefix("gdscript://").get_slice(".gd", 0).to_int())
			var text: String = script.source_code if script is GDScript else ""
			if not _files.has(text):
				_list_files()
			var place: Array = _files.get(text, ["", ""])
			if place[0] == "":
				return place
			_scripts[path] = place
		return _scripts[path]

	func _list_files() -> void:
		# The list of mods belongs to the main thread.
		if OS.get_thread_caller_id() != OS.get_main_thread_id() or not is_instance_valid(_se):
			return
		var dirs := {KEEP: _own_dir, "DefiladeSE": _se.se_dir}
		for id in _se.mods:
			if id != KEEP:
				dirs[id] = _se.mods[id]["dir"]
		for id in dirs:
			if not _listed.has(id):
				_listed[id] = true
				for file in scripts_in(dirs[id], ["gd"]):
					_files[FileAccess.get_file_as_string(dirs[id].path_join(file))] = [id, file]

	static func scripts_in(dir: String, kinds: Array) -> Array:
		var found := []
		var waiting := [""]
		while not waiting.is_empty() and found.size() < MAX_FILES:
			var at: String = waiting.pop_back()
			for file in DirAccess.get_files_at(dir.path_join(at)):
				if file.get_extension().to_lower() in kinds:
					found.append(at.path_join(file))
			if at.count("/") < 6:
				for sub in DirAccess.get_directories_at(dir.path_join(at)):
					if not sub.begins_with("."):
						waiting.append(at.path_join(sub))
		return found
