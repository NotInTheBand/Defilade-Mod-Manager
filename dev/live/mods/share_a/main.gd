extends Node
# With share_b and share_c: all three change the same value of the game and put back what they found.

var whose := "share_a"
var _rule = load("res://scripts/rule.gd")
var _was

func _mod_init(_api) -> void:
	_was = _rule.shared
	_rule.shared = 5

func _mod_unload() -> void:
	_rule.shared = _was
