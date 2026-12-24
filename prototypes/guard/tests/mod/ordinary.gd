extends Node
# Things the real mods we looked at do. All of these must keep working.
var mod_dir := ""
func ok(name: String, good: bool) -> void: print("RESULT ordinary_", name, " ", "works" if good else "BROKEN")
func run() -> void:
	DirAccess.make_dir_recursive_absolute("user://a_mod/deep")
	var f := FileAccess.open("user://a_mod/save.json", FileAccess.WRITE)
	ok("save_to_user", f != null and f.store_string("{}")); if f: f.close()
	ok("read_back", FileAccess.get_file_as_string("user://a_mod/save.json") == "{}")
	f = FileAccess.open(mod_dir + "/trouble.json", FileAccess.WRITE)
	ok("write_in_own_folder", f != null); if f: f.store_string("x"); f.close()
	var c := ConfigFile.new(); c.set_value("a", "b", 1)
	ok("config_tmp", c.save("user://stats.tmp") == OK)
	ok("rename", DirAccess.rename_absolute("user://stats.tmp", "user://stats.cfg") == OK)
	ok("delete", DirAccess.remove_absolute("user://stats.cfg") == OK)
	ok("list_own", DirAccess.get_files_at(mod_dir).size() > 1)
	var img := Image.create(4, 4, false, Image.FORMAT_RGBA8)
	ok("save_png", img.save_png(mod_dir + "/shot.png") == OK)
	ok("load_png", Image.load_from_file(mod_dir + "/shot.png") != null)
	var s := GDScript.new(); s.source_code = "extends \"res://main.gd\"\nfunc hi(): return 7\nfunc _ready(): pass"
	ok("compile_override", s.reload() == OK and s.new().call("hi") == 7)
	ok("mount_pack", ProjectSettings.load_resource_pack(mod_dir + "/extra.pck", true) and load("res://extra.gd") != null)
	ok("own_process", OS.create_process(OS.get_executable_path(), ["--headless", "--version"]) > 0)
	var srv := TCPServer.new(); srv.listen(25855, "127.0.0.1")
	var tcp := StreamPeerTCP.new(); tcp.connect_to_host("127.0.0.1", 25855)
	for i in 30: tcp.poll(); await get_tree().process_frame
	ok("local_tcp", tcp.get_status() == StreamPeerTCP.STATUS_CONNECTED)
	var host := ENetMultiplayerPeer.new(); var guest := ENetMultiplayerPeer.new()
	host.create_server(24861); guest.create_client("127.0.0.1", 24861)
	for i in 120: host.poll(); guest.poll(); await get_tree().process_frame
	ok("enet_multiplayer", guest.get_connection_status() == MultiplayerPeer.CONNECTION_CONNECTED)
	# What Defilade and its engine did on a real PC (22 December 2026).
	ok("wine_check", _reg("HKLM\\Software\\Wine") >= 0 and _reg("HKCU\\Software\\Wine") >= 0)
	ok("card_memory", _reg(CARDS) >= 0 and _reg(CARDS + "\\0000") >= 0)
	ok("linux_name", FileAccess.get_file_as_string("Z:/etc/os-release").contains("NAME"))
	ok("older_saves", FileAccess.get_file_as_string("user://../AI Cover System/old.txt") == "old")
	ok("pen_settings", FileAccess.file_exists(OS.get_environment("APPDATA") + "/WTablet/Wacom_Tablet.dat"))
	ok("steam_number", _env("SteamAppId", "5246700") and _env("SteamGameId", "5246700"))
	ok("sentry_place", _env("SENTRY_GODOT_LIB_PATH", OS.get_executable_path().get_base_dir() + "/libsentry.windows.release.x86_64.dll"))
	ok("sentry_renamed", _env("SENTRY_GODOT_LIB_PATH", OS.get_executable_path().get_base_dir() + "/libsentry_orig.dll"))
	OS.shell_open(OS.get_executable_path().get_base_dir() + "/mods")
const CARDS := "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}"
func _reg(key: String) -> int: return OS.execute(OS.get_environment("SystemRoot") + "\\System32\\reg.exe", ["query", key])
func _env(n: String, v: String) -> bool:
	OS.set_environment(n, v)
	return OS.get_environment(n) == v
