extends Node

# Written by Defilade Mod Management. It gives keys to other mods' actions, as chosen in the
# manager, so two mods don't share one. It doesn't change those mods' files. Undo the choices
# in the manager and this folder goes away.

var _api
var _moves: Array = []

func _mod_init(api) -> void:
	_api = api
	_moves = api.load_json("plan.json", {}).get("moves", [])

func _mod_ready(_same_api) -> void:
	_move_keys()
	# A mod can ask for its key later, or ask again.
	var timer := Timer.new()
	timer.wait_time = 1.0
	timer.process_mode = Node.PROCESS_MODE_ALWAYS
	timer.ignore_time_scale = true
	timer.timeout.connect(_move_keys)
	add_child(timer)
	timer.start()

func _move_keys() -> void:
	for entry in _api.get_se().registered_hotkeys:
		for move in _moves:
			if entry["mod_id"] == move["mod_id"] and entry["action_id"] == move["action"]:
				entry["keycode"] = OS.find_keycode_from_string(move["to"])
