extends Node
# A mod for looks. Its other script asks, through the object it was handed.

var _api
var _other

func _mod_init(api) -> void:
	_api = api
	_other = api.load_script("other.gd").new()
	_other.host = self

func is_online_mp() -> bool:
	return _api.is_online_mp()

func online() -> bool:
	return _other.online()
