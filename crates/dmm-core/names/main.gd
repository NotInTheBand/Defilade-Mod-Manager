extends Node

# Written by Defilade Mod Management after Defilade was updated. At the main menu it writes
# down the names mods can use in the game: functions, variables, signals and constants. The
# manager compares that list with the one from before the update, to tell which mods may need
# a new version. The list stays on this computer, and this folder is removed afterwards.
# It only uses what Godot tells any mod about a script, never the code itself, and it changes
# nothing in the game. It does nothing in an online game.

const SCRIPTS := "res://scripts"
const FILE := "names.json"
const MAX_TEXT := 200
const MAX_ITEMS := 60
# How long one frame may be held up.
const SLICE_MS := 8

var _api
var _slice := 0

func _mod_init(api) -> void:
	_api = api
	process_mode = Node.PROCESS_MODE_ALWAYS
	# Battles run in processes of their own, online ones too.
	if DisplayServer.get_name() == "headless" and OS.get_environment("DMM_NAMES_TEST") == "":
		return
	# After a reload of all mods the list is already there.
	if not FileAccess.file_exists(_api.mod_dir.path_join(FILE)):
		_write()

func _write() -> void:
	var paths := []
	_scripts_under(SCRIPTS, paths)
	# Kept from the start, because a mod that loads later can put its own script in the place
	# of one of the game's.
	var scripts := {}
	_take_loaded(paths, scripts)
	await get_tree().create_timer(5.0, true, false, true).timeout
	_take_loaded(paths, scripts)
	var out := {}
	_slice = Time.get_ticks_msec()
	for path in scripts:
		if _api.is_online_mp():
			return
		out[path] = _about(scripts[path], 0)
		if Time.get_ticks_msec() - _slice > SLICE_MS:
			await get_tree().process_frame
			_slice = Time.get_ticks_msec()
	_save({
		"format": 1,
		"scripts": out,
		"not_loaded": paths.filter(func(path): return not out.has(path)),
	})

# Only scripts the game has loaded itself. Loading another would run its first lines.
func _take_loaded(paths: Array, into: Dictionary) -> void:
	for path in paths:
		if not into.has(path) and ResourceLoader.has_cached(path):
			var script = ResourceLoader.load(path)
			if script is GDScript:
				into[path] = script

# Moved into place when it is complete, so nobody reads half of it.
func _save(data: Dictionary) -> void:
	var path: String = _api.mod_dir.path_join(FILE)
	var file := FileAccess.open(path + ".new", FileAccess.WRITE)
	if file == null:
		return
	var stored := file.store_string(JSON.stringify(data, "", false))
	file.close()
	if stored:
		DirAccess.rename_absolute(path + ".new", path)

func _scripts_under(dir: String, out: Array) -> void:
	for name in ResourceLoader.list_directory(dir):
		if name.ends_with("/"):
			_scripts_under(dir.path_join(name.trim_suffix("/")), out)
		elif name.ends_with(".gd"):
			out.append(dir.path_join(name))

func _about(script: GDScript, depth: int) -> Dictionary:
	var base: Script = script.get_base_script()
	var out := {
		"class": str(script.get_global_name()),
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

# Godot lists what a script adds first, followed by what it takes over from its base script.
func _own(all: Array, inherited: Array) -> Array:
	return all.slice(0, all.size() - inherited.size())

func _is_value(property: Dictionary) -> bool:
	var headings := PROPERTY_USAGE_CATEGORY | PROPERTY_USAGE_GROUP | PROPERTY_USAGE_SUBGROUP
	return int(property["usage"]) & headings == 0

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
			arg["default"] = _without_secrets(_describe(method["default_args"][i - first_default], 1))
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

func _describe(value: Variant, depth: int) -> Variant:
	match typeof(value):
		TYPE_NIL, TYPE_BOOL, TYPE_INT:
			return value
		TYPE_FLOAT:
			return value if is_finite(value) else str(value)
		TYPE_OBJECT:
			return "<%s>" % value.get_class() if is_instance_valid(value) else null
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
