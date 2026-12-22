extends Node
# Starts a very small stand-in for the game, then DefiladeSE as its native part would.

func _ready() -> void:
	var root := get_tree().root
	var game: Node = load("res://game.gd").new()
	game.name = "Main"
	if OS.has_environment("ONLINE"):
		game.go_online()
	root.add_child.call_deferred(game)
	await get_tree().process_frame
	var file := OS.get_executable_path().get_base_dir().path_join("mods/DefiladeSE/core/DefiladeSE.gd")
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(file)
	script.reload(false)
	var se = script.new()
	se.name = "DefiladeSE"
	root.add_child(se)
	await get_tree().create_timer(0.5).timeout
	if OS.has_environment("MENU"):
		return
	game.begin()
	var frames := int(OS.get_environment("FRAMES")) if OS.has_environment("FRAMES") else 0
	if frames:
		await get_tree().process_frame
		var start := Time.get_ticks_usec()
		for i in frames:
			se.emit_event("tick", 0.016)
		print("TIME per tick: %.1f us" % (float(Time.get_ticks_usec() - start) / frames))
	await get_tree().create_timer(1.0).timeout
	game.lose_one()
	if OS.has_environment("RELOAD"):
		se.reload_all_mods()
	await get_tree().create_timer(1.0).timeout
	print("END reached")
	get_tree().quit()
