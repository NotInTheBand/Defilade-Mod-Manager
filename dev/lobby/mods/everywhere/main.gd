extends Node
# An older mod: it says nothing about lobbies. Asks through a function of its own, by name.

var _api

func _mod_init(api) -> void:
	_api = api

func online() -> bool:
	if _api != null and _api.has_method("is_online_mp"):
		return bool(_api.call("is_online_mp"))
	return false
