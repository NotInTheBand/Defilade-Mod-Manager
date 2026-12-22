extends Node

# Puts its own script in the place of one of the game's, as some mods do. The list has to show
# the game's, whatever is on.
func _mod_init(_api) -> void:
	var mine := GDScript.new()
	mine.source_code = "extends Node\nvar from_a_mod := 1\n"
	mine.reload()
	mine.take_over_path("res://scripts/units/unit.gd")
	print("taker is in place: ", load("res://scripts/units/unit.gd") == mine)
