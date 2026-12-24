extends Node
# Never puts anything back.

var whose := "share_d"
var _rule = load("res://scripts/rule.gd")

func _mod_init(_api) -> void:
	_rule.kept = "set by d"
	_rule.shared *= 3
