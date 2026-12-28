extends Node
# Changes things that outlive a battle, and puts only some of them back.

var whose := "messy"

func _mod_init(api) -> void:
	_api = api
	_stray.call_deferred()
	var rule = load("res://scripts/rule.gd")
	rule.kept = "changed by messy"
	rule.set("other", 5)
	# Deleted when the mod goes, which is as good as nothing.
	rule.borrowed = _own
	add_child(_own)
	Engine.max_fps = 77
	# A sound channel of its own that it leaves behind. The other new one isn't its doing.
	AudioServer.add_bus()
	AudioServer.set_bus_name(AudioServer.bus_count - 1, "MessyChannel")
	AudioServer.set_bus_volume_db(AudioServer.bus_count - 1, -7.0)
	# What mods forget, and the helper puts back.
	rule.shown = false
	var game = api.get_game()
	_kept = game.part
	game.part = null
	# Nothing else holds on to this one.
	game.taken_for_good = null
	game.came_later = null
	game.smoke.cast_shadow = 0
	# What it only names: it is in `core`, or the mod deleted it, or it has a script of the mod's own.
	load("res://scripts/core/net_lobby.gd").with_friends = false
	game.deleted.free()
	game.deleted = null
	var own := GDScript.new()
	own.source_code = "extends Node"
	own.reload()
	game.get_node("Part").set_script(own)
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
var _kept
var _own := Node.new()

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
