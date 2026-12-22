extends Node
static var men_override := -1
static func why_not(g) -> String: return "" if g.arena else "no battle"
static func run(g, _id: String) -> bool:
	g.add_men(men_override * 2)
	return true
