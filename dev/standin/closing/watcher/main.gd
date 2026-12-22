extends Node
# Says what mods still hold when the game closes. Works in the released game, which has no
# list of its own. `tidy.txt` beside it also takes the mods out first, so nothing is held.
var _api
var _left

func _mod_init(api) -> void:
	_api = api
	_left = api.load_script("leftovers.gd").new()

func _exit_tree() -> void:
	var se = _api.get_se()
	for line in _left.held(se): _api.log_warn("Closing: " + line)
	if FileAccess.file_exists(_api.resolve_path("tidy.txt")):
		for id in se.mod_order:
			if id != "dmm_closing": se.unload_mod(id)
		_api.log_info("Closing: %d still held" % _left.held(se).size())
