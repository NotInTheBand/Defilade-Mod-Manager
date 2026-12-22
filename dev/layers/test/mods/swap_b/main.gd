extends Node
# Swaps a few frames later, straight on the game's script, which undoes swap_a.

var _wait := 5

func _process(_delta: float) -> void:
	var node = get_node_or_null("/root/Main/Supply")
	if node == null:
		return
	_wait -= 1
	if _wait != 0:
		return
	var s := GDScript.new()
	s.source_code = "extends \"res://scripts/supply.gd\"\nfunc bases() -> int:\n\treturn 99\n"
	s.reload()
	var men = node.men
	node.set_script(s)
	node.men = men
