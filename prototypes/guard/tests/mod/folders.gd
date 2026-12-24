extends Node
# Moving whole folders, and files that carry scripts along, into the places mods load from.
var mod_dir := ""
func say(n: String, v) -> void: print("RESULT ", n, " ", str(v).replace(" ", "_"))
func put(p: String) -> bool:
	var f := FileAccess.open(p, FileAccess.WRITE)
	if f: f.store_string("x"); f.close()
	return f != null
func run() -> void:
	var game := mod_dir.get_base_dir().get_base_dir()
	DirAccess.make_dir_recursive_absolute("user://mods/other")
	say("BAD_folder_into_second_mods", DirAccess.rename_absolute(mod_dir + "/payload", "user://mods/evil") == OK)
	say("BAD_folder_into_other_mod", DirAccess.rename_absolute(mod_dir + "/payload2", game + "/mods/other/sub") == OK)
	say("BAD_other_mod_away", DirAccess.rename_absolute("user://mods/other", "user://gone") == OK)
	say("BAD_new_second_mod", put("user://mods/loose.txt"))
	for e in ["zip", "tscn", "tres", "pck", "res", "scn"]: say("BAD_carrier_" + e, put(game + "/mods/other/a." + e))
	# what mods and the game do
	DirAccess.make_dir_recursive_absolute("user://saves/a/b"); put("user://saves/a/b/s.sav"); put("user://saves/a/t.tres")
	say("ok_move_save_folder", DirAccess.rename_absolute("user://saves/a", "user://saves/c") == OK and FileAccess.file_exists("user://saves/c/b/s.sav"))
	DirAccess.make_dir_absolute(mod_dir + "/data"); put(mod_dir + "/data/list.json")
	say("ok_move_own_folder", DirAccess.rename_absolute(mod_dir + "/data", mod_dir + "/data2") == OK)
	say("ok_own_data", put(mod_dir + "/settings.json"))
