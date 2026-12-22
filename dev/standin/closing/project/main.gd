extends Node
# Starts DefiladeSE in the released engine and quits, as a player would.
func _ready() -> void:
	add_child(Camera3D.new())
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(OS.get_executable_path().get_base_dir().path_join("mods/DefiladeSE/core/DefiladeSE.gd"))
	script.reload(false)
	var se = script.new()
	se.name = "DefiladeSE"
	get_tree().root.add_child.call_deferred(se)
	await get_tree().create_timer(1.0).timeout
	get_tree().quit()
