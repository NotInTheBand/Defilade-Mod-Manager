extends RefCounted

# Finds out whether a mod that was taken out of the running game left something behind.
#
# Most of what mods change belongs to a battle and is gone at the main menu. What outlives it:
# static variables of the game's scripts, settings of Godot itself, and nodes and signals. The
# values from before the first mod are kept here. Afterwards one counts as left behind if it
# differs and the mod's scripts say that they set it, because the game changes its own values
# all the time. That can miss something, so never call a mod gone without a trace.
#
# A few things are also put back here, because mods forget them and nothing in the game ever sets
# them again: what the mod took away from the game's main object, switches in the game's scripts,
# and shadows. Never anything in `core`, where the game keeps lobbies, matches and processes.

const SCRIPTS := "res://scripts"
const CORE := "res://scripts/core/"

var _se
var _before := {}
var _classes := {}
var _godot := {}
# Of nodes that outlive a battle, by their number: the game's script, and whether they cast a shadow.
var _scripts := {}
var _shadows := {}
# What the game's main object refers to, by variable. Nodes only weakly. The rest would be deleted
# when a mod takes it away, and then nothing could be put back.
var _parts := {}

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
			_classes[path] = String(script.get_global_name())
	_godot = _engine()
	note([])

# What isn't known yet of the game's own nodes. `others` is every script of the mods that run,
# mod by mod: what they may have changed already says nothing about the game.
func note(others: Array) -> void:
	var game := _game()
	if game == null:
		return
	var shadows := not others.any(func(mod): return mod.any(func(t): return "cast_shadow" in t))
	_note_under(game, game.get("arena"), shadows)
	for about in game.get_property_list():
		var value = game.get(about.name) if about.usage & PROPERTY_USAGE_SCRIPT_VARIABLE else null
		if typeof(value) == TYPE_OBJECT and is_instance_valid(value) and _is_games(value.get_script()):
			_parts[about.name] = value if value is RefCounted else weakref(value)

# The game closes: from here on nothing may live longer because of us.
func let_go() -> void:
	_parts.clear()

func _part(key: String) -> Object:
	return _parts[key].get_ref() if _parts[key] is WeakRef else _parts[key]

func _game() -> Node:
	return _se.get_game() if _se.has_method("get_game") else null

func _note_under(node: Node, arena, shadows: bool) -> void:
	if node == arena:
		return
	var number := node.get_instance_id()
	if not _scripts.has(number) and _is_games(node.get_script()):
		_scripts[number] = node.get_script().resource_path
	if shadows and node is GeometryInstance3D and not _shadows.has(number):
		_shadows[number] = node.cast_shadow
	for child in node.get_children():
		_note_under(child, arena, shadows)

func _is_games(script) -> bool:
	return script is Script and script.resource_path.begins_with(SCRIPTS)

# Right after the mod has cleaned up, while it still holds on to what it took. What another mod
# that runs may have done on purpose stays.
func put_back(texts: Array, others: Array) -> void:
	var all := "\n".join(texts)
	var theirs := others.map(func(mod): return "\n".join(mod))
	var game := _game()
	for key in _parts if game else {}:
		var part = _part(key)
		if part != null and key in game and game.get(key) == null and not (part is Node and part.is_queued_for_deletion()) \
				and _sets(all, key) and not theirs.any(_sets.bind(key)):
			game.set(key, part)
	var words := _words(all)
	var their_words := theirs.map(_words)
	for path in _before:
		if path.begins_with(CORE):
			continue
		var script = _named(path, words)
		# `enabled` in another mod means something else, unless that mod knows this script, too.
		var shared := []
		for i in theirs.size() if script else 0:
			if _named(path, their_words[i]):
				shared.append(theirs[i])
		for key in _before[path] if script else {}:
			var before = _before[path][key]
			if before in ["true", "false"] and var_to_str(script.get(key)) != before and _sets(all, key) and not shared.any(_sets.bind(key)):
				script.set(key, before == "true")
	if _sets(all, "cast_shadow") and not theirs.any(_sets.bind("cast_shadow")):
		for number in _shadows:
			var node = instance_from_id(number)
			if node is GeometryInstance3D:
				node.cast_shadow = _shadows[number]

