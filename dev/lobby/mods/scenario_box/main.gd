extends Node
# Stands in for a mod that holds back only one part of itself.

var _api
var heard := {}

func _mod_init(api) -> void:
	_api = api
	api.on("lobby_part_is", func(said): heard = said)

func online() -> bool:
	return _api.is_online_mp()

func use(on: bool) -> void:
	_api.emit("lobby_part_use", {"mod": "scenario_box", "part": "gods_eye", "on": on})

func want(on: bool) -> void:
	_api.emit("lobby_part", {"mod": "scenario_box", "part": "gods_eye", "on": on})
