extends Node
# Tries the companion mod's window for getting missing mods, without DefiladeSE and the pop-up.
# Start it with run.sh.

class Api:
	var dir: String
	var in_match := false
	var tree: SceneTree
	var mods := {}                   # as DefiladeSE keeps them
	func get_se(): return self
	func resolve_path(name_of_file: String) -> String: return dir.path_join(name_of_file)
	func is_in_match() -> bool: return in_match
	func is_online_mp() -> bool: return false

class Me:
	func me() -> int: return 1

class Consent:
	var line := Me.new()
	var here := []
	func rows() -> Array: return here.map(func(m): return {"id": m.id, "versions": [{"version": m.version, "who": [1]}]})
	var lacking := []
	var people := []
	var told := 0
	func missing() -> Array: return lacking
	func my_mods() -> Array: return here
	func others() -> Array: return people
	func away() -> Array: return []
	func going_to_restart() -> void: told = Time.get_ticks_msec()

class Asking extends Node:
	signal changed
	signal get_missing(list)
	var consent := Consent.new()
	var is_aside := false
	var menu_open := false           # DefiladeSE's
	func aside(on: bool) -> void: is_aside = on
	func is_covered() -> bool: return menu_open
	func menu_key() -> int: return KEY_F9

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
var asking: Asking

