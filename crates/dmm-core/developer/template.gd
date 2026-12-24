extends Node

# Everything a mod can ask DefiladeSE for goes through this.
var _api = null

func _mod_init(api) -> void:
	_api = api

	# Shows up in the F9 menu, and in Defilade Mod Management.
	_api.register_setting("say_hello", {
		"type": "bool",
		"label": "Say hello when a battle starts",
		"default": true,
	})

	_api.on("match_started", _on_match_started)
	_api.log_info("Ready")

func _on_match_started(_game) -> void:
	if _api.get_setting("say_hello", true):
		_api.notify("Hello! Your side has %d soldiers." % _api.get_soldiers().size())

# The game carries on after most mistakes without a word, and closes when a script uses
# something that is already gone. Before using a soldier or vehicle you kept for later, ask
# is_instance_valid(it).

# Once you have tried it, tell players in mod.json how your mod is limited. The mod manager shows
# it beside the name.
#   "battle_process": "works"   also works when a solo battle has a process of its own
#   "lobby_mods": "host"        who needs it online: "visual" (only looks), "host", "everyone",
#                               or "never" if it has to stay out of online matches

# Undo here what the mod changed in the game, so it can be reloaded while you play.
func _mod_unload() -> void:
	pass
