extends Node
# The kinds of mistakes assistants make. BUG marks each one; OK marks good code that a
# checker could wrongly complain about.

var _api
var _kept = null
var _label: Label
var _done := false
var _kept_id := 0
var _table := {"a": 1}

func _mod_init(api) -> void:
	_api = api
	_api.on("match_started", _on_start)
	_api.on("unit_spawned", _on_unit)  # BUG no such event
	_api.on("tick", _on_tick)
	_api.on("setting_changed", func(change):
		if change.key == "x":
			_api.log_info("changed")
	)
	_api.register_setting("x", {"type": "bool", "label": "X", "default": true})
	var helper = _api.load_script("helper.gd").new()
	helper.run(_api)

func _on_unit(_unit) -> void:
	_api.log_info("unit")

func _on_start(game) -> void:
	game.supplies = 500.0  # BUG wrong property, set
	var money = game.supplies  # BUG wrong property, read
	game.add_supply(50)  # BUG no such function
	game.set("suply", 900.0)  # BUG wrong property by name
	var cap = game.get("squad_cap")  # BUG wrong property by name, read
	game.call("spawn_dustt", Vector3.ZERO)  # BUG wrong function by name
	game.spawn_dust()  # BUG too few arguments
	_label.text = "Hi"  # BUG never created
	var hud = game.get_node_or_null("HUD/Top")
	hud.visible = false  # BUG null
	_api.set_game_prop("player_teem", 1)  # BUG helper hides it
	var first = game.soldiers[0]
	first.health = 5  # BUG wrong property on a soldier
	first.take_damage(5.0)  # OK
	_kept = first
	_kept_id = 1
	var name_of = _table["b"]  # BUG no such key
	var third = game.vehicles[0]  # BUG empty list
	game.get_tree().root.get_node("Main").supply += 1  # OK
	var v := Vector3.ZERO
	v.x = 4.0  # OK
	if game.has_method("launch_nuke"):
		game.launch_nuke()  # OK
	if _label and _label.visible:  # OK
		pass
	if "stamina" in game:
		game.stamina = 1  # OK
	game.ended.connect(_on_end)  # OK
	_table["new"] = 2  # OK
	for s in game.soldiers: s.suppression = 0.0  # OK
	var living = game.soldiers.filter(func(s): return not s.dead)  # OK
	match game.player_team:
		0:
			game.pause_time()  # BUG inside match
		_:
			pass
	game.soldiers.push(1)  # BUG arrays have no push
	_api.log_info("%s %s %s %s %s %d %s" % [money, cap, name_of, third, v, living.size(), first])

func _on_end() -> void:
	pass

func _on_tick(_delta) -> void:
	if _done or _kept_id == 0:
		return
	for s in _api.get_game().soldiers:
		if s.hp < 0.0:
			s.kill()
	if _api.get_soldiers().size() < 60:
		_done = true
		_kept.hp = 100.0  # BUG freed
