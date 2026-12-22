extends SceneTree

# Makes a stand-in for the game out of the list DefiladeSE saves with "Dump API".
# The stand-in has the same nodes, script paths, properties, functions and signals. The
# functions do nothing. It holds names and a sample value of each property, and no game code.
# Usage: godot --headless --path <project> --script make.gd -- <dump.json>

const EMPTY := {TYPE_STRING: '""', TYPE_STRING_NAME: '&""', TYPE_ARRAY: "[]", TYPE_DICTIONARY: "{}",
	TYPE_VECTOR2: "Vector2()", TYPE_VECTOR2I: "Vector2i()", TYPE_RECT2: "Rect2()", TYPE_VECTOR3: "Vector3()",
	TYPE_VECTOR3I: "Vector3i()", TYPE_COLOR: "Color()", TYPE_NODE_PATH: 'NodePath("")', TYPE_TRANSFORM3D: "Transform3D()",
	TYPE_BASIS: "Basis()", TYPE_AABB: "AABB()", TYPE_RID: "RID()", TYPE_CALLABLE: "Callable()",
	TYPE_PACKED_BYTE_ARRAY: "PackedByteArray()", TYPE_PACKED_INT32_ARRAY: "PackedInt32Array()",
	TYPE_PACKED_FLOAT32_ARRAY: "PackedFloat32Array()", TYPE_PACKED_STRING_ARRAY: "PackedStringArray()",
	TYPE_PACKED_VECTOR2_ARRAY: "PackedVector2Array()", TYPE_PACKED_VECTOR3_ARRAY: "PackedVector3Array()"}

var scripts := {}

func _init() -> void:
	var dump = JSON.parse_string(FileAccess.get_file_as_string(OS.get_cmdline_user_args()[0]))
	for node in dump["scene_tree"]:
		_collect(node)
	for path in scripts:
		if not path.begins_with("res://scripts/") or ".." in path:
			continue
		DirAccess.make_dir_recursive_absolute(path.get_base_dir())
		var out := FileAccess.open(path, FileAccess.WRITE)
		out.store_string(_script(scripts[path]))
		out.close()
	var tree := FileAccess.open("res://tree.json", FileAccess.WRITE)
	tree.store_string(JSON.stringify(dump["scene_tree"]))
	tree.close()
	print("Stand-in made with %d scripts" % scripts.size())
	quit()

func _collect(node: Dictionary) -> void:
	if not node.has("name"):
		return
	if node["script"] != "" and not scripts.has(node["script"]):
		scripts[node["script"]] = node
	for child in node["children"]:
		_collect(child)

func _script(node: Dictionary) -> String:
	var lines := PackedStringArray(["extends %s" % node["class"], ""])
	var used := {}
	for s in node["signals"]:
		lines.append("signal %s" % s)
		used[s] = true
	for p in node["properties"]:
		if p["name"].is_valid_identifier() and not used.has(p["name"]):
			used[p["name"]] = true
			lines.append("var %s = %s" % [p["name"], _value(int(p["type"]), p["sample"])])
	for m in node["methods"]:
		var parts: PackedStringArray = m.trim_suffix(")").split("(")
		if not parts[0].is_valid_identifier() or used.has(parts[0]) or parts[0].begins_with("_"):
			continue
		used[parts[0]] = true
		# The list doesn't say which arguments may be left out, so all of them may.
		var args := Array(parts[1].split(", ", false)).map(func(a): return "%s = null" % a)
		lines.append("\nfunc %s(%s):\n\treturn null" % [parts[0], ", ".join(args)])
	return "\n".join(lines) + "\n"

func _value(type: int, sample: String) -> String:
	match type:
		TYPE_BOOL:
			return "true" if sample == "true" else "false"
		TYPE_INT:
			return sample if sample.is_valid_int() else "0"
		TYPE_FLOAT:
			return sample if sample.is_valid_float() else "0.0"
		TYPE_NIL: # Not typed in the game, so the sample is all there is.
			if sample.begins_with("Array["): return "[]"
			if sample.begins_with("Dict["): return "{}"
			if sample in ["true", "false"] or sample.is_valid_float(): return sample
	return EMPTY.get(type, "null")
