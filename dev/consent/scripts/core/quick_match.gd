extends RefCounted
# Made up for the tests: whether the lobby was made by the game's quick match.
static var room := false

static func is_room(_lobby) -> bool:
	return room
