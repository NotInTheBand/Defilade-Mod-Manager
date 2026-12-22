extends Node
# For trying "Find hidden mistakes" in a copy of the real game, with nobody at the computer.
# It makes five mistakes in the main menu, measures the speed, reloads the mods once, does it
# all again and closes the game. In a battle it makes two more, and then the game stays open.
# The mistakes change nothing. Lines marked BUG should be in the log, and no others.

const WAIT := 15.0

var _api
var _round := 1

func _mod_init(api) -> void:
	_api = api
	_round = int(Engine.get_meta(&"watch_trial", 0)) + 1
	Engine.set_meta(&"watch_trial", _round)
	_api.on("match_started", _on_battle)
	_api.on("battle_began", _on_nothing)  # Shows as a function that never ran.
	_menu.call_deferred()

func _on_nothing(_x) -> void:
	pass

func _menu() -> void:
	await get_tree().create_timer(WAIT).timeout
	var game = _api.get_game()
	_api.log_info("TRIAL round %d, game %s" % [_round, game])
	var team = game.player_team
	var units = game.soldiers.size()
	var config = game.get("cfg")
	game.dmm_trial_supplies = 5  # BUG 1
	game.dmm_trial_function(1)  # BUG 2
	var cap = game.get("dmm_trial_cap")  # BUG 3
	game.set_cam_pitch()  # BUG 4
	var hud = game.get_node_or_null("DmmTrial/None")
	hud.visible = false  # BUG 5
	_api.log_info("TRIAL team %s, units %s, config %s, cap %s" % [team, units, config, cap])
	var frames := Engine.get_process_frames()
	var start := Time.get_ticks_usec()
	for i in 1000:
		var a = game.player_team
		var b = game.soldiers.size()
		if a == null and b == null:
			break
	var took := Time.get_ticks_usec() - start
	await get_tree().create_timer(5.0).timeout
	_api.log_info("TRIAL 1000 loops took %d us, then %.1f frames a second" % [took, (Engine.get_process_frames() - frames) / 5.0])
	if _api.is_in_match():
		return
	if _round == 1:
		_api.log_info("TRIAL reloading")
		_api.get_se().reload_all_mods.call_deferred()
	else:
		_api.log_info("TRIAL closing the game")
		get_tree().quit()

func _on_battle(game) -> void:
	await get_tree().create_timer(5.0).timeout
	_api.log_info("TRIAL battle, online %s" % _api.is_online_mp())
	for unit in game.soldiers:
		var health = unit.hp
		unit.dmm_trial_health = health  # BUG 6
		unit.dmm_trial_order()  # BUG 7
		break
	_api.log_info("TRIAL battle done")
