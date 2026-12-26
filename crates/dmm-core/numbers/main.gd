extends Node

# Written by Defilade Mod Management for its "Game data" tab. At the main menu, and once more
# in the first battle without other players, it writes down the numbers of the running game:
# units, guns, explosions, prices, every value in every script, and what the game's own
# functions answer for each distance. The lists stay on this computer, and this folder is
# removed afterwards. It never reads the game's code, changes nothing in the game, and does
# nothing in an online game.

# How long one frame may be held up, at the menu and in a battle.
const SLICE_MS := {"menu": 8, "match": 3}

var _api
var _held := {}

func _mod_init(api) -> void:
	_api = api
	process_mode = Node.PROCESS_MODE_ALWAYS
	# Battles run in processes of their own, online ones too.
	if DisplayServer.get_name() == "headless" and OS.get_environment("DMM_NUMBERS_TEST") == "":
		return
	_run()

func _run() -> void:
	# By then all mods have loaded, so what they changed counts.
	await _wait(5.0)
	if not _in_match():
		await _write("menu")
	while true:
		await _wait(1.0)
		if not _in_match() or _api.is_online_mp():
			continue
		# A match changes some values as it begins.
		await _wait(5.0)
		if _in_match() and await _write("match"):
			return

func _in_match() -> bool:
	return _api.has_method("is_in_match") and _api.is_in_match() == true

func _wait(seconds: float) -> void:
	await get_tree().create_timer(seconds, true, false, true).timeout

# True once it is written.
func _write(when: String) -> bool:
	var paths := []
	_scripts_under("res://scripts", paths)
	_take_loaded(paths)
	var reader = _api.load_script("reader.gd").new()
	reader.setup(_held, when)
	var began := Time.get_ticks_msec()
	while not reader.step():
		if Time.get_ticks_msec() - began > SLICE_MS[when]:
			await get_tree().process_frame
			began = Time.get_ticks_msec()
		if _api.is_online_mp() or (when == "match" and not _in_match()):
			return false
	return _save(when + ".json", reader.book)

# Only scripts the game has loaded itself. Loading another would run its first lines.
func _take_loaded(paths: Array) -> void:
	for path in paths:
		if not _held.has(path) and ResourceLoader.has_cached(path):
			var script = ResourceLoader.load(path)
			if script is GDScript:
				_held[path] = script

func _scripts_under(dir: String, out: Array) -> void:
	for name in ResourceLoader.list_directory(dir):
		if name.ends_with("/"):
			_scripts_under(dir.path_join(name.trim_suffix("/")), out)
		elif name.ends_with(".gd"):
			out.append(dir.path_join(name))

# Moved into place when it is complete, so nobody reads half of it.
func _save(name: String, data: Dictionary) -> bool:
	var path: String = _api.mod_dir.path_join(name)
	var file := FileAccess.open(path + ".new", FileAccess.WRITE)
	if file == null:
		return true
	var stored := file.store_string(JSON.stringify(data, "", false))
	file.close()
	if stored:
		DirAccess.rename_absolute(path + ".new", path)
	return true
