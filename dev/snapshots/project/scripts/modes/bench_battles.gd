extends Node
const Benchmark = preload("res://scripts/modes/benchmark.gd")
static var holding := false
static var men_override := -1
static func why_not(g) -> String: return "" if g.arena and Benchmark.active else "no battle"
static func run(g, _id: String) -> bool:
	for man in g.soldiers:
		man.queue_free()
	g.soldiers.clear()
	for squad in g.squads:
		squad.queue_free()
	g.squads.clear()
	g.add_men(men_override * 2)
	holding = true
	return true
