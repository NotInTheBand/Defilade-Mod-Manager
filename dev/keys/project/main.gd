extends Node
# Starts DefiladeSE as its native part would, then presses the keys.

func _ready() -> void:
	var root := get_tree().root
	var game := Node.new()
	game.name = "Main"
	root.add_child.call_deferred(game)
	await get_tree().process_frame
	var se_dir := OS.get_executable_path().get_base_dir().path_join("mods/DefiladeSE/core/DefiladeSE.gd")
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(se_dir)
	script.reload(false)
	var se = script.new()
	se.name = "DefiladeSE"
	root.add_child(se)
	await get_tree().create_timer(2.0).timeout
	for key in [KEY_F10, KEY_F11, KEY_PAGEUP]:
		print("%s:" % OS.get_keycode_string(key))
		var press := InputEventKey.new()
		press.keycode = key
		press.pressed = true
		Input.parse_input_event(press)
		await get_tree().process_frame
		await get_tree().process_frame
	var names := OS.get_environment("KEYS").split(" ", false)
	var known := Array(names).filter(func(n): return OS.find_keycode_from_string(n) != KEY_NONE)
	print("Key names Godot knows: %d of %d" % [known.size(), names.size()])
	get_tree().quit()
