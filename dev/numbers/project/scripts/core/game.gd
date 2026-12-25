extends Node

# What DefiladeSE gives a mod, as far as the reader uses it.
class Api:
	var mod_dir := ""
	var in_match := false
	var online := false
	func is_online_mp() -> bool:
		return online
	func is_in_match() -> bool:
		return in_match
	func load_script(name: String) -> GDScript:
		var script := GDScript.new()
		script.source_code = FileAccess.get_file_as_string(mod_dir.path_join(name))
		script.reload()
		return script

const LOADED := ["core/faction", "fx/shrapnel", "ui/unit_stats", "units/aim_cone", "units/soldier_class", "vehicles/vehicle", "weapons/mortar_bomb", "weapons/sniper_ballistics"]
var _keep := []

func _ready() -> void:
	for name in LOADED:
		_keep.append(load("res://scripts/%s.gd" % name))
	var api := Api.new()
	api.mod_dir = OS.get_environment("DMM_NUMBERS_TEST")
	var mod: Node = api.load_script("main.gd").new()
	add_child(mod)
	mod._mod_init(api)
	await _until(api.mod_dir + "/menu.json")
	# In a match with others it has to keep still.
	api.online = true
	api.in_match = true
	await get_tree().create_timer(7.0).timeout
	print("online: ", FileAccess.file_exists(api.mod_dir + "/match.json"))
	api.online = false
	# A mode that makes everything reach farther.
	_keep[4].reach_scale = 1.5
	await _until(api.mod_dir + "/match.json")
	get_tree().quit()

func _until(path: String) -> void:
	while not FileAccess.file_exists(path):
		await get_tree().create_timer(0.1).timeout
