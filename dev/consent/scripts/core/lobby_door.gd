extends RefCounted
# Made up for the tests: `out` are the players still at the password door.
static var out := []

static func lets_sit(_lobby, id: int) -> bool:
	return not id in out
