extends Node
# Does what messy does, properly. Nothing should be reported.
var _api
var _spare: Node3D
var _speed := 1.0
func _mod_init(api) -> void:
	_api = api
	_spare = Node3D.new()
	_speed = Engine.time_scale
	Engine.time_scale = 0.9
	_api.register_hotkey("count", KEY_F6, "Count", _count)
	_api.on("match_started", _start)
func _start(_game) -> void:
	for soldier in _api.get_soldiers():
		soldier.hp = soldier.hp + 10.0
func _count() -> void:
	for soldier in _api.get_soldiers():
		if soldier.squad != null: _api.log_info(soldier.squad.name)
func _mod_unload() -> void:
	Engine.time_scale = _speed
	_spare.free()
