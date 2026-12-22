extends Node
# Loads mods the way DefiladeSE does: read the text, compile it, add the node.
func _ready() -> void:
	var dir := OS.get_executable_path().get_base_dir().path_join("mods/test_mod")
	for file in ["ordinary.gd", "attacks.gd"]:
		var s := GDScript.new()
		s.source_code = FileAccess.get_file_as_string(dir.path_join(file))
		if s.reload(false) != OK:
			print("RESULT compile_", file, " failed")
			continue
		var n: Node = s.new()
		n.set("mod_dir", dir)
		add_child(n)
		await n.call("run")
	print("RESULT finished yes")
	get_tree().quit()
