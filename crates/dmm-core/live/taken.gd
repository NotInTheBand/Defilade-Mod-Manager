extends RefCounted

# Finds out whether a mod that was taken out of the running game left something behind.
#
# Most of what mods change belongs to a battle and is gone at the main menu. What outlives it:
# static variables of the game's scripts, settings of Godot itself, and nodes and signals. The
# values from before the first mod are kept here. Afterwards one counts as left behind if it
# differs and the mod's scripts say that they set it, because the game changes its own values
# all the time. That can miss something, so never call a mod gone without a trace.

const SCRIPTS := "res://scripts"

var _se
var _before := {}
var _godot := {}

func _init(se) -> void:
	_se = se

func begin() -> void:
	var paths := []
	_scripts_under(SCRIPTS, paths)
	for path in paths:
		# Only what the game has loaded: loading a script runs its first lines.
		var script = ResourceLoader.get_cached_ref(path) if ResourceLoader.has_cached(path) else null
		if script is GDScript and not _before.has(path):
			_before[path] = _statics(script)
	_godot = _engine()

# Names of what is left, for the player. `texts` is every script of the mod, `others` those of the
# mods that go on running: a node with a script that both have is probably theirs. `was` is what
# `now` gave just before the mod went. A value that others set too is theirs by now, but only if
# something happened to it: otherwise the mod didn't put it back.
func left(texts: Array, others: Array, was: Dictionary) -> Array:
	var all := "\n".join(texts)
	var rest := "\n".join(others)
	var found := []
	for path in _before:
		var file: String = path.get_file()
		var script = ResourceLoader.get_cached_ref(path)
		if not script is GDScript or not (file in all or _word(script.get_global_name(), all)):
			continue
		var now := _statics(script)
		for key in now:
			var name := "%s: %s" % [file, key]
			if _before[path].get(key) != now[key] and _sets(key, all) and (was.get(name) == now[key] or not _sets(key, rest)):
				found.append(name)
	var engine := _engine()
	for key in engine:
		var name: String = key.get_slice(" ", 0)
		if engine[key] != _godot.get(key) and name in all and (was.get(key) == engine[key] or not name in rest):
			found.append(key)
	var sources := {}
	for text in texts:
		sources[text.hash()] = true
	for text in others:
		sources.erase(text.hash())
	_nodes(_se.get_tree().root, sources, found)
	return found

# The same names with their values now, to tell whether something that stayed is as before.
func now() -> Dictionary:
	var out := _engine()
	for path in _before:
		var script = ResourceLoader.get_cached_ref(path)
		var values := _statics(script) if script is GDScript else {}
		for key in values:
			out["%s: %s" % [path.get_file(), key]] = values[key]
	return out

func _statics(script: GDScript) -> Dictionary:
	var out := {}
	for about in script.get_property_list():
		if about.usage & PROPERTY_USAGE_SCRIPT_VARIABLE:
			var value = script.get(about.name)
			if value is Object:
				value = value.get_instance_id()
			elif value is Array or value is Dictionary:
				value = hash(value)
			out[about.name] = var_to_str(value) if not value is int else value
	return out

func _engine() -> Dictionary:
	var out := {}
	for key in ["time_scale", "max_fps", "physics_ticks_per_second", "max_physics_steps_per_frame"]:
		out[key] = Engine.get(key)
	out["set_locale"] = TranslationServer.get_locale()
	for i in AudioServer.bus_count:
		var bus := AudioServer.get_bus_name(i)
		out["set_bus_mute %s" % bus] = AudioServer.is_bus_mute(i)
		out["set_bus_volume_db %s" % bus] = AudioServer.get_bus_volume_db(i)
		out["add_bus_effect %s" % bus] = AudioServer.get_bus_effect_count(i)
	for action in InputMap.get_actions():
		out["InputMap %s" % action] = InputMap.action_get_events(action).map(func(e): return e.as_text())
	return out

# A node that still runs a script of the mod.
func _nodes(node: Node, sources: Dictionary, found: Array) -> void:
	var script = node.get_script()
	if script is GDScript and not node.is_queued_for_deletion() and script.source_code != "" and sources.has(script.source_code.hash()):
		found.append(str(node.name))
	for child in node.get_children(true):
		_nodes(child, sources, found)

func _sets(key: String, text: String) -> bool:
	var search := RegEx.new()
	search.compile("\\.%s\\s*([-+*/|&]|\\*\\*|<<|>>)?=(?!=)|\\bset\\w*\\([^\\n]*[\"']%s[\"']" % [key, key])
	return search.search(text) != null

func _word(name: StringName, text: String) -> bool:
	if name == &"":
		return false
	var search := RegEx.new()
	search.compile("\\b%s\\b" % name)
	return search.search(text) != null

func _scripts_under(dir: String, out: Array) -> void:
	for name in ResourceLoader.list_directory(dir):
		if name.ends_with("/"):
			_scripts_under(dir.path_join(name.trim_suffix("/")), out)
		elif name.ends_with(".gd"):
			out.append(dir.path_join(name))
