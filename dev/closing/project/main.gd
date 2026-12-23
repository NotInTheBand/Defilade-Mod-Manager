extends Node
# Starts DefiladeSE in the released engine and quits, as a player would. Like the game might,
# it keeps a model outside the scene and frees that itself.
var spare := MeshInstance3D.new()

func _ready() -> void:
	name = "Game"
	spare.mesh = BoxMesh.new()
	spare.set_script(load("res://spare.gd"))
	add_child(Camera3D.new())
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(OS.get_executable_path().get_base_dir().path_join("mods/DefiladeSE/core/DefiladeSE.gd"))
	script.reload(false)
	var se = script.new()
	se.name = "DefiladeSE"
	get_tree().root.add_child.call_deferred(se)
	await get_tree().create_timer(0.7).timeout
	if OS.get_environment("HOW") == "after a reload":
		se.reload_all_mods()
		await get_tree().create_timer(0.5).timeout
	get_tree().quit()

func _notification(what: int) -> void:
	if what == NOTIFICATION_PREDELETE: spare.free()
