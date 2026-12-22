extends Node
# Stands in for one of the game's scripts.

var men := 500.0

func bases() -> int:
	return 3

func men_max() -> float:
	return 300.0

func tick() -> void:
	men = minf(men, men_max())
