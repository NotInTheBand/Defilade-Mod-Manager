extends Node

var _api

func _mod_init(api) -> void:
	_api = api

func online() -> bool:
	return _api.is_online_mp()
