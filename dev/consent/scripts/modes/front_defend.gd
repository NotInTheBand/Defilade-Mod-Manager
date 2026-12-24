extends RefCounted
# Made up for the tests: whether the front is defended. The game's page has no chat then.
static var on := false

static func of_lobby(_lobby) -> bool:
	return on
