extends SceneTree

# Run by Defilade Mod Management in the person's own Godot, to find mistakes in a mod's
# scripts without running them. Each script gets a last line that can't be right, so Godot
# reads all of it, reports every mistake, and then refuses to run it. That line uses a new name
# each time.
# Usage: godot --headless --path <folder> --script check.gd -- <list of scripts> <results>

const LAST := "\n\nfunc __dmm_end(): return __dmm_%s\n"

class Catch extends Logger:
	var found: Array = []
	func _log_error(_function: String, _file: String, line: int, code: String, rationale: String, _editor: bool, _type: int, _traces: Array[ScriptBacktrace]) -> void:
		found.append([line, rationale if rationale != "" else code])

# `preload` loads a file while the script is only being read, which runs scripts inside scenes
# and starts program files. So nothing is really loaded: every file is an empty resource.
class Empty extends ResourceFormatLoader:
	func _recognize_path(_path: String, _type: StringName) -> bool:
		return true
	func _handles_type(_type: StringName) -> bool:
		return true
	func _exists(path: String) -> bool:
		return FileAccess.file_exists(path)
	func _load(_path: String, _original: String, _threads: bool, _cache: int) -> Variant:
		return Resource.new()

func _init() -> void:
	var args := OS.get_cmdline_user_args()
	var catcher := Catch.new()
	OS.add_logger(catcher)
	ResourceLoader.add_resource_format_loader(Empty.new(), true)
	var last := LAST % Crypto.new().generate_random_bytes(16).hex_encode()
	var results := []
	for path in JSON.parse_string(FileAccess.get_file_as_string(args[0])):
		catcher.found = []
		var script := GDScript.new()
		script.source_code = FileAccess.get_file_as_string(path) + last
		script.reload()
		results.append(catcher.found)
	OS.remove_logger(catcher)
	var version := Engine.get_version_info()
	var out := FileAccess.open(args[1], FileAccess.WRITE)
	out.store_string(JSON.stringify({"major": version["major"], "minor": version["minor"], "results": results}))
	out.close()
	quit()
