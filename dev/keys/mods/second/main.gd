extends Node

func _mod_init(api) -> void:
	api.register_hotkey("welcome", KEY_F10, "Welcome", func(): print("second welcome"))

func _mod_ready(api) -> void:
	await get_tree().create_timer(0.5).timeout
	api.register_hotkey("late", KEY_F10, "Late", func(): print("second late"))
