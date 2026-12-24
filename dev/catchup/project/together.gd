extends Node
# Tries "Get missing mods" with the real pop-up, rules and lobby line. Another player, the host,
# sits on the same made-up Steam (dev/consent/scripts). Start it with run.sh.

const ME := 11
const HOST := 5

class Api:
	var data: String
	var parts: String
	var in_match := false
	func get_se(): return self
	func resolve_path(file: String) -> String: return (parts if file.ends_with(".gd") else data).path_join(file)
	func is_in_match() -> bool: return in_match
	func is_online_mp() -> bool: return in_match
	func log_warn(text: String) -> void: print("FAILED  ", text)
	func load_script(file: String) -> GDScript:
		var made := GDScript.new()
		made.source_code = FileAccess.get_file_as_string(resolve_path(file))
		made.reload()
		return made

class Line: # The host's PC.
	var link: Node
	var lb: Node
	func lobby() -> int: return lb.lobby
	func me() -> int: return HOST
	func owner() -> int: return lb.owner_id
	func next_host() -> int: return lb.owner_id
	func host() -> int: return next_host()
	func can_choose() -> bool: return true
	func phase() -> String: return lb.state
	func people() -> Array: return lb.members.keys().map(func(p): return {"id": p, "name": lb.members[p].name})
	func mark_of(who: int, key: String) -> String: return link.data.get(who, {}).get(key, "")
	func set_mark(key: String, value: String) -> void: link.data.get_or_add(HOST, {})[key] = value

var host
var failed := 0

func _ready() -> void:
	var args := OS.get_cmdline_user_args()
	var api := Api.new()
	api.data = args[0]
	api.parts = args[1]
	var Lobby = load("res://scripts/core/net_lobby.gd")
	var link = load("res://scripts/core/steam_link.gd").new()
	link.my_id = ME
	var lobby = Lobby.new()
	lobby.link = link
	Lobby.i = lobby
	add_child(link)
	add_child(lobby)
	# As in the companion mod's main.gd.
	var asking = api.load_script("asking.gd").new()
	asking.setup(api)
	add_child(asking)
	var window = api.load_script("catchup.gd").new()
	window.setup(api, asking)
	add_child(window)
	host = api.load_script("consent.gd").new()
	host.line = Line.new()
	host.line.link = link
	host.line.lb = lobby

	var tanks := _mod("tanks", "More Tanks", "host", 41)
	var gore := _mod("gore", "Brutal Gore", "", 77)
	var rain := _mod("rain", "Heavy Rain", "everyone", 0)
	asking.set_mods([tanks])
	host.set_mods([tanks, gore, rain])
	lobby.members = {HOST: {"name": "Ana"}, ME: {"name": "Bo"}}
	lobby.owner_id = HOST
	lobby.lobby = 7
	await _until(func(): return asking._page.is_open())
	_check("the pop-up asks", asking._page.is_open())
	_check("and offers the missing mods", asking._page.can_get)
	host.answer(true, host.question)
	asking._page.wants_missing.emit()
	await _until(func(): return not asking._page.is_open())
	_check("only one window at a time", window.is_open() and not asking._page.is_open())
	_check("what a host needs alone isn't missing", window._wanted.map(func(m): return m[0]) == ["gore", "rain"])
	var text := DisplayServer.clipboard_get()
	_check("the host's whole list is copied, in order", "\"Lobby of Ana\": 3 mods" in text and "1. More Tanks | 1.0 | tanks" in text and "3. Heavy Rain | 1.0 | rain | no link" in text)

	# The manager loaded them.
	var question: String = asking.consent.question
	asking.set_mods([tanks, gore])
	await _until(func(): return _state(window, 1) == "loaded")
	_check("the first is ticked off", _state(window, 1) == "loaded" and _state(window, 0) == "")
	asking.set_mods([tanks, gore, rain])
	await _until(func(): return not window._copy.visible)
	_check("then all of them", "all of them" in window._say.text)
	_check("the same files need no new yes", asking.consent.others()[0].agree == true and asking.consent.question == question)
	await _until(func(): return asking._page.is_open())
	_check("the window closes by itself", not window.is_open())
	_check("the pop-up is back and nobody said yes for this player", asking._page.is_open() and asking.consent.mine() == null)
	asking.consent.answer(true, asking.consent.question)
	_check("everybody agreed", asking.consent.state() == "yes")

	# Something that wasn't in the question came in as well.
	asking.set_mods([tanks, gore, rain, _mod("cheat", "Cheat Menu", "host", 9)])
	asking.consent.look()
	_check("another mod needs a new yes from both", asking.consent.state() == "wait" and asking.consent.mine() == null)
	asking.get_missing.emit([gore])
	lobby.state = "starting"
	await _until(func(): return not window.is_open())
	_check("the match closes the window", not window.is_open())
	get_tree().quit(mini(failed, 1))

func _process(_delta: float) -> void:
	if host != null:
		host.tick(Time.get_ticks_msec() / 1000.0)

func _mod(id: String, name_of: String, kind: String, page: int) -> Dictionary:
	return {"id": id, "name": name_of, "version": "1.0", "print": id.sha256_text().left(12), "kind": kind, "asks": 1, "page": page, "hint": ""}

func _check(what: String, good: bool) -> void:
	failed += 0 if good else 1
	print("ok      " if good else "FAILED  ", what)

func _state(window, i: int) -> String:
	var row = window._rows.get_child(i)
	return row.get_child(1).text if row.get_child_count() > 1 else ""

func _until(what: Callable) -> void:
	var end := Time.get_ticks_msec() + 5000
	while not what.call() and Time.get_ticks_msec() < end:
		await get_tree().process_frame
