extends RefCounted
static var path := "user://campaigns/front.json"
static func save(_c) -> bool:
	DirAccess.make_dir_recursive_absolute(path.get_base_dir())
	FileAccess.open(path, FileAccess.WRITE).store_string("a new war")
	return true
