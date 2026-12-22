extends RefCounted
const Store = preload("res://scripts/core/save_store.gd")
static var busy := false
static func can_save(g: Node) -> bool: return g.arena != null and not busy
# As in the game, what has a script from elsewhere is left out without a word.
static func _known(thing: Node) -> bool: return thing.get_script().resource_path.begins_with("res://scripts/")
static func save(g: Node, id: String, title: String, _expect: int = -1) -> Dictionary:
	busy = true
	await g.get_tree().create_timer(0.5).timeout
	DirAccess.make_dir_recursive_absolute(Store.slot_dir(id))
	FileAccess.open(Store.slot_dir(id).path_join("g1.dsav"), FileAccess.WRITE).store_string(JSON.stringify([title, g.soldiers.size(), g.sim_time, g.squads.filter(_known).size()]))
	busy = false
	return {"ok": true}
static func load_game(g: Node, id: String, _gen: int = -1) -> String:
	var got = JSON.parse_string(FileAccess.get_file_as_string(Store.slot_dir(id).path_join("g1.dsav")))
	if got == null:
		return "it is damaged"
	busy = true
	_run_load(g, got)
	return ""
static func _run_load(g: Node, got: Array) -> void:
	g.start(0)
	await g.get_tree().create_timer(2.0).timeout
	g.start(int(got[1]), got[2])
	while g.squads.size() > int(got[3]):
		g.squads.pop_back().queue_free()
	busy = false
