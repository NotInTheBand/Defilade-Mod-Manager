extends RefCounted

# Every number in this stand-in is made up. None comes from Defilade.
enum Kind { ROOK, PIPER, MOLE }
const NAME := ["Rook", "Piper", "Mole"]

var damage := 10.0
var fire_interval := 0.5
var mag_size := 10
var reload_time := 5.0
var spread := 0.02
var kind := Kind.ROOK

static var reach_scale := 1.0

static func make(k: int) -> RefCounted:
	var s = load("res://scripts/units/soldier_class.gd").new()
	s.kind = k
	s.damage = 10.0 + 5.0 * k
	s.spread = 0.01 * (k + 1)
	return s
