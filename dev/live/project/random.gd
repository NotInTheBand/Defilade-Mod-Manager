extends Node
# For dev/live/order.sh: battles, matches and switches under F9 come and go at random, and every moment
# the file truth.json says which mods run and what their changes come to.

var se: Node
var lobbies
var rule = load("res://scripts/rule.gd")
var dir := OS.get_executable_path().get_base_dir()
var switched := false

func _ready() -> void:
	se = get_parent().se
	lobbies = load("res://scripts/core/net_lobby.gd").i
	seed(int(OS.get_cmdline_user_args()[-1]))
	_events()
	while true:
		await get_tree().create_timer(0.1).timeout
		_tell()

func _events() -> void:
	while true:
		await get_tree().create_timer(randf_range(0.3, 1.5)).timeout
		_menu()
		if FileAccess.file_exists(dir.path_join("quiet")):
			continue
		match randi() % 10:
			0: get_parent().game.arena = Node.new()
			1, 2: lobbies.lobby = 7
			3:
				lobbies.lobby = 7
				lobbies.state = "starting"
			4: OS.delay_msec(randi_range(100, 700))
			5: _switch()

# Off and on again, as from the F9 menu.
func _switch() -> void:
	if not "f9" in OS.get_cmdline_user_args():
		return
	var id: String = se.mods.keys().pick_random()
	if not id.begins_with("dmm_") and se.mods[id].status == "loaded":
		switched = true
		se.set_mod_enabled(id, false)
		se.set_mod_enabled(id, true)

func _menu() -> void:
	if get_parent().game.arena:
		get_parent().game.arena.free()
	get_parent().game.arena = null
	lobbies.lobby = 0
	lobbies.state = "open"

func _tell() -> void:
	var runs: Array = se.mods.keys().filter(func(id): return se.mods[id].status == "loaded" and not id.begins_with("dmm_"))
	var nodes := se.get_children().filter(func(n): return n.get("whose") != null and not n.is_queued_for_deletion()).map(func(n): return n.whose)
	var said := {"runs": runs, "nodes": nodes, "shared": rule.shared, "other": rule.other, "switched": switched, "quiet": FileAccess.file_exists(dir.path_join("quiet"))}
	var file := FileAccess.open(dir.path_join("truth.tmp"), FileAccess.WRITE)
	file.store_string(JSON.stringify(said))
	file.close()
	DirAccess.rename_absolute(dir.path_join("truth.tmp"), dir.path_join("truth.json"))