func _ready() -> void:
	api.dir = args[0]
	var Lobby = load("res://scripts/core/net_lobby.gd")
	Lobby.i = Lobby.new()
	add_child(Lobby.i)
	asking = Asking.new()
	add_child(asking)
	_put("leave.json", {"number": 4})
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(args[1])
	_check("the script is read", script.reload(false) == OK)
	var window = script.new()
	window.setup(api, asking)
	add_child(window)
	await _wait()
	_check("no lobby yet", _got("here.json").lobby == "" and _got("here.json").match == false)
	Lobby.i.lobby = 109775241234567890
	Lobby.i.owner_id = 76561198000000001
	Lobby.i.members = {76561198000000001: {}, 76561198000000002: {}}
	Lobby.i.seats.a2 = 76561198000000002
	await _wait()
	_check("the lobby is told with every digit", _got("here.json") == {"lobby": "109775241234567890", "owner": "76561198000000001", "match": false, "people": 2.0, "own": false, "with": "76561198000000001", "seat": "a2", "other_files": [], "away": ""})
	Lobby.i.owner_id = 76561198000000002
	await _wait()
	_check("whoever leads the lobby comes back through somebody else", _got("here.json").own and _got("here.json").with == "76561198000000001")
	Lobby.i.owner_id = 76561198000000001

	asking.consent.people = [{"number": 5, "name": "Bo", "mods": []}, {"number": 76561198000000001, "name": "Ann \"x\"", "mods": HOST}]
	asking.consent.lacking = [HOST[0], HOST[2]]
	asking.get_missing.emit(asking.consent.lacking)
	_check("the pop-up steps aside", window.is_open() and asking.is_aside)
	await _picture("open")
	_check("the clipboard has what the manager reads", DisplayServer.clipboard_get() == FileAccess.get_file_as_string(args[2]))
	_check("and the player hears what is next", "Ctrl+V" in window._say.text)
	var wanted: Dictionary = _got("wanted.json")
	_check("the manager gets the same list", wanted.text == DisplayServer.clipboard_get() and wanted.number > 1e12)
	_put("opened.json", {"number": wanted.number - 1})
	await _wait()
	_check("an earlier list doesn't count as open", "Ctrl+V" in window._say.text)
	_check("no Enter presses anything by itself", _press(KEY_ENTER) and window._copy.text == "COPY AGAIN")
	asking.consent.here = [HOST[0]]
	asking.consent.lacking = [HOST[2]]
	asking.changed.emit()
	_check("one has arrived, and what is missing comes first", _states(window) == ["", "loaded"])
	await _picture("copied")

	# The host turns on another mod after the list was copied.
	var more := {"id": "late", "name": "Late one", "version": "1", "page": 9}
	asking.consent.people[1].mods = HOST + [more]
	asking.consent.lacking = [HOST[2], more]
	asking.changed.emit()
	_check("a mod that comes later is shown, too", _states(window) == ["", "", "loaded"])
	_check("and the list has to be copied again", "changed since" in window._say.text)
	await _picture("changed")
	window._copy.pressed.emit()
	_check("then it is up to date", "is copied" in window._say.text and "Late one" in DisplayServer.clipboard_get())
	_put("opened.json", {"number": _got("wanted.json").number})
	await _wait()
	_check("once the manager has it open, the player is sent there", "Switch to Defilade Mod Management" in window._say.text)
	await _picture("opened")
	var last := {"id": "last", "name": "Last one", "version": "1", "page": 8}
	asking.consent.people[1].mods = HOST + [more, last]
	asking.consent.lacking = [HOST[2], more, last]
	asking.changed.emit()
	var next: Dictionary = _got("wanted.json")
	_check("which gets the next list by itself", next.number > wanted.number and "Last one" in next.text and not "changed since" in window._say.text)
	window._wanted = window._wanted.filter(func(m): return m[0] != "last")
	asking.consent.people[1].mods = HOST + [more]
	asking.consent.lacking = [HOST[2], more]
	asking.changed.emit()
	asking.consent.here = [HOST[0], {"id": "plain", "version": "0.9"}, {"id": "late", "version": "V1"}]
	asking.changed.emit()
	_check("another version and other files are told apart", _states(window) == ["you have 0.9", "yours has other files", "loaded"])
	await _picture("others")
	await _wait()
	_check("the manager hears of other files", _got("here.json").other_files == ["late"])
	# A lobby with very many mods: versions are left out, and some mods aren't named at all.
	asking.consent.people[1].more = 12
	asking.consent.lacking = [HOST[2], {"id": "late", "name": "late", "version": "", "page": 0}]
	asking.changed.emit()
	await _wait()
	_check("without a version, a mod that differs still counts", _got("here.json").other_files == ["late"] and "yours has other files" in _states(window))
	window._copy.pressed.emit()
	_check("the list says how many aren't on it", "\nAnd 12 more that the lobby had no room to name\nTo use it" in DisplayServer.clipboard_get())
	asking.consent.people[1].erase("more")
	asking.consent.lacking = [HOST[2], more]
	asking.consent.here = [HOST[0]]
	api.mods = {"plain": {"status": "disabled"}, "late": {"status": "error"}}
	asking.changed.emit()
	_check("a mod that is here but doesn't run needs F9, no download", _states(window) == ["turned off here", "couldn't start here", "loaded"] and "Press F9" in window._say.text and not window._copy.visible)
	await _picture("resting")
	api.mods.erase("late")
	asking.changed.emit()
	_check("with one to download as well, the list is still the way", _states(window) == ["turned off here", "", "loaded"] and not "Press F9" in window._say.text)
	asking.consent.here = [HOST[0], HOST[2]]
	asking.consent.lacking = []
	asking.changed.emit()
	_check("all have, and one isn't needed any more", "all of them" in window._say.text and not window._copy.visible and _states(window) == ["loaded", "loaded", "not needed any more"])

	# What is meant for this window never gets to the game's page.
	var page := Button.new()
	page.set_anchors_preset(Control.PRESET_FULL_RECT)
	var pressed := [0]
	page.pressed.connect(func(): pressed[0] += 1)
	add_child(page)
	page.grab_focus()
	await _click(Vector2(20, 20))
	_check("a click beside it doesn't press the lobby's page", pressed[0] == 0)
	asking.menu_open = true
	_press(KEY_ESCAPE)
	_check("keys belong to DefiladeSE's menu while that is open", window.is_open() and _leaked)
	asking.menu_open = false
	_leaked = false
	page.grab_focus()
	for down in [true, false]:
		var event := InputEventJoypadButton.new()
		event.button_index = JOY_BUTTON_A
		event.pressed = down
		get_viewport().push_input(event)
	_check("a controller doesn't press the lobby's page", pressed[0] == 0 and window.is_open())
	var away := InputEventKey.new()
	away.keycode = KEY_TAB
	away.alt_pressed = true
	away.pressed = true
	get_viewport().push_input(away)
	_check("Alt and Tab chooses no button", not window._by_key)
	for at in [Vector2(20, 20), window._copy.get_global_rect().position - Vector2(0, 8)]:
		await _click(at, MOUSE_BUTTON_WHEEL_DOWN)
	_check("the mouse wheel doesn't move the lobby's page", _rolled == 0)
	_check("Escape closes only this window", _press(KEY_ESCAPE) and not window.is_open() and not _leaked)
	await _click(Vector2(20, 20))
	_check("nor does a second click or Escape", _press(KEY_ESCAPE) and not _leaked and pressed[0] == 0)
	await _wait()
	await _click(Vector2(20, 20))
	_press(KEY_ESCAPE)
	_check("after a moment the game has them back", _leaked and pressed[0] == 1)
	page.queue_free()
	_check("the pop-up comes back", not window.is_open() and not asking.is_aside)
	asking.get_missing.emit([{"id": 5}])
	_check("nothing to get, no window", not window.is_open())
	await _wait()

	var many := []
	for i in 60:
		many.append({"id": "m%d" % i, "name": "A mod with quite a long name that goes on and on and on and on %d" % i, "version": "1.0.0", "page": i})
	asking.consent.lacking = many
	asking.get_missing.emit(many)
	await _picture("many")
	_check("a long list fits", window._copy.get_global_rect().end.y < get_viewport().get_visible_rect().size.y)

	# Somebody else than the owner has one that is missing here.
	var guests := {"id": "guests", "name": "A guest's", "version": "3", "page": 0}
	asking.consent.lacking = [guests]
	asking.get_missing.emit([guests])
	window._copy.pressed.emit()
	var text := DisplayServer.clipboard_get()
	_check("the owner's list comes with what only a guest has", "drone_controls_plus" in text and "A guest's | 3 | guests" in text)
	Lobby.i.owner_id = 5
	asking.consent.here = [HOST[0], {"id": "guests", "name": "Mine", "version": "2", "page": 0}]
	window._copy.pressed.emit()
	text = DisplayServer.clipboard_get()
	_check("without an owner's list it has the mods from here", "2 mods" in text and "drone_controls_plus" in text and "A guest's | 3 | guests" in text)
	asking.consent.here = [guests, HOST[0]]
	asking.consent.lacking = [{"id": "last", "name": "Last", "version": "1", "page": 0}]
	asking.changed.emit()
	_check("something else that is missing needs a new copy", "have changed" in window._say.text)
	window._copy.pressed.emit()
	asking.consent.here.append({"id": "extra", "name": "Extra", "version": "1", "page": 0})
	asking.changed.emit()
	_check("a mod that was loaded here doesn't", not "have changed" in window._say.text)
	Lobby.i.owner_id = 76561198000000001

	Lobby.i.state = "starting"
	await _wait()
	_check("it goes away when the match starts", not window.is_open() and _got("here.json").match == true)
	_put("leave.json", {"number": 5})
	await _wait()
	_check("the game stays open then", "begun" in _got("left.json").problem)
	Lobby.i.state = "open"

	# After a restart: the game is asked by Steam to join, and that takes a while.
	Lobby.i.lobby = 0
	Lobby.i.seats = {"a1": 0, "a2": 0}
	Lobby.i.join(109775241234567890)
	_put("back.json", {"number": 1000, "lobby": "109775241234567890", "seat": "a2"})
	await _wait()
	_check("nothing is said while the game asks", not is_instance_valid(window._miss) and _got("came.json") == null)
	Lobby.i._pending = 0
	Lobby.i.status = "No room left."
	await _wait()
	_check("the manager hears why it didn't work", _got("came.json") == {"number": 1000.0, "problem": "No room left."})
	_check("and so does the player", is_instance_valid(window._miss) and "No room left." in _texts(window._miss))
	await _picture("missed")
	_button(window._miss, "CLOSE").pressed.emit()
	await _wait()
	_check("closed is closed", not is_instance_valid(window._miss))
	_put("back.json", {"number": 1001, "lobby": "109775241234567890", "seat": "a2"})
	await _wait()
	_check("a new try from the manager fails, too", _got("came.json").number == 1001.0 and is_instance_valid(window._miss))
	_button(window._miss, "TRY AGAIN").pressed.emit()
	await _wait()
	_check("another try asks the game", Lobby.i.asked.size() == 2 and not is_instance_valid(window._miss) and _got("came.json").problem == "")
	Lobby.i._pending = 0
	Lobby.i.status = ""
	Lobby.i.lobby = 109775241234567890
	await _wait()
	_check("in, but without a seat yet", Lobby.i.my_seat() == "" and _got("here.json").lobby == "109775241234567890")
	Lobby.i.seats.a1 = Lobby.i.link.my_id
	await _wait()
	_check("the old seat was free", Lobby.i.my_seat() == "a2")
	Lobby.i.take_seat("a1")
	await _wait()
	_check("a seat that the player chose stays", Lobby.i.my_seat() == "a1")
	_put("back.json", {"number": 1002, "lobby": "109775241234567890", "seat": "a2"})
	Lobby.i.seats.a2 = 5
	await _wait()
	_check("nobody loses a seat", Lobby.i.my_seat() == "a1" and Lobby.i.seats.a2 == 5)
	Lobby.i.lobby = 0
	await _wait()
	_check("whoever leaves the lobby isn't told anything", not is_instance_valid(window._miss))
	window._back_told = 0
	_put("back.json", {"number": 1003, "lobby": "109775241234567890", "seat": ""})
	await _wait()
	window._back_since -= 40000
	await _wait()
	_check("no answer is an answer after a while", "no answer" in _got("came.json").problem)
	Lobby.i.lobby = 7
	await _wait()
	_check("another lobby closes it", not is_instance_valid(window._miss))
	var kept = Lobby.i
	Lobby.i = null
	_put("back.json", {"number": 1004, "lobby": "109775241234567890", "seat": ""})
	await _wait()
	window._back_since -= 40000
	await _wait()
	_check("without Steam it says so", "no connection to Steam" in _got("came.json").problem and _button(window._miss, "TRY AGAIN") == null)
	Lobby.i = kept
	print("All good so far." if failed == 0 else "%d failed." % failed)
	if failed > 0:
		get_tree().quit(1)
		return
	_put("leave.json", {"number": 6})
	await get_tree().create_timer(5).timeout
	print("FAILED  the game closes when the manager asks")
	get_tree().quit(1)

