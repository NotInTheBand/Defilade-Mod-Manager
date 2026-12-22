extends Node
# Mistakes the released game says nothing about.
var _api
var _models := {}
func _mod_init(api) -> void:
	_api = api
	for i in 15: _models[i] = MeshInstance3D.new()
	Engine.time_scale = 1.1
	_api.register_hotkey("count", KEY_F7, "Count", _count)
	_api.on("match_started", _start)
func _start(game) -> void:
	game.cam_pitch = 50.0
	game.set_camera_pitch(50.0) # no such function
func _count() -> void:
	_api.log_info(_leader().name)
	for soldier in _api.get_soldiers():
		soldier.health = 50 # it's called hp
		break
func _leader():
	var soldiers: Array = _api.get_soldiers()
	return null if soldiers.is_empty() else soldiers[0] # empty in the menu
