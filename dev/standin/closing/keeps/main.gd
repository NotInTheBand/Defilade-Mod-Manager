extends Node
# Keeps 15 loaded models outside the scene and frees them only in _mod_unload, like a real mod.
var _models := {}
func _mod_init(api) -> void:
	for i in 15: _models["model %d" % i] = api.load_gltf("m.glb")
func _mod_unload() -> void:
	for m in _models.values(): m.free()
	_models.clear()
