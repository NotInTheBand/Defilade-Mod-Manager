extends RefCounted
# Made up for the tests: on whose PC the next match runs. 0: the owner's.
static var who := 0

static func chosen(lobby) -> int:
	return who if who != 0 else lobby.owner_id

# Not every kind of lobby has the choice.
static var fixed := false

static func offered(_lobby) -> bool:
	return not fixed
