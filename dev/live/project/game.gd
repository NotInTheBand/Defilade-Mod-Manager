extends Node
# Stands in for the game's main object, with what DefiladeSE reads to tell a battle.

var arena = null
var cfg = null
var last_unit = null
var came_later = null
var _menu_backdrop := false
var _menu_in_match := false
var match_over := false
# Like the parts that the real one makes once and keeps for all battles.
var part = load("res://scripts/menu.gd").new()
var taken_for_good = load("res://scripts/part.gd").new()
var deleted = load("res://scripts/menu.gd").new()
var smoke := MeshInstance3D.new()

func _ready() -> void:
	part.name = "Part"
	add_child(part)
	smoke.name = "Smoke"
	add_child(smoke)
	add_child(deleted)
