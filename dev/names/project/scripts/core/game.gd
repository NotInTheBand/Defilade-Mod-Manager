extends Node
# Stands in for the game. Made up; nothing here comes from Defilade.
signal war_over(side: int)
enum Kind { TANK, APC }
const CAP := 90
const MARK := "\u0001mark\u000b\\v"
const COSTS := {Kind.TANK: 400, Kind.APC: 150}
const Unit = preload("res://scripts/units/unit.gd")
static var on := true
var soldiers: Array = []
var vehicles: Array[Node] = []
var cam_pitch := 35.0
var arena
var match_over := false
var _menu_backdrop := false
var _menu_in_match := false
class Site:
	var built := 0.5
	func finish(now: bool = false) -> void: built = 1.0 if now else built
func _ready() -> void:
	$Menu.play_pressed.connect(_launch)
func _launch(map: int) -> void:
	arena = map
	for i in 3:
		soldiers.append(Unit.new())
func _process(delta: float) -> void:
	for soldier in soldiers:
		soldier.hp -= delta
static func price(kind: Kind, half := false) -> int:
	return COSTS[kind] / (2 if half else 1)
