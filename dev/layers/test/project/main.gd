extends Node
# Starts DefiladeSE as its native part would, then shows whether both mods still work.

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
	await get_tree().process_frame
	var supply := Node.new()
	supply.name = "Supply"
	supply.set_script(preload("res://scripts/supply.gd"))
	game.add_child(supply)
	for i in 20:
		await get_tree().process_frame
	supply.tick()
	print("swap_a works: ", supply.men_max() == 600.0 and supply.men == 500.0)
	print("swap_b works: ", supply.bases() == 99)
	get_tree().quit()
