extends Node
# Stands in for the game's lobby. The numbers are Steam's, 0 without a lobby.

class Link extends Node:
	var my_id := 76561198000000002

static var i
var link := Link.new()
var lobby := 0
var owner_id := 0
var host_id := 0
var state := "open"
var members := {}
var seats := {"a1": 0, "a2": 0}
var status := ""
var _pending := 0
var asked := []

func join(id: int) -> void:
	asked.append(id)
	_pending = id
	status = "Asking ..."

func my_seat() -> String:
	for s in seats:
		if seats[s] == link.my_id:
			return s
	return ""

func take_seat(seat: String) -> void:
	seats[my_seat()] = 0
	seats[seat] = link.my_id
