extends RefCounted
# Stands in for a script of the game that a mod replaces.

static var kept := "nothing"
static var other := 1
static var ticks := 0
static var shared := 1
static var shown := true
# After a battle, the game still has names for things that it has deleted.
static var holder = null
static var typed_holder: Node = null
static var borrowed = null

static func says() -> String:
	return "old"
