extends Node3D
signal squad_picked(squad)
var soldiers: Array = []
var squads: Array = []
var vehicles: Array = []
var player_team := 1
var arena = null
var cam_pitch := 35.3
var game_speed := 1.0
var match_over := false
var _menu_backdrop := true
var _menu_in_match := false
func set_cam_pitch(deg): cam_pitch = deg
func spawn_squad(kind, at, team = 0): return null
