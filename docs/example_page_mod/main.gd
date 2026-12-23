extends Node

# An example for docs/mod-pages.md. manager_page.json says what the page looks like. This script
# sends the numbers for it and listens for its buttons. Without the manager, nobody hears the
# messages and the mod works as before.

const FILE := "times.json"

var _api
var _seconds := 0.0
var _next := 0.0
var _saved := {"best": null, "all": []}

func _mod_init(api) -> void:
	_api = api
	_api.register_setting("announce", {
		"type": "bool", "label": "Say each full minute", "default": false,
		"callback": func(_on): pass,
	})
	_api.register_setting("every", {
		"type": "int", "label": "Seconds between notes", "default": 60, "min": 10, "max": 600, "step": 10,
	})
	_api.register_setting("name", {"type": "string", "label": "Your name for this count", "default": "Count"})
	_saved = _api.load_json(FILE, _saved)
	_api.on("manager_pressed", _on_pressed)

func _process(delta: float) -> void:
	_seconds += delta
	# Once a second is enough: the manager doesn't look more often.
	if _seconds < _next:
		return
	_next = _seconds + 1.0
	if _api.get_setting("announce", false) and int(_seconds) % maxi(1, int(_api.get_setting("every", 60))) == 0:
		_api.notify("%s: %d seconds" % [_api.get_setting("name", "Count"), int(_seconds)])
	_api.emit("manager_show", {"mod": _api.mod_id, "values": {
		"seconds": int(_seconds),
		"part": int(_seconds) % 60,
		"in_battle": bool(_api.is_in_match()),
	}})

func _on_pressed(pressed: Dictionary) -> void:
	# Every mod hears every button, so look whose it is first.
	if pressed.mod != _api.mod_id:
		return
	match pressed.button:
		"restart":
			_saved.all.append({
				"id": str(Time.get_unix_time_from_system()),
				"seconds": int(_seconds),
				"date": Time.get_date_string_from_system(),
			})
			_seconds = 0.0
			_next = 0.0
		"forget":
			_saved.all.clear()
		"remove":
			_saved.all = _saved.all.filter(func(one): return one.id != pressed.row)
	var times: Array = _saved.all.map(func(one): return one.seconds)
	_saved.best = times.max() if not times.is_empty() else null
	_api.save_json(FILE, _saved)
