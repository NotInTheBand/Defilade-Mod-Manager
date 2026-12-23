extends Node
# For trial.py, in a copy of the game: starts a skirmish when asked, and writes down every man
# when a snapshot is taken and after it is loaded, so the two can be compared.
var _api
var _plan := {}
var _stage := ""
var _mark := -1.0
var _step := 0
var _loads := 0
var _started := false
var _told := false

func _mod_init(api) -> void:
	_api = api
	process_mode = Node.PROCESS_MODE_ALWAYS
	var split = ResourceLoader.load("res://scripts/core/solo_split.gd")
	# The window tells it all, also about a battle in a process of its own.
	set_process(not (split and split.is_child))
	_plan = _api.load_json("trial.json", {})
	get_tree().create_timer(300.0, true, false, true).timeout.connect(get_tree().quit)

func _process(_delta: float) -> void:
	var job = _api.get_se().get_meta("dmm_snapshots", {})
	var game: Node = _api.get_game()
	if game == null or job.is_empty():
		return
	if not _started and Time.get_ticks_msec() > 5000 and not _api.is_in_match():
		var menus: Array = _api.find_nodes_by_script("scripts/ui/tester_menu.gd")
		if not menus.is_empty():
			_started = true
			# Trouble in a test is no use to the developers.
			menus[0].set_reports(false)
			if _plan.get("skirmish", false):
				menus[0].emit_signal.call_deferred("play_pressed", 1)
	var stage: String = job["stage"]
	if stage != _stage:
		if stage == "saving":
			_write("taken", game)
		if stage == "loading":
			_loads += 1
			_told = false
			_mark = -1.0
			_step = 0
		_stage = stage
	if stage == "running" and not _told:
		_told = true
		var said: Dictionary = ResourceLoader.load("res://scripts/core/save_game.gd").last.duplicate()
		said.erase("live")
		FileAccess.open(str(_plan["out"]).path_join("load%d-report.txt" % _loads), FileAccess.WRITE).store_string(str(said).left(100000))
	if stage in ["loading", "running"] and _api.is_in_match() and game.soldiers.size() > 0 and not ResourceLoader.load("res://scripts/core/save_game.gd").busy:
		var time := float(game.get("sim_time"))
		if _mark < 0.0:
			_mark = time
		if time >= _mark + _step * 2.0:
			_write("load%d-%02d" % [_loads, _step], game)
			if _step == 1:
				_picture("load%d.png" % _loads)
			_step += 1

func _picture(name: String) -> void:
	await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	if image and not image.is_empty():
		image.save_png(str(_plan["out"]).path_join(name))

func _write(name: String, game: Node) -> void:
	var men := []
	for s in game.soldiers:
		if is_instance_valid(s):
			var b = s.get("brain")
			var has: bool = b is Object and is_instance_valid(b)
			men.append([str(s.name), s.team, s.dead, s.downed, s.position.x, s.position.y, s.position.z, s.hp, s.ammo, s.grenades, s.posture, s.suppression,
				b.state if has else -1, str(b.order_goal) if has else ""])
	var hulls := []
	for v in game.vehicles:
		if is_instance_valid(v):
			hulls.append([str(v.name), v.team, v.position.x, v.position.y, v.position.z, v.get("hp")])
	var file := FileAccess.open(str(_plan["out"]).path_join(name + ".json"), FileAccess.WRITE)
	file.store_string(JSON.stringify({"time": game.get("sim_time"), "score": str(game.get("score")), "squads": game.squads.size(), "paused": get_tree().paused, "men": men, "hulls": hulls}))
