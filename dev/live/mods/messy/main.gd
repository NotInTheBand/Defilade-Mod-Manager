extends Node
# Changes things that outlive a battle, and puts only some of them back.

var whose := "messy"

func _mod_init(api) -> void:
	var rule = load("res://scripts/rule.gd")
	rule.kept = "changed by messy"
	rule.set("other", 5)
	Engine.max_fps = 77
	var stray := Node.new()
	stray.name = "Stray"
	stray.set_script(get_script())
	api.get_game().add_child(stray)

func _mod_unload() -> void:
	load("res://scripts/rule.gd").other = 1
