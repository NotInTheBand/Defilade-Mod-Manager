extends Node
# Tries the companion mod's window for getting missing mods, without DefiladeSE and the pop-up.
# Start it with run.sh.

class Api:
	var dir: String
	var in_match := false
	var tree: SceneTree
	func get_se(): return self
	func resolve_path(name_of_file: String) -> String: return dir.path_join(name_of_file)
	func is_in_match() -> bool: return in_match
	func is_online_mp() -> bool: return false

class Consent:
	var lacking := []
	var people := []
	func missing() -> Array: return lacking
	func others() -> Array: return people

class Asking extends Node:
	signal changed
	signal get_missing(list)
	var consent := Consent.new()
	var is_aside := false
	func aside(on: bool) -> void: is_aside = on

const HOST := [
	{"id": "drone_controls_plus", "name": "Drone *Controls*", "version": "2.0.3", "page": 41.0},
	{"id": "地图", "name": "地图 1.\tPack\u202e", "version": "", "page": 0},
	{"id": "plain", "name": "a|b", "version": " 1.0  beta", "page": -3},
	{"id": "plain", "name": "twice", "version": "", "page": 9},
	{"id": "dmm_lobby", "name": "ours", "version": "", "page": 9},
	{"id": "two\nlines", "name": "bad", "version": "", "page": 9},
	{"id": 5}, "strange",
]

var failed := 0
var args := OS.get_cmdline_user_args()
var api := Api.new()

func _ready() -> void:
	api.dir = args[0]
	var Lobby = load("res://scripts/core/net_lobby.gd")
	Lobby.i = Lobby.new()
	add_child(Lobby.i)
	var asking := Asking.new()
	add_child(asking)
	_put("leave.json", {"number": 4})
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(args[1])
	_check("the script is read", script.reload(false) == OK)
	var window = script.new()
	window.setup(api, asking)
	add_child(window)
	await _wait()
	_check("no lobby yet", _got("here.json") == {"lobby": "", "owner": "", "match": false})
	Lobby.i.lobby = 109775241234567890
	Lobby.i.owner_id = 76561198000000001
	await _wait()
	_check("the lobby is told with every digit", _got("here.json") == {"lobby": "109775241234567890", "owner": "76561198000000001", "match": false})

	asking.consent.people = [{"number": 5, "name": "Bo", "mods": []}, {"number": 76561198000000001, "name": "Ann \"x\"", "mods": HOST}]
	asking.consent.lacking = [HOST[0], HOST[2]]
	asking.get_missing.emit(asking.consent.lacking)
	_check("the pop-up steps aside", window.is_open() and asking.is_aside)
	await _picture("open")
	window._copy.pressed.emit()
	_check("the clipboard has what the manager reads", DisplayServer.clipboard_get() == FileAccess.get_file_as_string(args[2]))
	_check("and the player hears what is next", "Ctrl+V" in window._say.text)
	asking.consent.lacking = [HOST[2]]
	asking.changed.emit()
	_check("one has arrived", "loaded" in window._rows.get_child(0).text and not "loaded" in window._rows.get_child(1).text)
	await _picture("copied")
	asking.consent.lacking = []
	asking.changed.emit()
	_check("all have", "all of them" in window._say.text and not window._copy.visible)
	window.close()
	_check("the pop-up comes back", not window.is_open() and not asking.is_aside)
	asking.get_missing.emit([{"id": 5}])
	_check("nothing to get, no window", not window.is_open())

	var many := []
	for i in 60:
		many.append({"id": "m%d" % i, "name": "A mod with quite a long name that goes on and on and on and on %d" % i, "version": "1.0.0", "page": i})
	asking.consent.lacking = many
	asking.get_missing.emit(many)
	await _picture("many")
	_check("a long list fits", window._copy.get_global_rect().end.y < get_viewport().get_visible_rect().size.y)

	Lobby.i.state = "starting"
	await _wait()
	_check("it goes away when the match starts", not window.is_open() and _got("here.json").match == true)
	_put("leave.json", {"number": 5})
	await _wait()
	_check("the game stays open then", "begun" in _got("left.json").problem)
	Lobby.i.state = "open"
	print("All good so far." if failed == 0 else "%d failed." % failed)
	if failed > 0:
		get_tree().quit(1)
		return
	_put("leave.json", {"number": 6})
	await get_tree().create_timer(5).timeout
	print("FAILED  the game closes when the manager asks")
	get_tree().quit(1)

func _exit_tree() -> void:
	if _got("left.json") == {"number": 6.0, "problem": ""}:
		print("ok      the game closes when the manager asks")

func _check(what: String, good: bool) -> void:
	failed += 0 if good else 1
	print("ok      " if good else "FAILED  ", what)

func _wait() -> void:
	await get_tree().create_timer(0.7).timeout

func _put(file: String, what: Dictionary) -> void:
	var f := FileAccess.open(api.dir.path_join(file), FileAccess.WRITE)
	f.store_string(JSON.stringify(what))

func _got(file: String):
	return JSON.parse_string(FileAccess.get_file_as_string(api.dir.path_join(file)))

# Only if a folder for them was given.
func _picture(what: String) -> void:
	for i in 3:
		await get_tree().process_frame
	if args.size() > 3:
		get_viewport().get_texture().get_image().save_png(args[3].path_join(what + ".png"))
