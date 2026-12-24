extends Node
# Works its value out from the one that is there, so it matters what came before.

var whose := "share_b"
var _rule = load("res://scripts/rule.gd")
var _was

func _mod_init(_api) -> void:
	_was = _rule.shared
	_rule.shared = _was * 2 + 1

func _mod_unload() -> void:
	_rule.shared = _was
