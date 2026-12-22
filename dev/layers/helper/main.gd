extends Node

# Several mods can each put their own script on the same game object, and then only the last
# one counts. This stacks those scripts instead, so each one runs on top of the one before.
# It loads first, so that it sees every swap, and never changes the mods' own files.
#
# plan.json is written by the manager, which has checked that the scripts can be stacked:
# { "scripts": { "res://path/of/game_script.gd": ["functions that must go underneath"] },
#   "keys": { "mod_id/action_id": "F11" } }

const FOLDER := "user://dmm_layers"

var _api
var _plan := {}
var _keys := {}
var _seen := {} # object id -> scripts mods have put on it, oldest first
var _ours := {} # object id -> the stacked script
var _waiting := {}
var _own := {} # object id -> values of the variables the mods' scripts add

func _mod_init(api) -> void:
	_api = api
	var plan: Dictionary = api.load_json("plan.json", {})
	_plan = plan.get("scripts", {})
	_keys = plan.get("keys", {})
	for path in _plan:
		api.watch_nodes(path, _watch)

func _mod_ready(api) -> void:
	# Every mod has asked for its keys by now.
	api.get_se().mods_changed.connect(_move_keys)
	_move_keys()

func _move_keys() -> void:
	for entry in _api.get_se().registered_hotkeys:
		var key = _keys.get("%s/%s" % [entry["mod_id"], entry["action_id"]])
		if key != null:
			entry["keycode"] = OS.find_keycode_from_string(key)

func _watch(node: Node) -> void:
	var id := node.get_instance_id()
	if _seen.has(id) or not _plan.has(_path_of(node.get_script())):
		return
	_seen[id] = []
	node.script_changed.connect(_changed.bind(node))
	node.tree_exited.connect(_forget.bind(id))

# A swap wipes the variables of the script before it, so keep a copy while it is there.
func _process(_delta: float) -> void:
	for id in _seen:
		if not _seen[id].is_empty() and not _ours.has(id) and is_instance_id_valid(id):
			_remember(id, instance_from_id(id))

func _remember(id: int, node: Object) -> void:
	var script = node.get_script()
	if not _seen[id].has(script):
		return
	var game := {}
	for p in script.get_base_script().get_script_property_list():
		game[p["name"]] = true
	for p in script.get_script_property_list():
		if p["usage"] & PROPERTY_USAGE_SCRIPT_VARIABLE and not game.has(p["name"]):
			_own.get_or_add(id, {})[p["name"]] = node.get(p["name"])

func _forget(id: int) -> void:
	_own.erase(id)
	_seen.erase(id)
	_ours.erase(id)
	_waiting.erase(id)

func _path_of(script) -> String:
	return script.resource_path if script is Script else ""

func _changed(node: Node) -> void:
	var id := node.get_instance_id()
	var script = node.get_script()
	if not _seen.has(id) or script == _ours.get(id):
		return
	# Only scripts built straight on the game's own one. Anything else was stacked already.
	if not script is GDScript or script.source_code.is_empty() \
			or not _plan.has(_path_of(script.get_base_script())):
		return
	if not _seen[id].has(script):
		_seen[id].append(script)
	# The mod is still putting the object's values back, so wait until it is done.
	if _seen[id].size() > 1 and not _waiting.has(id):
		_waiting[id] = true
		_stack.call_deferred(node)

func _stack(node) -> void:
	if not is_instance_valid(node):
		return
	var id: int = node.get_instance_id()
	_waiting.erase(id)
	if not _seen.has(id) or _api.is_online_mp():
		return
	var base: String = _seen[id][0].get_base_script().resource_path
	var bottom: Array = _plan[base]
	var order: Array = _seen[id].duplicate()
	# A script that doesn't run the original version of a function has to go underneath.
	var rank := func(s): return 0 if s.get_script_method_list().any(func(m): return m["name"] in bottom) else 1
	order.sort_custom(func(a, b): return rank.call(a) < rank.call(b))
	var script := _build(base, order)
	if script == null:
		_api.log_warn("Could not stack the scripts on %s. The last mod to change it wins." % node.name)
		return
	_remember(id, node)
	var kept: Dictionary = _own.get(id, {}).duplicate()
	for p in node.get_property_list():
		if p["usage"] & PROPERTY_USAGE_SCRIPT_VARIABLE:
			kept[p["name"]] = node.get(p["name"])
	var on := [node.is_processing(), node.is_physics_processing(), node.is_processing_input(),
		node.is_processing_unhandled_input(), node.is_processing_unhandled_key_input()]
	_ours[id] = script
	node.set_script(script)
	for name in kept:
		node.set(name, kept[name])
	node.set_process(on[0])
	node.set_physics_process(on[1])
	node.set_process_input(on[2])
	node.set_process_unhandled_input(on[3])
	node.set_process_unhandled_key_input(on[4])
	_api.log_info("Stacked %d scripts on %s." % [order.size(), node.name])

func _build(base: String, order: Array) -> GDScript:
	DirAccess.make_dir_recursive_absolute(FOLDER)
	var under := base
	var script: GDScript = null
	for s in order:
		var from := RegEx.create_from_string("(?m)^extends\\s+\\S+")
		var text: String = from.sub(s.source_code, "extends \"%s\"" % under)
		script = GDScript.new()
		script.source_code = text
		if script.reload() != OK or not script.can_instantiate():
			return null
		under = "%s/%s.gd" % [FOLDER, text.md5_text()]
		var f := FileAccess.open(under, FileAccess.WRITE)
		if f == null:
			return null
		f.store_string(text)
		f.close()
	return script
