extends Node
# Changes things that outlive a battle, and puts only some of them back.

var whose := "messy"

func _mod_init(api) -> void:
	_api = api
	_stray.call_deferred()
	var rule = load("res://scripts/rule.gd")
	rule.kept = "changed by messy"
	rule.set("other", 5)
	Engine.max_fps = 77
	var made := Node.new()
	made.name = "Made"
	api.get_game().add_child(made)

# Later than the moment in which it is loaded, so nobody can tell for sure who made it.
func _stray() -> void:
	var stray := Node.new()
	stray.name = "Stray"
	stray.set_script(get_script())
	_api.get_game().add_child(stray)
	# Without a script of its own.
	var label := Label.new()
	label.name = "StrayLabel"
	_api.get_game().add_child(label)
	# As if the game had added this at the same time.
	var games := Label.new()
	games.name = "Games" + "Label"
	_api.get_game().add_child(games)

var _api

func _mod_unload() -> void:
	var late := Node.new()
	late.name = "BuiltWhileLeaving"
	_api.get_game().add_child(late)
	# What the mod had replaced, back in its place.
	var menu = load("res://scripts/menu.gd").new()
	menu.name = "GameMenu"
	menu.add_child(Node.new())
	_api.get_game().add_child(menu)
	load("res://scripts/rule.gd").other = 1
