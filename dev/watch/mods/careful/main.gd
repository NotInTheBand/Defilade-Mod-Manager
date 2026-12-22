extends Node
# Looks for things that may not be there and copes when they aren't, as good mods do. None of
# this may show as a mistake. The names marked LATER are listed in one line when the game ends.
# Lines marked BUG aren't careful at all, so they have to show.

func _mod_init(api) -> void:
	api.on("match_started", _on_start.bind(api))
	api.on("match_started", _not_careful)

func _on_start(game, api) -> void:
	var gone = game.get("old_name")  # LATER
	if gone != null:
		api.log_info("old name")
	var size = game.get("old_size")  # LATER
	api.log_info("in between")
	if typeof(size) == TYPE_FLOAT and size > 0.0:
		api.log_info("old size")
	if typeof(game.get("old_kind")) == TYPE_STRING:  # LATER
		api.log_info("old kind")
	api.log_info(str(api.get_prop(game, "old_cap", 5)))  # LATER
	if _is_card(game) and str(game.get("label")) == "x":  # LATER
		api.log_info("card")
	if game is Label and game.text == "x":  # LATER
		api.log_info("label")
	var text = game.text if game is Label else ""  # LATER
	for thing in [game, self]:
		if thing.get("soldiers") != null:
			api.log_info("found " + str(text))
	if game and game.supplys > 5:  # BUG
		api.log_info("rich")

func _not_careful(game) -> void:
	if game.get("moneey") > 5:  # BUG
		pass

func _is_card(thing) -> bool:
	return thing is Label