# What the game's page would hear.
var _leaked := false
func _unhandled_key_input(_event: InputEvent) -> void:
	_leaked = true

var _rolled := 0
func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_WHEEL_DOWN:
		_rolled += 1

func _states(window) -> Array:
	return window._rows.get_children().map(func(r): return r.get_child(1).text if r.get_child_count() > 1 else "")

func _press(key: Key) -> bool:
	for down in [true, false]:
		var event := InputEventKey.new()
		event.keycode = key
		event.pressed = down
		get_viewport().push_input(event)
	return true

func _click(at: Vector2, button := MOUSE_BUTTON_LEFT) -> void:
	for down in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = button
		event.position = at
		event.global_position = at
		event.pressed = down
		get_viewport().push_input(event)
		await get_tree().process_frame

func _exit_tree() -> void:
	if _got("left.json") == {"number": 6.0, "problem": ""}:
		print("ok      the game closes when the manager asks")
		var since: int = Time.get_ticks_msec() - asking.consent.told
		print("%s  the others have a moment to hear that this player comes back" % ("ok    " if asking.consent.told > 0 and since >= 600 else "FAILED"))

func _button(from: Node, text: String) -> Button:
	for b in from.find_children("*", "Button", true, false):
		if b.text == text:
			return b
	return null

func _texts(from: Node) -> String:
	return " ".join(from.find_children("*", "Label", true, false).map(func(l): return l.text))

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
