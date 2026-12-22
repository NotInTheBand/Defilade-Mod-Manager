extends Node3D
var team := 0
var hp := 100.0
var max_hp := 100.0
var suppression := 0.0
var dead := false

func take_damage(amount: float, _from = null) -> void:
	hp -= amount
