extends Node3D
var hp := 100.0
var team := 0
var squad = null
var dead := false
func hurt(amount, from = null): hp -= amount
