class_name FakeUnit
extends "res://scripts/units/man.gd"
static var made: Array = []
var hp := 100.0
var squad := {"id": 4}
func hurt(by: float) -> bool: return super(by)