# Names of what is left, for the player. `texts` is every script of the mod, `others` those of the
# mods that go on running: a node with a script that both have is probably theirs. `was` is what
# `now` gave just before the mod went. A value that others set too is theirs by now, but only if
# something happened to it: otherwise the mod didn't put it back.
func left(texts: Array, others: Array, was: Dictionary) -> Array:
	var all := "\n".join(texts)
	var rest := "\n".join(others.map(func(mod): return "\n".join(mod)))
	var found := []
	var words := _words(all)
	for path in _before:
		var file: String = path.get_file()
		var script = _named(path, words)
		if script == null:
			continue
		var now := _statics(script)
		for key in now:
			var name := "%s: %s" % [file, key]
			if _before[path].get(key) != now[key] and _sets(all, key) and (was.get(name) == now[key] or not _sets(rest, key)):
				found.append(name)
	var engine := _engine()
	for key in engine:
		var name: String = key.get_slice(" ", 0)
		# A sound channel that came later is another mod's or the game's, unless this mod names it.
		if "_bus_" in name and not _godot.has(key) and not key.trim_prefix(name + " ") in all:
			continue
		if engine[key] != _godot.get(key) and name in all and (was.get(key) == engine[key] or not name in rest):
			found.append(key)
	var sources := {}
	for text in texts:
		sources[text.hash()] = true
	for mod in others:
		for text in mod:
			sources.erase(text.hash())
	_nodes(_se.get_tree().root, sources, found)
	var game := _game()
	for key in _parts if game else {}:
		if key in game and game.get(key) == null and _sets(all, key):
			found.append("game.gd: %s" % key)
	# A script that the mod wrote itself, in the place of one of the game's.
	for number in _scripts if "set_script" in all and not others.any(func(mod): return mod.any(func(t): return "set_script" in t)) else {}:
		var node = instance_from_id(number)
		if node is Node and node.is_inside_tree() and node.get_script() is GDScript and not _is_games(node.get_script()) \
				and not str(node.name) in found:
			found.append(str(node.name))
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

# Every word in the mod's scripts, because looking through all of them for each script of the game
# would stop the game for seconds.
func _words(text: String) -> Dictionary:
	var search := RegEx.create_from_string("\\w+")
	var out := {}
	for word in search.search_all(text):
		out[word.get_string()] = true
	return out

# The game's script at this place if the mod names it, by its file or its class.
func _named(path: String, words: Dictionary) -> GDScript:
	if not words.has(path.get_file().get_basename()) and not words.has(_classes.get(path, "")):
		return null
	var script = ResourceLoader.get_cached_ref(path)
	return script if script is GDScript else null

func _statics(script: GDScript) -> Dictionary:
	var out := {}
	for about in script.get_property_list():
		if about.usage & PROPERTY_USAGE_SCRIPT_VARIABLE:
			var value = script.get(about.name)
			# It can name something that is deleted by now, such as after a battle. In the released
			# game, `is Object` then stops this function and any call crashes. It equals null there.
			if typeof(value) == TYPE_OBJECT:
				value = value.get_instance_id() if is_instance_valid(value) else null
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

func _sets(text: String, key: String) -> bool:
	var search := RegEx.new()
	search.compile("\\.%s\\s*([-+*/|&]|\\*\\*|<<|>>)?=(?!=)|\\bset\\w*\\([^\\n]*[\"']%s[\"']" % [key, key])
	return search.search(text) != null

func _scripts_under(dir: String, out: Array) -> void:
	for name in ResourceLoader.list_directory(dir):
		if name.ends_with("/"):
			_scripts_under(dir.path_join(name.trim_suffix("/")), out)
		elif name.ends_with(".gd"):
			out.append(dir.path_join(name))
