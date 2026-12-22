extends Node
# A made-up game with a few names real mods use, only to get a list in DefiladeSE's own format.
func _ready() -> void:
	var game: Node = load("res://scripts/core/game.gd").new()
	game.name = "Main"
	get_tree().root.add_child.call_deferred(game)
	await get_tree().process_frame
	await get_tree().process_frame
	for path in ["units/soldier", "units/squad", "vehicles/vehicle"]:
		var unit: Node = load("res://scripts/%s.gd" % path).new()
		unit.name = path.get_file()
		game.add_child(unit)
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(OS.get_executable_path().get_base_dir().path_join("mods/DefiladeSE/core/DefiladeSE.gd"))
	script.reload(false)
	var se = script.new()
	get_tree().root.add_child(se)
	print("DUMP ", se.dump_game_api())
	get_tree().quit()
