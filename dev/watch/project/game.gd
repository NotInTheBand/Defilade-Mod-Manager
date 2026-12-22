extends Node
# Made up, except for names that the reference mods read from the real game.

signal ended
var soldiers: Array = []
var squads: Array = []
var vehicles: Array = []
var player_team := 0
var supply := 100.0
var arena = null
var camera = null
var match_over := false
var _menu_in_match := false
var _menu_backdrop := false
var cfg = null
var net_game = null

func begin() -> void:
	for i in 60:
		var one = load("res://soldier.gd").new()
		one.team = i % 2
		soldiers.append(one)
		add_child(one)
	_menu_in_match = true

func lose_one() -> void:
	soldiers[0].free()
	soldiers.pop_front()

func set_cam_pitch(_v: float) -> void:
	pass

func spawn_dust(_at: Vector3, _size: float = 1.0) -> void:
	pass

func go_online() -> void:
	net_game = Node.new()
	add_child(net_game)
	var session: Node = load("res://net_session.gd").new()
	session.name = "NetSession"
	net_game.add_child(session)
