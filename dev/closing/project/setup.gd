extends SceneTree
# Packs this project beside the released engine and makes the model. Args: <pck> <glb>
func _init() -> void:
	var args := OS.get_cmdline_user_args()
	var pack := PCKPacker.new()
	pack.pck_start(args[0])
	for file in ["project.godot", "main.tscn", "main.gd", "spare.gd"]: pack.add_file("res://" + file, ProjectSettings.globalize_path("res://" + file))
	pack.flush()
	var top := Node3D.new()
	var box := MeshInstance3D.new()
	box.mesh = BoxMesh.new()
	top.add_child(box)
	box.owner = top
	var doc := GLTFDocument.new()
	var state := GLTFState.new()
	doc.append_from_scene(top, state)
	doc.write_to_filesystem(state, args[1])
	top.free()
	quit()
