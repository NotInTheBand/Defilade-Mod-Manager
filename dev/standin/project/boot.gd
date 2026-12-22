extends Node

# Plays one short pretend battle with mods, in the modder's own Godot. The editor build reports
# the mistakes the released game keeps quiet about, and here they are listed with their lines.
# Usage: godot --headless --path <project>, with DefiladeSE and the mods in `mods` beside Godot.

const LEFT := preload("res://leftovers.gd")

class Catch extends Logger:
	var found := {}
	var order := []
	var step := ""
	var files := {}
	func _log_error(_f: String, file: String, line: int, code: String, why: String, _e: bool, type: int, traces: Array[ScriptBacktrace]) -> void:
		if type == ERROR_TYPE_WARNING:
			return
		var place := _place(file, line)
		for trace in traces:
			for i in trace.get_frame_count():
				if place == "":
					place = _place(trace.get_frame_file(i), trace.get_frame_line(i))
		if place == "":
			return
		var key := "%s  %s" % [place, why if why != "" else code]
		if not found.has(key):
			found[key] = [step, 0]
			order.append(key)
		found[key][1] += 1
	func _place(path: String, line: int) -> String:
		if not path.begins_with("gdscript://"):
			return ""
		var script = instance_from_id(path.trim_prefix("gdscript://").get_slice(".gd", 0).to_int())
		return "%s:%d" % [files[script.source_code], line] if script is GDScript and files.has(script.source_code) else ""

var catcher := Catch.new()
var se: Node
var game: Node

func _ready() -> void:
	var root := get_tree().root
	var base := OS.get_executable_path().get_base_dir().path_join("mods")
	_list(base, "")
	OS.add_logger(catcher)
	for node in JSON.parse_string(FileAccess.get_file_as_string("res://tree.json")):
		for child in node["children"] if node["name"] == "root" else [node]:
			if child.get("name", "") not in ["", "Boot", "DefiladeSE"]:
				root.add_child.call_deferred(_build(child))
	await _frames(3)
	game = root.get_node_or_null("Main")
	_battle(false)
	var units := {}
	for kind in ["soldiers", "squads", "vehicles"]:
		units[kind] = game.get(kind) if game.get(kind) is Array else []
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(base.path_join("DefiladeSE/core/DefiladeSE.gd"))
	script.reload(false)
	se = script.new()
	se.name = "DefiladeSE"
	catcher.step = "loading"
	var state := LEFT.new()
	var before: Dictionary = state.look(get_tree(), game)
	root.add_child(se)
	await _frames(30)
	catcher.step = "in the menu"
	_keys()
	await _frames(10)
	catcher.step = "battle starts"
	_battle(true)
	for kind in units:
		var path := _script_for(kind)
		for i in (6 if path != "" else 0):
			var unit = load(path).new()
			if unit is Node:
				unit.name = "%s_%d" % [kind, i]
				game.add_child(unit)
			units[kind].append(unit)
	await get_tree().create_timer(1.0).timeout
	catcher.step = "in battle"
	_keys()
	await get_tree().create_timer(1.0).timeout
	catcher.step = "units die"
	for kind in units:
		var gone: Array = units[kind].slice(0, 3)
		for unit in gone:
			units[kind].erase(unit)
			if unit is Node: unit.queue_free()
	await get_tree().create_timer(0.6).timeout
	catcher.step = "battle ends"
	_battle(false)
	for kind in units:
		for unit in units[kind]:
			if unit is Node: unit.queue_free()
		units[kind].clear()
	await get_tree().create_timer(0.6).timeout
	catcher.step = "taking mods out"
	var kept: Array = state.held(se)
	for id in se.mod_order:
		se.unload_mod(id)
	await _frames(5)
	var left: Array = state.compare(before, state.look(get_tree(), game))
	OS.remove_logger(catcher)
	print("\n== Mods ==")
	for id in se.mod_order:
		print("%s: %s %s" % [id, se.mods[id]["status"], se.mods[id]["error"]])
	print("== Mistakes ==")
	for key in catcher.order:
		print("[%s] %s  (x%d)" % [catcher.found[key][0], key, catcher.found[key][1]])
	print("== Held outside the scene when the game would close ==")
	for line in kept: print(line)
	print("== Left behind after the mods were taken out ==")
	for line in left: print(line)
	get_tree().quit()

func _battle(on: bool) -> void:
	for pair in [["_menu_backdrop", not on], ["_menu_in_match", on]]:
		game.set(pair[0], pair[1])
	if "arena" in game:
		if on:
			game.set("arena", Node3D.new())
			game.add_child(game.get("arena"))
		elif game.get("arena") is Node:
			game.get("arena").queue_free()
			game.set("arena", null)

func _script_for(kind: String) -> String:
	for dir in ["units", "vehicles", "squads", "core"]:
		var path := "res://scripts/%s/%s.gd" % [dir, kind.trim_suffix("s")]
		if ResourceLoader.exists(path): return path
	return ""

func _keys() -> void:
	for hotkey in se.registered_hotkeys.duplicate():
		var cb = hotkey.get("callback", hotkey.get("callable"))
		if cb is Callable and cb.is_valid(): cb.call()

func _build(from: Dictionary) -> Node:
	var node: Node = ClassDB.instantiate(from["class"]) if ClassDB.can_instantiate(from["class"]) else Node.new()
	if ResourceLoader.exists(from["script"]): node.set_script(load(from["script"]))
	node.name = from["name"]
	for child in from["children"]:
		if child.has("name"): node.add_child(_build(child))
	return node

func _frames(n: int) -> void:
	for i in n: await get_tree().process_frame

func _list(base: String, at: String) -> void:
	for file in DirAccess.get_files_at(base.path_join(at)):
		if file.get_extension() == "gd": catcher.files[FileAccess.get_file_as_string(base.path_join(at).path_join(file))] = at.path_join(file)
	for sub in DirAccess.get_directories_at(base.path_join(at)):
		if sub != "DefiladeSE": _list(base, at.path_join(sub))
