extends SceneTree
# Packs this small game the way Defilade is shipped. -- <game.pck>
func _init() -> void:
	var p := PCKPacker.new()
	p.pck_start(OS.get_cmdline_user_args()[0])
	for f in ["project.godot", "main.tscn", "main.gd", "sentry.gdextension", ".godot/extension_list.cfg"]:
		p.add_file("res://" + f, ProjectSettings.globalize_path("res://" + f))
	p.flush()
	quit()
