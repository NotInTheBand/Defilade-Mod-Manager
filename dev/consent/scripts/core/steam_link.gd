extends Node
# Made up for the tests: Steam as one table that every player shares.

signal lobby_message(lobby: int, user: int, message: String, kind: int)

var my_id := 1
var data := {}                       # id -> {key: value}
var of_lobby := {"game": "defilade"}
var written := 0

func member_data(_lobby: int, id: int, key: String) -> String:
	return data.get(id, {}).get(key, "")

func set_member_data(_lobby: int, key: String, value: String) -> void:
	written += 1
	data.get_or_add(my_id, {})[key] = value

func lobby_data(_lobby: int, key: String) -> String:
	return of_lobby.get(key, "")
