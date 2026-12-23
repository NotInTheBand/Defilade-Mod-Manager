extends RefCounted
static var root := "user://saved_games"
static func use_root(path: String) -> void: root = path
static func new_slot_id() -> String: return "%016x" % (Time.get_ticks_usec() + 0x1000000000000000)
static func slot_dir(id: String) -> String: return root.path_join("game").path_join(id)
static func generations(id: String) -> Array: return Array(DirAccess.get_files_at(slot_dir(id))) if DirAccess.dir_exists_absolute(slot_dir(id)) else []
