extends Node

# Put here by Defilade Mod Management while a modded game runs. When you press Load now there,
# this loads that one mod into the running game. The other mods keep running. It only does so
# at the main menu with no lobby open, and otherwise does nothing.

const REQUEST := "request.json"
const ANSWER := "answer.json"
const POLL_MS := 400

var _api
var _se: Node
var _next := 0
var _last := -1

func _mod_init(api) -> void:
	_api = api
	_se = api.get_se()
	process_mode = Node.PROCESS_MODE_ALWAYS
	# What was asked before this game, or before a reload, is settled.
	_last = int(_request().get("number", 0))

func _process(_delta: float) -> void:
	var now := Time.get_ticks_msec()
	# Battles can run in a process of their own, which reads the mods when it starts.
	if now < _next or DisplayServer.get_name() == "headless":
		return
	_next = now + POLL_MS
	var request := _request()
	var number := int(request.get("number", 0))
	if number == _last or number == 0:
		return
	_last = number
	var why := _busy()
	if why == "":
		why = _load(str(request.get("id", "")), str(request.get("folder", "")))
	_api.save_json(ANSWER, {"number": number, "problem": why})

func _request() -> Dictionary:
	# Quiet about a file that is being written right now: the next look finds it whole.
	var json := JSON.new()
	var file: String = _api.resolve_path(REQUEST)
	if not FileAccess.file_exists(file) or json.parse(FileAccess.get_file_as_string(file)) != OK:
		return {}
	return json.data if json.data is Dictionary else {}

func _busy() -> String:
	if _api.is_in_match():
		return "Go to Defilade's main menu first. In a battle, only some units would get the change."
	if _api.is_online_mp() or _in_lobby():
		return "Leave the lobby first, so that your mods don't change while you play with others."
	return ""

# DefiladeSE only knows about a match that is under way, not about a lobby.
func _in_lobby() -> bool:
	var path := "res://scripts/core/net_lobby.gd"
	var script = load(path) if ResourceLoader.exists(path) else null
	var lobbies = script.get("i") if script is Script else null
	return is_instance_valid(lobbies) and lobbies.get("lobby") is int and lobbies.get("lobby") != 0

# "" if the mod runs now, or why it doesn't.
func _load(id: String, folder: String) -> String:
	if not _se.has_method("_load_single_mod") or not _se.get("mods") is Dictionary or not _se.get("mod_order") is Array:
		return "This version of DefiladeSE can't load a single mod. Restart Defilade to use it."
	var dir := ""
	for root in _se.mod_search_dirs:
		if folder.is_valid_filename() and FileAccess.file_exists(str(root).path_join(folder).path_join("mod.json")):
			dir = str(root).path_join(folder)
			break
	var known = _se.mods.get(id)
	if known is Dictionary and known.get("status") == "loaded":
		return "It is already running." if known.get("dir") == dir else "Another mod with the same id is running."
	var text := FileAccess.get_file_as_string(dir.path_join("mod.json")).trim_prefix("\ufeff") if dir != "" else ""
	var json := JSON.new()
	if json.parse(text) != OK or not json.data is Dictionary or str(json.data.get("id", folder)) != id:
		return "Its files can't be read."
	# What DefiladeSE fills in itself when it looks for mods.
	var manifest: Dictionary = json.data
	manifest.merge({"id": id, "name": id, "version": "0.1.0", "author": "Unknown", "description": "", "priority": 100, "depends": [], "entry": "main.gd"})
	var record := {"id": id, "dir": dir, "manifest": manifest, "status": "pending", "error": "", "script": null, "instance": null, "api": null, "nodes": []}
	_se.mods[id] = record
	_se.mod_order.erase(id)
	_se.mod_order.append(id)
	_se._load_single_mod(record)
	var good: bool = record["status"] == "loaded"
	if good:
		# Otherwise it would be off again after a reload, and in a battle's own process.
		var off = _se.config.get("disabled_mods")
		if off is Array and id in off:
			off.erase(id)
			_se.save_config()
	else:
		_se.unload_mod(id)
		_se.mods.erase(id)
		_se.mod_order.erase(id)
	_se.mods_changed.emit()
	var menu = _se.get("_mod_menu")
	if is_instance_valid(menu) and menu.has_method("refresh_all"):
		menu.refresh_all()
	return "" if good else "DefiladeSE couldn't load it: %s" % str(record["error"])
