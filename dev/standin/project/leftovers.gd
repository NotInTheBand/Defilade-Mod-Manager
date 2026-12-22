extends RefCounted

# Finds what mods leave behind. `held` needs no debug build, so it can also run in the released
# game just before it closes. `look` and `compare` also use a count only debug builds keep.

const DEEP := 6
const MANY := 20000

var _root: Node

# Nodes a mod still holds in its variables that belong to no scene. Godot doesn't free those.
func held(se: Node) -> Array:
	var out := []
	_root = _top(se)
	for id in se.mod_order:
		var rec: Dictionary = se.mods[id]
		var seen := {se.get_instance_id(): true}
		if rec["api"] != null: seen[rec["api"].get_instance_id()] = true
		var found := {}
		for node in [rec["instance"]] + rec["nodes"]:
			if is_instance_valid(node):
				_walk(node, "", 0, seen, found)
		for name in found:
			out.append("%s: %s holds %d node%s outside the scene (%s)" % [id, name, found[name][0], "" if found[name][0] == 1 else "s", "can crash the game as it closes" if found[name][1] else "harmless, but never freed"])
	return out

func _walk(value, name: String, depth: int, seen: Dictionary, found: Dictionary) -> void:
	if depth > DEEP or seen.size() > MANY:
		return
	if value is Array:
		for item in value: _walk(item, name, depth + 1, seen, found)
	elif value is Dictionary:
		for key in value: _walk(value[key], name, depth + 1, seen, found)
	elif typeof(value) == TYPE_OBJECT and is_instance_valid(value) and not seen.has(value.get_instance_id()):
		seen[value.get_instance_id()] = true
		if value is Node and name != "" and _top(value) != _root:
			if value.get_parent() == null:
				if not found.has(name): found[name] = [0, false]
				found[name][0] += 1
				# The crash comes from things that are drawn, such as models and lights.
				found[name][1] = found[name][1] or value is VisualInstance3D or not value.find_children("*", "VisualInstance3D", true, false).is_empty()
			return
		# Only follow the mod's own objects, not the game's.
		var script = value.get_script()
		if script is Script and script.resource_path == "":
			for p in script.get_script_property_list():
				if p["usage"] & PROPERTY_USAGE_SCRIPT_VARIABLE:
					_walk(value.get(p["name"]), name if name != "" else p["name"], depth + 1, seen, found)

# By parents, because nothing counts as inside the tree any more while the game closes.
func _top(node: Node) -> Node:
	while node.get_parent() != null: node = node.get_parent()
	return node

func look(tree: SceneTree, game: Node) -> Dictionary:
	var now := {"game speed (Engine.time_scale)": Engine.time_scale, "frame limit (Engine.max_fps)": Engine.max_fps,
		"physics rate": Engine.physics_ticks_per_second, "pause": tree.paused, "mouse mode": Input.mouse_mode,
		"3D resolution scale": tree.root.scaling_3d_scale, "sound buses": AudioServer.bus_count,
		"input actions": InputMap.get_actions().size()}
	for bus in AudioServer.bus_count:
		now["volume of %s" % AudioServer.get_bus_name(bus)] = AudioServer.get_bus_volume_db(bus)
	for child in tree.root.get_children():
		if child.name != &"DefiladeSE": now["node /root/%s" % child.name] = true
	for child in game.get_children(): now["node Main/%s" % child.name] = true
	for p in game.get_property_list():
		if p["usage"] & PROPERTY_USAGE_SCRIPT_VARIABLE and not p["name"].begins_with("_menu"):
			var v = game.get(p["name"])
			if typeof(v) in [TYPE_BOOL, TYPE_INT, TYPE_FLOAT, TYPE_STRING, TYPE_VECTOR2, TYPE_VECTOR3, TYPE_COLOR]: now["Main.%s" % p["name"]] = v
	now["Main's script"] = game.get_script().resource_path
	if OS.is_debug_build(): now["nodes outside any scene"] = Node.get_orphan_node_ids().size()
	return now

func compare(before: Dictionary, after: Dictionary) -> Array:
	var out := []
	for key in after:
		if not before.has(key): out.append("%s is still there" % key)
		elif before[key] != after[key]: out.append("%s was %s, is now %s" % [key, before[key], after[key]])
	for key in before:
		if not after.has(key): out.append("%s is gone" % key)
	return out
