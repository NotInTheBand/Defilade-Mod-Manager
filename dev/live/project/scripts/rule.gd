extends RefCounted
# Stands in for a script of the game that a mod replaces.

static var kept := "nothing"
static var other := 1
static var ticks := 0
static var shared := 1
static var shown := true

static func says() -> String:
	return "old"
