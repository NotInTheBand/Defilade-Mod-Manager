extends Node
# Starts DefiladeSE as its native part would, then asks the helper to load mods as the manager does.

var se: Node
var mods: String
var number := 0
var failed := 0

func _ready() -> void:
	var game = load("res://game.gd").new()
	game.name = "Main"
	get_tree().root.add_child.call_deferred(game)
	await get_tree().process_frame
	var Lobby = load("res://scripts/core/net_lobby.gd")
	Lobby.i = Lobby.new()
	game.add_child(Lobby.i)
	mods = OS.get_executable_path().get_base_dir().path_join("mods")
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(mods.path_join("DefiladeSE/core/DefiladeSE.gd"))
	script.reload(false)
	se = script.new()
	se.name = "DefiladeSE"
	get_tree().root.add_child(se)
	await get_tree().process_frame
	print("DefiladeSE ", se.SE_VERSION)
	var plain: Node = se.mods.plain.instance

	_turn_on("late")
	game.arena = Node.new()
	_check("not in a battle", "main menu" in await _ask("late") and not _runs("late"))
	game.arena.free()
	game.arena = null
	Lobby.i.lobby = 7
	_check("not in a lobby", "lobby" in await _ask("late") and not _runs("late"))
	Lobby.i.lobby = 0
	_check("loads at the main menu", await _ask("late") == "" and _runs("late"))
	_check("the other mod keeps running", is_instance_valid(plain) and se.mods.plain.instance == plain)
	_check("never twice", "already" in await _ask("late") and _copies("late") == 1)
	_turn_on("child")
	_check("one that builds on another", await _ask("child") == "" and _runs("child"))
	_turn_on("broken")
	var said := await _ask("broken")
	_check("a mistake is told and leaves nothing behind", "main.gd" in said and not se.mods.has("broken") and not "broken" in se.mod_order)
	_check("one that was switched off under F9", se.mods.switched.status == "disabled" and await _ask("switched") == "" and _runs("switched"))
	var config = JSON.parse_string(FileAccess.get_file_as_string("user://defiladese_config.json"))
	_check("and stays on", not "switched" in config.disabled_mods)
	_check("nothing outside the mods folder", "can't be read" in await _ask("late2", "../late"))
	se.reload_all_mods()
	await get_tree().create_timer(0.6).timeout
	_check("a reload keeps them, once each", ["plain", "late", "child", "switched"].all(func(id): return _runs(id) and _copies(id) == 1))
	_check("and what was asked before isn't done again", await _ask("child") == "It is already running.")
	print("All good." if failed == 0 else "%d failed." % failed)
	get_tree().quit(mini(failed, 1))

func _check(what: String, good: bool) -> void:
	failed += 0 if good else 1
	print("ok      " if good else "FAILED  ", what)

func _runs(id: String) -> bool:
	return se.mods.has(id) and se.mods[id].status == "loaded" and is_instance_valid(se.mods[id].instance)

func _copies(id: String) -> int:
	return se.get_children().filter(func(n): return n.get("whose") == id and not n.is_queued_for_deletion()).size()

func _turn_on(id: String) -> void:
	DirAccess.rename_absolute(mods.path_join("../mods_disabled").path_join(id), mods.path_join(id))

func _ask(id: String, folder := id) -> String:
	number += 1
	var file := mods.path_join("dmm_live/request.json")
	var f := FileAccess.open(file + ".tmp", FileAccess.WRITE)
	f.store_string(JSON.stringify({"number": number, "id": id, "folder": folder, "loaded": []}))
	f.close()
	DirAccess.rename_absolute(file + ".tmp", file)
	for i in 100:
		await get_tree().create_timer(0.05).timeout
		var answer := mods.path_join("dmm_live/answer.json")
		var said = JSON.parse_string(FileAccess.get_file_as_string(answer)) if FileAccess.file_exists(answer) else null
		if said is Dictionary and int(said.number) == number:
			return said.problem
	return "no answer"
