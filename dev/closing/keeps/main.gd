extends Node
# Keeps 15 loaded models outside the scene, and cleans up in the way HOW names, or not at all.
class Shelf extends RefCounted:
	var rows := [{}, {}]

static var _shared := {}
var _how := OS.get_environment("HOW")
var _models := {}
var _shelf := Shelf.new()
var _borrowed

func _mod_init(api) -> void:
	for i in 15:
		var model: Node = api.load_gltf("m.glb")
		match _how:
			"in a helper object": _shelf.rows[i % 2][i] = model
			"in a static variable": _shared[i] = model
			_: _models[i] = model
	if _how == "the game's own model":
		_mod_unload()
		_borrowed = get_tree().root.get_node("Game").spare

func _exit_tree() -> void:
	if _how == "frees in _exit_tree": _mod_unload()

func _notification(what: int) -> void:
	if what == NOTIFICATION_PREDELETE and _how == "frees when deleted": _mod_unload()

func _mod_unload() -> void:
	for m in _models.values(): m.free()
	_models.clear()
