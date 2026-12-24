extends Node
# Made up for the tests: the few things of the game's lobby that lobby_line.gd uses.

signal changed

static var i = null

var link: Node
var lobby := 0
var owner_id := 0
var host_id := 0
var members := {}
var state := "open"
var lines := []
var said := []
var front := false

func front_game() -> bool:
	return front

func name_of(id: int) -> String:
	return members[id].name if members.has(id) else "a player"

func say(text: String) -> void:
	said.append(text)
	link.lobby_message.emit(lobby, link.my_id, text, 1)
	hear(link.my_id, text)

func hear(id: int, text: String) -> void:
	lines.append([name_of(id), text])
	changed.emit()
