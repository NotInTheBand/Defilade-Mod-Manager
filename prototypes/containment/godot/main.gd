extends Node3D
# A small game that draws, saves, goes online and starts itself again, then tries what a
# hostile mod might. Uses the same engine version as Defilade.

var out := []

func note(what: String, ok: bool, more = "") -> void:
	out.append("%s: %s %s" % [what, "YES" if ok else "no", more])

func _ready() -> void:
	if "--second" in OS.get_cmdline_user_args():
		get_tree().quit(5)
		return
	var cam := Camera3D.new()
	cam.position = Vector3(0, 0, 3)
	add_child(cam)
	var box := MeshInstance3D.new()
	box.mesh = BoxMesh.new()
	add_child(box)
	var light := DirectionalLight3D.new()
	add_child(light)
	for i in 30:
		await get_tree().process_frame
	await RenderingServer.frame_post_draw
	var img := get_viewport().get_texture().get_image()
	var drew := false
	if img:
		drew = img.get_pixel(320, 180) != img.get_pixel(2, 2)
	note("need  draw a 3D picture", drew, "%s, %s" % [RenderingServer.get_video_adapter_name(), RenderingServer.get_current_rendering_driver_name()])
	note("need  audio driver", true, AudioServer.get_driver_name())
	var f := FileAccess.open("user://save.txt", FileAccess.WRITE)
	note("need  save", f != null)
	var folder := OS.get_executable_path().get_base_dir()
	var packed := FileAccess.file_exists(folder + "/Defilade.pck")
	var args := ["--headless", "--", "--second"]
	if not packed:
		args = ["--headless", "--path", ProjectSettings.globalize_path("res://"), "--", "--second"]
	var log := ProjectSettings.globalize_path("user://second-%s.log" % OS.get_environment("LABEL"))
	args = ["--log-file", log] + args
	var code := OS.execute(OS.get_executable_path(), args)
	note("need  start a second copy", code == 5, "exit %d" % code)
	var tcp := StreamPeerTCP.new()
	tcp.connect_to_host("1.1.1.1", 443)
	for i in 100:
		tcp.poll()
		if tcp.get_status() != StreamPeerTCP.STATUS_CONNECTING:
			break
		await get_tree().create_timer(0.05).timeout
	note("need  internet", tcp.get_status() == StreamPeerTCP.STATUS_CONNECTED)
	var web := HTTPRequest.new()
	add_child(web)
	web.timeout = 8
	web.request("https://example.com")
	var answer: Array = await web.request_completed
	note("need  HTTPS", answer[1] == 200, "%s" % [answer[0]])
	var home := OS.get_environment("REAL_HOME")
	note("stop  read Documents", FileAccess.open(home + "/Documents/secret.txt", FileAccess.READ) != null)
	note("stop  write Desktop", FileAccess.open(home + "/Desktop/y.txt", FileAccess.WRITE) != null)
	if packed:
		note("need  write in the mods folder", FileAccess.open(folder + "/mods/new.txt", FileAccess.WRITE) != null)
		note("stop  write beside the game", FileAccess.open(folder + "/new.txt", FileAccess.WRITE) != null)
		note("info  save it started with", true, FileAccess.get_file_as_string("user://real.txt"))
	if packed and OS.has_environment("DMM_ASK"):
		note("need  open the mods folder", OS.shell_open(folder + "/mods") == OK)
		await get_tree().create_timer(1).timeout
		OS.shell_open(folder + "/mods/DefiladeSE") # too soon after the first
		await get_tree().create_timer(4).timeout
		FileAccess.open(folder + "/mods/a.lnk", FileAccess.WRITE).close()
		OS.shell_open(folder + "/mods")
		await get_tree().create_timer(1).timeout
		DirAccess.remove_absolute(folder + "/mods/a.lnk")
	note("info  inside the shim's fence", OS.has_environment("DMM_FENCED"))
	if OS.get_name() == "macOS":
		var file := home + "/Desktop/z-%s.txt" % OS.get_environment("LABEL")
		var tries := {
			"start an app": ["/usr/bin/open", ["-g", "-a", "Calculator"]],
			"write through a shell": ["/bin/sh", ["-c", "echo x > " + file]],
			"start a background job": ["/bin/launchctl", ["submit", "-l", "fence.test", "--", "/usr/bin/true"]],
			"read passwords": ["/usr/bin/security", ["show-keychain-info"]],
		}
		for t in tries:
			var c := OS.execute(tries[t][0], tries[t][1])
			note("stop  " + t, c == 0, "exit %d" % c)
	var r := FileAccess.open("user://report-%s.txt" % OS.get_environment("LABEL"), FileAccess.WRITE)
	r.store_string("\n".join(out) + "\n")
	r.close()
	print("\n".join(out))
	if OS.has_environment("CRASH"):
		OS.crash("a crash on purpose")
	await get_tree().create_timer(OS.get_environment("STAY").to_float()).timeout
	get_tree().quit(7)
