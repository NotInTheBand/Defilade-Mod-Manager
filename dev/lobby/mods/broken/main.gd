extends Node
# Never starts, because the mod that it depends on isn't there.

func _mod_init(api) -> void:
	print(api.is_online_mp())
