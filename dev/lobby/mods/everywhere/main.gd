extends Node
# An older mod: it says nothing about lobbies. Asks through a function of its own, by name.
# It also writes a script beside it that is different on every PC, as some mods do.

var _api

func _mod_init(api) -> void:
	_api = api
	api.register_setting("strength", {"label": "Strength", "type": "float", "default": 1})
	FileAccess.open(api.resolve_path("made.gd"), FileAccess.WRITE).store_string("extends Node\n# %s\n" % OS.get_process_id())

func online() -> bool:
	if _api != null and _api.has_method("is_online_mp"):
		return bool(_api.call("is_online_mp"))
	return false
