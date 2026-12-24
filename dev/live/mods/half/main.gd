extends Node
# One of its own scripts has a mistake, and it goes on without it.

var whose := "half"

func _mod_init(api) -> void:
	var part = api.load_script("part.gd")
	if part == null:
		return
