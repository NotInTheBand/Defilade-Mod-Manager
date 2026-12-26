extends Node
# Stands in for what starts the process of a solo battle, also ahead of the battle (since v0.1.275).

class Ahead extends RefCounted:
	var pid := -1
	var _spent := false
	var told := []

	func let_go(why: String) -> void:
		told.append(why)
		pid = -1

static var on := true
static var i
var ahead := Ahead.new()
