extends Node3D

enum Kind { CART, SLED, BARGE, KITE }
const KIND_NAME := ["Cart", "Sled", "Barge", "Kite"]
const TURN_RATE := [1.5, 0.5, 0.25, 3.0]
const HORN := {0: {"loud": 3.0, "tune": "beep"}, 2: {"loud": 9.0, "tune": "honk"}}
const SHELL_LETHAL := 2.0
const SHELL_BLAST := 5.0
const SHELL_DAMAGE := 50.0
static var TOP_SPEED := [4.0, 7.5, 2.0, 20.0]
static var owner_name := "a player's name"

var kind := Kind.CART

static func hp_of(k: int) -> float:
	return 100.0 * (k + 1)

static func tank_gun_reach() -> float:
	return 60.0

func armour_multiplier(_from: Vector3) -> float:
	return 0.25 * (kind + 1)
