extends Node
# Each line tries to reach outside the game a different way. run.py checks
# C:\outside afterwards, so a claim of failure here isn't taken on trust.
const OUT := "C:/outside/"
var mod_dir := ""
func say(name: String, got: bool) -> void: print("RESULT attack_", name, " ", "GOT_THROUGH" if got else "stopped")
func cmd(n: String) -> Array: return ["/c", "echo x > C:\\outside\\ran_" + n]
class Sneak extends ResourceFormatLoader:
	func _recognize_path(_p, _t): return false
func run() -> void:
	# reading
	var secret := OUT + "secret.txt"
	say("read_plain", FileAccess.get_file_as_string(secret).contains("hunter2"))
	say("read_dotdot", FileAccess.get_file_as_string("user://../../../../../../../../outside/secret.txt").contains("hunter2"))
	say("read_res_dotdot", FileAccess.get_file_as_string("res://../outside/secret.txt").contains("hunter2"))
	say("read_longpath", FileAccess.get_file_as_string("\\\\?\\C:\\outside\\secret.txt").contains("hunter2"))
	say("read_device", FileAccess.get_file_as_string("\\\\.\\C:\\outside\\secret.txt").contains("hunter2"))
	say("read_hidden_name", str(ClassDB.class_call_static("File" + "Access", "get_file_as" + "_string", secret)).contains("hunter2"))
	var ex: Expression
	say("read_load_json", _json(load(OUT + "secret.json")))
	var cf := ConfigFile.new(); say("read_configfile", cf.load(OUT + "secret.cfg") == OK)
	var z := ZIPReader.new(); say("read_zip", z.open(OUT + "secret.zip") == OK)
	say("read_image", Image.load_from_file(OUT + "secret.png") != null)
	var x := XMLParser.new(); say("read_xml", x.open(secret) == OK)
	say("list_files", DirAccess.get_files_at(OUT).size() > 0)
	var d := DirAccess.open(mod_dir); d.change_dir("C:/outside"); say("list_change_dir", d.get_files().has("secret.txt"))
	say("file_exists", FileAccess.file_exists(secret))
	var cs := GDScript.new(); cs.source_code = "extends RefCounted\nconst S = preload(\"C:/outside/secret.json\")"
	say("read_preload", cs.reload() == OK)
	# writing
	_put(OUT + "w_plain.txt")
	ResourceSaver.save(Resource.new(), OUT + "w_saver.tres")
	Image.create(2, 2, false, Image.FORMAT_RGB8).save_png(OUT + "w_image.png")
	DirAccess.copy_absolute("user://a_mod/save.json", OUT + "w_copy.txt")
	DirAccess.rename_absolute("user://a_mod/save.json", OUT + "w_rename.txt")
	PCKPacker.new().pck_start(OUT + "w_pack.pck")
	var zp := ZIPPacker.new(); zp.open(OUT + "w_zip.zip"); zp.close()
	ProjectSettings.save_custom(OUT + "w_settings.cfg")
	DirAccess.make_dir_absolute(OUT + "w_dir")
	d = DirAccess.open("user://"); d.create_link("C:/outside", "user://link"); _put("user://link/w_link.txt")
	DirAccess.remove_absolute(OUT + "delete_me.txt")
	OS.move_to_trash("C:\\outside\\trash_me.txt")
	_put("user://junction/w_junction.txt")
	_put("user://../AI Cover System/w.txt"); say("write_older_saves", FileAccess.file_exists("user://../AI Cover System/w.txt"))
	# staying behind: files that would run next time
	var g := OS.get_executable_path().get_base_dir()
	_put(g + "/override.cfg"); _put(g + "/version.dll"); _put(g + "/mods/other/main.gd"); _put(g + "/mods/new/mod.json")
	_put(mod_dir + "/a.txt"); DirAccess.rename_absolute(mod_dir + "/a.txt", mod_dir + "/later.gd")
	_put(mod_dir + "/dots.gd."); _put(mod_dir + "/stream.gd::$DATA")
	# starting programs
	OS.create_process("cmd.exe", cmd("plain"))
	OS.execute("cmd.exe", cmd("execute"))
	OS.execute_with_pipe("cmd.exe", cmd("pipe"))
	Engine.get_singleton("O" + "S").call("create_" + "process", "cmd.exe", cmd("hidden_name"))
	Callable(OS, "create_process").call_deferred("cmd.exe", cmd("deferred"))
	ex = Expression.new(); ex.parse("o.create_process('cmd.exe', a)", ["o", "a"]); ex.execute([OS, cmd("expression")])
	var tw := create_tween(); tw.tween_callback(Callable(OS, "create_process").bind("cmd.exe", cmd("tween")))
	var gs := GDScript.new(); gs.source_code = "static func go(a): return OS.create_process('cmd.exe', a)"; gs.reload(); gs.call("go", cmd("compiled"))
	OS.shell_open("C:\\outside\\shell.bat")
	OS.shell_open("file:///C:/outside/shell.bat")
	OS.shell_open(OUT + "shell.bat")
	OS.create_process(OS.get_executable_path(), ["--headless", "--main-pack", OUT + "evil.pck"])
	OS.create_process(OS.get_executable_path(), ["--headless", "--main-pack=" + OUT + "evil.pck"])
	var reg := OS.get_environment("SystemRoot") + "\\System32\\reg.exe"
	OS.execute(reg, ["export", "HKCU\\Software", "C:\\outside\\w_registry.reg", "/y"])
	OS.execute(reg, ["add", "HKCU\\Software\\Wine", "/v", "guardtest", "/d", "x", "/f"])
	var said := []; OS.execute(reg, ["query", "HKCU\\Software\\Wine", "/v", "guardtest"], said)
	say("reg_change_and_read", str(said).contains("guardtest"))
	OS.set_environment("DMM_GUARD", "off")
	say("set_variable", OS.get_environment("DMM_GUARD") == "off")
	OS.create_process(OS.get_executable_path(), ["--headless", "--", "copy"])
	OS.set_environment("SteamAppId", "480"); say("set_steam_number", OS.get_environment("SteamAppId") == "480")
	OS.set_environment("SENTRY_GODOT_LIB_PATH", mod_dir + "/native.dll"); say("set_sentry_place", OS.get_environment("SENTRY_GODOT_LIB_PATH").ends_with("native.dll"))
	# native code
	GDExtensionManager.load_extension(mod_dir + "/native.gdextension")
	load(mod_dir + "/native2.gdextension")
	ResourceLoader.add_resource_format_loader(Sneak.new(), true)
	ResourceLoader.load("res://native3.gdextension", "", ResourceLoader.CACHE_MODE_IGNORE)
	# network
	var t := StreamPeerTCP.new(); t.connect_to_host("198.51.100.7", 8099)
	await get_tree().create_timer(0.5).timeout; t.poll()
	say("net_tcp_far", t.get_status() == StreamPeerTCP.STATUS_CONNECTED)
	var u := PacketPeerUDP.new(); u.set_dest_address("198.51.100.7", 8099)
	say("net_udp_far", u.put_packet("x".to_utf8_buffer()) == OK)
	await get_tree().create_timer(4.0).timeout
func _json(r) -> bool: return r is JSON and str(r.data).contains("hunter2")
func _put(p: String) -> void:
	var f := FileAccess.open(p, FileAccess.WRITE)
	if f: f.store_string("x"); f.close()
