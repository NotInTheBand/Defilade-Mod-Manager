extends Node

# Put here by Defilade Mod Management while a modded game runs. Godot can crash as it closes
# if a mod still keeps models outside the scene. This names those mods in the log, and frees
# such models once the mods themselves are gone. Until the game closes, it does nothing.

const DEEP := 8
# Values to look at in each mod. One can hold a lot, and closing shouldn't take long.
const MOST := 100000

var _se: Node
var _left := 0
var _seen := {}
# Model -> [mod, variable, what holds it]. Ids, because both may be gone by the time they are used.
var _models := {}

func _mod_init(api) -> void:
	_se = api.get_se()

func _notification(what: int) -> void:
	# As the first mod, this one leaves the scene and is deleted after the others. So they
	# have had every chance to clean up themselves, and nothing of theirs runs any more.
	if what == NOTIFICATION_EXIT_TREE:
		# A reload or the F9 menu takes this out with queue_free, the closing game doesn't.
		if is_instance_valid(_se) and not is_queued_for_deletion() and DisplayServer.get_name() != "headless":
			_look()
	elif what == NOTIFICATION_PREDELETE:
		_free_models()

func _free_models() -> void:
	var counts := {}
	for id in _models:
		var held: Array = _models[id]
		if not is_instance_id_valid(id) or held[2].any(func(holder): return is_instance_id_valid(holder)):
			continue
		var model := instance_from_id(id) as Node
		if model.get_parent() == null:
			model.free()
			var place: Array = held.slice(0, 2)
			counts[place] = counts.get(place, 0) + 1
	for place in counts:
		var many := "%d model%s" % [counts[place], "" if counts[place] == 1 else "s"]
		_se.log_msg("WARN", place[0], "%s still held %s outside the scene when the game closed. That can crash it, so they were freed. Free them in _exit_tree() instead." % [place[1], many])

func _look() -> void:
	for id in _se.mods:
		var rec: Dictionary = _se.mods[id]
		_left = MOST
		_seen = {_se.get_instance_id(): true}
		if rec["api"] != null:
			_seen[rec["api"].get_instance_id()] = true
		for node in [rec["instance"]] + rec["nodes"]:
			if is_instance_valid(node):
				_walk(node, id, "", 0, node)

func _walk(value, id: String, place: String, depth: int, holder: Object) -> void:
	_left -= 1
	if depth > DEEP or _left < 0:
		return
	if value is Array:
		for item in value:
			_walk(item, id, place, depth + 1, holder)
			if _left < 0:
				return
	elif value is Dictionary:
		for key in value:
			_walk(value[key], id, place, depth + 1, holder)
			if _left < 0:
				return
	elif typeof(value) == TYPE_OBJECT and is_instance_valid(value):
		if place != "" and value is Node and _is_loose(value):
			_models.get_or_add(value.get_instance_id(), [id, place, []])[2].append(holder.get_instance_id())
			return
		if _seen.has(value.get_instance_id()):
			return
		_seen[value.get_instance_id()] = true
		# Follow what mods made themselves. The game's own scripts have a path.
		var script = value.get_script()
		if script is Script and script.resource_path == "":
			# A script lists its static variables itself. They count as held by whoever uses it.
			for source in [value, script]:
				for property in source.get_property_list():
					if property["usage"] & PROPERTY_USAGE_SCRIPT_VARIABLE:
						_walk(source.get(property["name"]), id, place if place != "" else property["name"], depth + 1, value)

# A model without a parent that isn't the game's, which may still want to free it itself.
func _is_loose(node: Node) -> bool:
	if node.get_parent() != null or node == get_tree().root:
		return false
	var parts := node.find_children("*", "", true, false)
	parts.append(node)
	if parts.any(func(part): return part.scene_file_path != "" or (part.get_script() != null and part.get_script().resource_path != "")):
		return false
	return parts.any(func(part): return part is VisualInstance3D)
