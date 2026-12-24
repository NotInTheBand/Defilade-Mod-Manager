extends Node
# Needs share_b. Its change comes at the end of the frame, after everybody's first ones.

var whose := "share_c"
var _rule = load("res://scripts/rule.gd")
var _was

func _mod_ready(_api) -> void:
	_was = _rule.shared
	_rule.shared = _was + 100

func _mod_unload() -> void:
	_rule.shared = _was
