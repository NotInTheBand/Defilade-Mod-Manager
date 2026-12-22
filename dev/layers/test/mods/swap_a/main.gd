extends Node
# Swaps as soon as the object appears. Its script needs a variable the mod sets.

const GAME := preload("res://scripts/supply.gd")
var factor := 2.0

func _mod_init(api) -> void:
	api.watch_nodes("supply.gd", func(node):
		if node.get_script() != GAME:
			return
		var s := GDScript.new()
		s.source_code = "extends \"res://scripts/supply.gd\"\nvar owner_mod\nfunc men_max() -> float:\n\treturn super.men_max() * (owner_mod.factor if owner_mod else 1.0)\n"
		s.reload()
		var men = node.men
		node.set_script(s)
		node.men = men
		node.owner_mod = self)
