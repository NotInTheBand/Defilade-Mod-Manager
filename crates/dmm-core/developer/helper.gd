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
var _next_poll := 0

func _mod_init(api) -> void:
	_api = api
	_se = api.get_se()
	process_mode = Node.PROCESS_MODE_ALWAYS
	# Kept through a reload, which replaces this node, so nothing goes missing in between.
	if _se.has_meta(KEEP):
		_state = _se.get_meta(KEEP)
		_state.forget_files()
		return
	_state = Recorder.new()
	_state.start(_se, api.mod_dir)
	_state.asked = int(_request().get("reload", 0))
	_se.set_meta(KEEP, _state)
	OS.add_logger(_state)

func _process(_delta: float) -> void:
	var now := Time.get_ticks_msec()
	# Battles that run in a process of their own, online ones too, are only listened to.
	if now < _next_poll or DisplayServer.get_name() == "headless":
		return
	_next_poll = now + POLL_MS
	var request := _request()
	var asked := int(request.get("reload", 0))
	var stamp := _stamp(request.get("watch", [])) if request.get("auto", false) else ""
	var reload := asked != _state.asked
	_state.asked = asked
	if stamp == "" or _state.stamp == "":
		_state.stamp = stamp
	elif stamp != _state.stamp and stamp == _state.pending:
		# Unchanged since the last look, so the editor has finished saving.
		reload = true
	_state.pending = stamp
	if not reload:
		return
	_state.stamp = stamp
	if _api.is_online_mp():
		_api.log_warn("Not reloaded, because this is an online game.")
		return
	_se.reload_all_mods.call_deferred()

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
				parts.append("%s %d" % [path, FileAccess.get_modified_time(path)])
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

	func start(se: Node, dir: String) -> void:
		_se = se
		_own_dir = dir
		_battle = DisplayServer.get_name() == "headless"
		_file = FileAccess.open(dir.path_join("log-%d.jsonl" % OS.get_process_id()), FileAccess.WRITE)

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
		_add(level, source, text, "", 0, Engine.capture_script_backtraces(false), false)

	func _log_error(_function: String, file: String, line: int, code: String, rationale: String, _editor: bool, type: int, traces: Array[ScriptBacktrace]) -> void:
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
