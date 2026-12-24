extends Node

const VERSION := 1

var versions := []

func _mod_init(api) -> void:
	var dir: String = api.resolve_path("part.gd").get_base_dir()
	# Three ways in which mods get at their own files.
	versions = [VERSION, api.load_script("part.gd").VERSION, load(dir.path_join("other.gd")).VERSION, load(dir.path_join("look.tres")).offsets[1]]
