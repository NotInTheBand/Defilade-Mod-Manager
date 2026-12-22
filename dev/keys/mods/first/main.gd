extends Node

func _mod_init(api) -> void:
	api.register_hotkey("menu", KEY_F10, "Menu", func(): print("first menu"))
