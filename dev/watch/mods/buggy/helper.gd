extends RefCounted

class Tool:
	var n := 0
	func use(game) -> void:
		n = game.player_tem  # BUG in an inner class

static func twice(x):
	return x * 2

func run(api) -> void:
	var tool := Tool.new()
	tool.use(api.get_game())
	api.log_info(str(twice(tool.n)))
	api.register_hotkeyy("a", KEY_F6, "A", func(): pass)  # BUG no such DefiladeSE function
